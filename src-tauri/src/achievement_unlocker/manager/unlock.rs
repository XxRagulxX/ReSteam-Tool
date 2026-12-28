use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use tokio::sync::Mutex;

use crate::achievements;
use crate::async_utils::wait_ticking;
use crate::games::commands::GamesAccount;
use crate::hidden_games;
use crate::steam_agent::{self, AgentManager};
use crate::steam_utility_exe;

use super::scan::ScannedGame;
use super::{
    add_active, add_completed, emit_state, is_within_schedule, max_playtime_applies,
    random_delay_ms, remove_active, set_game_idling, update_game, update_upcoming,
    wait_until_in_schedule, GameStops, IdlePlaytime, INITIAL_DELAY, INTER_GAME_DELAY, RECENT_LIMIT,
};
use super::super::{
    cache, settings, AchievementUnlockerState, CompletedUnlockReason, QueuedUnlock, RecentUnlock,
};

const MAX_UNLOCK_ATTEMPTS: usize = 3;
/// The wait before each retry - one entry per gap between attempts, so none after the last one.
const RETRY_BACKOFF: [Duration; MAX_UNLOCK_ATTEMPTS - 1] =
    [Duration::from_secs(2), Duration::from_secs(5)];

/// Unlocks every achievement in `game`, one at a time, in order - schedule-waiting, idling, retrying
/// failed unlocks up to [`MAX_UNLOCK_ATTEMPTS`] times, and stopping early once either every
/// achievement is unlocked or the per-game max-unlocks override is reached (matches `main`'s
/// `unlockAchievements`). Settings are read once at the start and reused for the whole game, same
/// as `main` - a mid-run settings change only takes effect for the *next* game a worker picks up.
/// `stopped` is this game's own flag (see [`GameStops`]), set for a session stop as well.
#[allow(clippy::too_many_arguments)]
async fn unlock_game(
    app_handle: &AppHandle,
    account: &GamesAccount,
    steam_id: &str,
    game: &ScannedGame,
    state: &Arc<Mutex<AchievementUnlockerState>>,
    idling_apps: &Arc<Mutex<HashMap<u32, String>>>,
    excluded_app_ids: &Arc<Mutex<HashSet<u32>>>,
    stopped: &Arc<AtomicBool>,
) {
    let app_id = game.app_id;

    let unlocker_settings = settings::get(app_handle, steam_id)
        .await
        .unwrap_or_default();
    let max_unlocks = settings::get_max_unlocks(app_handle, steam_id, app_id)
        .await
        .unwrap_or(None);

    // Baseline for the per-achievement max-playtime check below - read once per game, not per
    // achievement, same reasoning as `run_scan_phase`'s own playtime lookup (a cache read, not a
    // live one - see `max_playtime::enforcement`'s doc comment for why this estimates forward from
    // a baseline instead of re-fetching every check).
    let baseline_playtime_minutes =
        crate::games::commands::get_owned_games_cache(app_handle.clone(), steam_id.to_string())
            .unwrap_or_default()
            .into_iter()
            .find(|g| g.app_id == app_id)
            .map(|g| g.playtime_forever_minutes)
            .unwrap_or(0);
    let mut idle_playtime = IdlePlaytime::default();

    // Resolved once per game, not per achievement, so the projected `upcoming` queue and the real
    // wait always agree - matches `main`'s `delayMap`.
    let delays: Vec<u64> = game
        .achievements
        .iter()
        .map(|a| {
            a.delay_next_unlock_ms.unwrap_or_else(|| {
                random_delay_ms(unlocker_settings.interval[0], unlocker_settings.interval[1])
            })
        })
        .collect();

    // Idling is a side effect of the game being *active*, not of it having actually started
    // unlocking - starting it here (rather than only once the achievement loop below runs) means a
    // configured `delayBeforeFirstUnlock` (which can be minutes long) no longer holds up idling the
    // whole time it's waiting. Still respects `schedule`/`excluded_app_ids` the same way the
    // achievement loop's own idle-start check does, so a schedule-gated or manually-excluded game
    // doesn't start idling early just because it skipped the first-unlock delay.
    let mut is_idling = false;
    if unlocker_settings.idle
        && !excluded_app_ids.lock().await.contains(&app_id)
        && (!unlocker_settings.schedule
            || is_within_schedule(
                unlocker_settings.schedule_from,
                unlocker_settings.schedule_to,
            ))
    {
        set_game_idling(idling_apps, app_handle, account, app_id, &game.name, true).await;
        is_idling = true;
        idle_playtime.set_idling(true, Instant::now());
    }

    if game.delay_before_first_unlock_ms > 0 {
        tracing::info!(
            app_id,
            name = %game.name,
            delay_minutes = game.delay_before_first_unlock_ms / 60_000,
            "achievement unlocker: waiting before first unlock"
        );
        update_upcoming(
            state,
            app_id,
            &game.achievements,
            &delays,
            0,
            game.delay_before_first_unlock_ms,
        )
        .await;
        emit_state(app_handle, steam_id, state).await;
        if wait_ticking(
            Duration::from_millis(game.delay_before_first_unlock_ms),
            stopped,
        )
        .await
        {
            if is_idling {
                set_game_idling(idling_apps, app_handle, account, app_id, &game.name, false).await;
            }
            return;
        }
    } else {
        update_upcoming(state, app_id, &game.achievements, &delays, 0, 0).await;
    }

    let total = game.achievements.len() as u32;
    let mut remaining = total;

    for (index, achievement) in game.achievements.iter().enumerate() {
        if stopped.load(Ordering::SeqCst) {
            break;
        }

        let estimated_playtime_minutes =
            idle_playtime.estimated_minutes(baseline_playtime_minutes, Instant::now());
        let over_max_playtime =
            max_playtime_applies(unlocker_settings.idle, excluded_app_ids, app_id).await
                && crate::max_playtime::settings::is_over_cap(
                    app_handle,
                    steam_id,
                    app_id,
                    estimated_playtime_minutes,
                )
                .await
                .unwrap_or(false);
        if over_max_playtime {
            tracing::info!(app_id, name = %game.name, "achievement unlocker: max playtime cap reached, removing from queue");
            if is_idling {
                set_game_idling(idling_apps, app_handle, account, app_id, &game.name, false).await;
                is_idling = false;
            }
            // Unlike a `stopped`-triggered break (a pause the user may resume), this game has
            // permanently hit its cap for this session and must be dequeued here - otherwise the
            // next pass re-reads the same stale `get_owned_games_cache` baseline this check itself
            // used, doesn't see it as over cap yet, re-adds it, and the idle timer resets to
            // zero - so it takes another few minutes to re-trip this same check. That non-removal
            // let the same game cycle through scan -> unlock -> break indefinitely, so the session
            // never reached `EndReason::QueueEmpty` and `is_running` stayed stuck `true`.
            if let Err(e) = cache::remove(app_handle, steam_id, app_id).await {
                tracing::warn!(app_id, error = %e.code(), "achievement unlocker: failed to remove over-max-playtime game from queue");
            }
            add_completed(
                state,
                app_id,
                &game.name,
                total - remaining,
                total,
                CompletedUnlockReason::MaxPlaytime,
            )
            .await;
            break;
        }

        if unlocker_settings.schedule
            && !is_within_schedule(
                unlocker_settings.schedule_from,
                unlocker_settings.schedule_to,
            )
        {
            if is_idling {
                set_game_idling(idling_apps, app_handle, account, app_id, &game.name, false).await;
                is_idling = false;
            }
            idle_playtime.set_idling(false, Instant::now());
            update_game(state, app_id, |g| g.is_waiting_for_schedule = true).await;
            emit_state(app_handle, steam_id, state).await;

            if wait_until_in_schedule(
                unlocker_settings.schedule_from,
                unlocker_settings.schedule_to,
                stopped,
            )
            .await
            {
                break;
            }
            update_game(state, app_id, |g| g.is_waiting_for_schedule = false).await;
            emit_state(app_handle, steam_id, state).await;
        }
        if !is_idling && unlocker_settings.idle && !excluded_app_ids.lock().await.contains(&app_id)
        {
            set_game_idling(idling_apps, app_handle, account, app_id, &game.name, true).await;
            is_idling = true;
            idle_playtime.set_idling(true, Instant::now());
        }

        if stopped.load(Ordering::SeqCst) {
            break;
        }

        // Holds this achievement while another session on the account is playing a game (the
        // user playing on their real Steam client) - see `steam_agent::playing`'s module doc. The
        // game's idle claim is deliberately left in place: the daemon already holds that announce
        // back on its own and resumes it untouched, so releasing/re-claiming here would only add
        // churn. Re-projects `upcoming` afterwards since every countdown shown before the pause
        // is stale by then.
        if steam_agent::is_playing_blocked(app_handle, account).await {
            idle_playtime.set_idling(false, Instant::now());
            tracing::info!(
                app_id,
                name = %game.name,
                "achievement unlocker: paused while another session is playing a game"
            );
            if steam_agent::wait_while_playing_blocked(app_handle, account, stopped).await {
                break;
            }
            idle_playtime.set_idling(is_idling, Instant::now());
            tracing::info!(app_id, name = %game.name, "achievement unlocker: resumed");
            update_upcoming(state, app_id, &game.achievements, &delays, index, 0).await;
            emit_state(app_handle, steam_id, state).await;
        }

        let mut succeeded = false;
        let mut temporary_failure = None;
        for attempt in 0..MAX_UNLOCK_ATTEMPTS {
            if stopped.load(Ordering::SeqCst) {
                break;
            }
            let agent_manager = app_handle.state::<AgentManager>();
            match achievements::commands::set_achievement(
                app_handle.clone(),
                agent_manager,
                account.clone(),
                app_id,
                achievement.id.clone(),
                true,
            )
            .await
            {
                Ok(_) => {
                    succeeded = true;
                    break;
                }
                Err(e) => {
                    let code = e.code();
                    // The CLI runner already retried these for as long as they're worth waiting
                    // (see steam_utility_exe::StartupRetry), so another attempt seconds later
                    // would only fail the same way.
                    if steam_utility_exe::is_temporary_failure(&code) {
                        temporary_failure = Some(code);
                        break;
                    }
                }
            }
            // `None` after the final attempt (see RETRY_BACKOFF's length), so no pointless wait.
            if let Some(&backoff) = RETRY_BACKOFF.get(attempt) {
                if wait_ticking(backoff, stopped).await {
                    break;
                }
            }
        }

        if stopped.load(Ordering::SeqCst) {
            break;
        }

        // Steam stopped serving this game mid-run (closed, signed out, or the owner of a
        // family-shared game started playing). Carrying on would only walk the rest of this game's
        // schedule failing one achievement at a time, so end its run here instead. It stays queued
        // (only a finished game is removed), and the next scan pass either picks it back up or shows
        // the "Waiting for Steam" notice - see `ScanOutcome`.
        if let Some(code) = temporary_failure {
            tracing::warn!(app_id, name = %game.name, error = %code, "achievement unlocker: Steam stopped serving this game, pausing it until the next scan pass");
            break;
        }

        if succeeded {
            remaining = remaining.saturating_sub(1);
            update_game(state, app_id, |g| {
                g.achievement_count = g.achievement_count.saturating_sub(1);
                if g.unlocked < g.total {
                    g.unlocked += 1;
                }
            })
            .await;
            {
                let mut s = state.lock().await;
                s.unlocked_this_session += 1;
                s.recent.insert(
                    0,
                    RecentUnlock {
                        app_id,
                        id: achievement.id.clone(),
                        name: achievement.name.clone(),
                        icon: achievement.icon.clone(),
                        percent: achievement.percent,
                        unlocked_at_ms: chrono::Utc::now().timestamp_millis(),
                    },
                );
                s.recent.truncate(RECENT_LIMIT);
            }
            tracing::info!(app_id, name = %achievement.name, "achievement unlocker: unlocked");

            let processed = total - remaining;
            let hit_max = max_unlocks.is_some_and(|m| processed >= m);
            if remaining == 0 || hit_max {
                if is_idling {
                    set_game_idling(idling_apps, app_handle, account, app_id, &game.name, false)
                        .await;
                }
                tracing::info!(
                    app_id,
                    name = %game.name,
                    unlocked = processed,
                    total,
                    hit_max,
                    "achievement unlocker: finished game, removing from queue"
                );
                if let Err(e) = cache::remove(app_handle, steam_id, app_id).await {
                    tracing::warn!(app_id, error = %e.code(), "achievement unlocker: failed to remove completed game from queue");
                }
                // `remaining == 0` takes priority over `hit_max` when both happen to be true at
                // once (the very last achievement also happening to be the one that crosses the
                // cap) - "ran out of achievements" is the more informative label there, since
                // there's nothing left regardless of the cap.
                let reason = if remaining == 0 {
                    CompletedUnlockReason::Finished
                } else {
                    CompletedUnlockReason::MaxUnlocksReached
                };
                add_completed(state, app_id, &game.name, processed, total, reason).await;
                update_game(state, app_id, |g| g.upcoming.clear()).await;
                emit_state(app_handle, steam_id, state).await;
                return;
            }
        } else {
            tracing::warn!(app_id, name = %achievement.name, attempts = MAX_UNLOCK_ATTEMPTS, "achievement unlocker: giving up on this achievement for now - will retry next scan pass");
        }

        let delay_ms = delays[index];
        update_upcoming(
            state,
            app_id,
            &game.achievements,
            &delays,
            index + 1,
            delay_ms,
        )
        .await;
        emit_state(app_handle, steam_id, state).await;
        if wait_ticking(Duration::from_millis(delay_ms), stopped).await {
            break;
        }
    }

    if is_idling {
        set_game_idling(idling_apps, app_handle, account, app_id, &game.name, false).await;
    }
}

/// Phase 2 of one pass: unlocks every game in `ready` across `worker_count` workers, pulled from a
/// shared queue (work-stealing, matching `main`'s `unlockWorker`). The first game a given worker
/// picks up always gets the fixed [`INITIAL_DELAY`] grace period; later ones get
/// [`INTER_GAME_DELAY`] only in single-worker mode and only when the game has no
/// `delayBeforeFirstUnlock` of its own (matches `main`'s `gameHasPreDelay` check, reusing the value
/// already computed during scanning instead of re-reading the order file a second time).
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_unlock_phase(
    app_handle: &AppHandle,
    account: &GamesAccount,
    steam_id: &str,
    ready: Vec<ScannedGame>,
    worker_count: u32,
    state: &Arc<Mutex<AchievementUnlockerState>>,
    idling_apps: &Arc<Mutex<HashMap<u32, String>>>,
    excluded_app_ids: &Arc<Mutex<HashSet<u32>>>,
    game_stops: &Arc<GameStops>,
    stopped: &Arc<AtomicBool>,
) {
    state.lock().await.queued = ready
        .iter()
        .map(|g| QueuedUnlock {
            app_id: g.app_id,
            name: g.name.clone(),
            achievement_count: g.achievement_count,
        })
        .collect();
    let queue = Arc::new(Mutex::new(VecDeque::from(ready)));
    let mut handles = Vec::new();

    for _ in 0..worker_count {
        let queue = queue.clone();
        let app_handle = app_handle.clone();
        let account = account.clone();
        let steam_id = steam_id.to_string();
        let state = state.clone();
        let idling_apps = idling_apps.clone();
        let excluded_app_ids = excluded_app_ids.clone();
        let game_stops = game_stops.clone();
        let stopped = stopped.clone();

        handles.push(tokio::spawn(async move {
            let mut is_first = true;
            loop {
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                let game = { queue.lock().await.pop_front() };
                let Some(game) = game else { break };
                state
                    .lock()
                    .await
                    .queued
                    .retain(|q| q.app_id != game.app_id);

                // Registered before the hidden check, not after: a game hidden between the two is
                // then caught by its flag, and one hidden any earlier by the check.
                let game_stopped = game_stops.register(game.app_id, &stopped).await;

                let is_hidden = hidden_games::cache::app_ids(&app_handle, &steam_id)
                    .await
                    .is_ok_and(|hidden| hidden.contains(&game.app_id));
                if is_hidden {
                    tracing::info!(app_id = game.app_id, name = %game.name, "achievement unlocker: skipping hidden game");
                    game_stops.unregister(game.app_id).await;
                    emit_state(&app_handle, &steam_id, &state).await;
                    continue;
                }

                if is_first {
                    add_active(&state, &game, true).await;
                    emit_state(&app_handle, &steam_id, &state).await;
                    // Either the session was stopped (the loop's own check ends it) or just this
                    // game was (the worker carries on with the next one).
                    if wait_ticking(INITIAL_DELAY, &game_stopped).await {
                        game_stops.unregister(game.app_id).await;
                        remove_active(&state, game.app_id).await;
                        emit_state(&app_handle, &steam_id, &state).await;
                        continue;
                    }
                    update_game(&state, game.app_id, |g| {
                        g.is_initial_delay = false;
                        g.initial_delay_ends_at_ms = None;
                    })
                    .await;
                } else {
                    let has_pre_delay = game.delay_before_first_unlock_ms > 0;
                    if !has_pre_delay && worker_count == 1 {
                        tracing::info!(
                            next_app_id = game.app_id,
                            next_name = %game.name,
                            "achievement unlocker: switching to next game shortly"
                        );
                        wait_ticking(INTER_GAME_DELAY, &game_stopped).await;
                    }
                    if game_stopped.load(Ordering::SeqCst) {
                        game_stops.unregister(game.app_id).await;
                        continue;
                    }
                    add_active(&state, &game, false).await;
                }
                is_first = false;
                emit_state(&app_handle, &steam_id, &state).await;

                unlock_game(
                    &app_handle,
                    &account,
                    &steam_id,
                    &game,
                    &state,
                    &idling_apps,
                    &excluded_app_ids,
                    &game_stopped,
                )
                .await;

                game_stops.unregister(game.app_id).await;
                remove_active(&state, game.app_id).await;
                emit_state(&app_handle, &steam_id, &state).await;
            }
        }));
    }

    for handle in handles {
        let _ = handle.await;
    }
}
