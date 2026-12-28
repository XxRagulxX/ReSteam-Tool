//! The farming-cycle background task. Every outer-loop iteration: re-scrape the account's
//! games-with-drops list, scope it to the whitelist when non-empty, filter through blacklist/skip
//! settings, classify the survivors into ready/accumulating, pick exactly one phase (never both -
//! see `mod.rs`'s module doc comment), run the shared restart-cycle helper against that phase's
//! target(s), then repeat. Calls `idling::claims::IdleClaimsRegistry::replace_owner_claim` (owner
//! `OWNER_CARD_FARMING`) for the actual idling mechanics - not `idling::commands::set_idle_games`
//! directly, since that would full-replace the real announced set and stomp whatever manual/
//! auto-idle/achievement-unlocker idling is also currently claimed (see `idling::claims`'s module
//! doc comment). This module owns no process/spawn logic of its own.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{Mutex, Notify};
use tokio::task::JoinHandle;

use crate::achievement_unlocker;
use crate::auto_idle;
use crate::error::{AppError, AppResult};
use crate::games::commands::GamesAccount;
use crate::hidden_games;
use crate::idling::IdleTarget;
use crate::steam_agent::{self, AgentManager};
use crate::steam_community::credentials;

use super::settings;
use super::FARMING_STATE_EVENT;
use super::{
    CompletedFarmReason, FarmingProgress, FarmingState, GameWithDrops, SteamCookies,
};

mod candidates;
mod cycle;

use candidates::{resolve_candidates, select_phase};
use cycle::{announce_idle_set, CycleOutcome, race_wait, restart_cycle_duration, run_restart_cycle};

/// Mirrors `idling`'s own concurrent-games cap (a real Steam protocol limit - see that module's doc
/// comment on `MAX_CONCURRENT_GAMES`), defined again here (rather than reaching into `idling`'s
/// private internals) so this module's own active-set bookkeeping stays consistent with what the
/// idling claims registry will actually accept.
pub(super) const MAX_CONCURRENT_FARMING: usize = 32;

/// How many badge-page scrapes in a row may fail transiently (`AppError::CardFarmingScrapeFailed` -
/// Steam Community throttling or erroring, not a dead session) before the cycle gives up. Each
/// failed pass re-runs the previous pass's targets for one more restart-cycle (~8 minutes for a
/// full 32-game batch), so this tolerates roughly 45 minutes of Steam Community trouble.
const MAX_CONSECUTIVE_SCRAPE_FAILURES: u32 = 6;
/// How long to wait before retrying a failed scrape when there's no previous pass's targets to keep
/// idling in the meantime (the very first pass of a session failed).
const SCRAPE_RETRY_DELAY: std::time::Duration = std::time::Duration::from_secs(60);

async fn emit_state(app_handle: &AppHandle, steam_id: &str, state: &Arc<Mutex<FarmingState>>) {
    let snapshot = state.lock().await.clone();
    let _ = app_handle.emit(
        FARMING_STATE_EVENT,
        serde_json::json!({ "steamId": steam_id, "state": snapshot }),
    );
}

/// Once nothing is eligible at all (see `run_cycle`'s `queue_genuinely_empty`), starts whatever
/// `settings.next_task` names, if `next_task_checkbox` is on: `"achievementUnlocker"` or
/// `"autoIdle"` (`auto_idle::commands::start_auto_idle_games`) - mirrors
/// `achievement_unlocker::manager::maybe_start_next_task` exactly, chaining in the other direction.
/// Starts achievement unlocking with `max_concurrent_games: 1` - the gamer-tier
/// multi-concurrent-games setting is a frontend-resolved value normally passed in by the caller
/// (see `start_achievement_unlocker`'s own doc comment), which isn't available to this
/// automatically-triggered chain, so it conservatively starts single-game rather than guessing at
/// a tier this module has no way to check.
///
/// A plain `fn` returning a boxed trait object, not `async fn` - see
/// `achievement_unlocker::manager::maybe_start_next_task`'s matching doc comment for why this pair
/// being mutually recursive across modules needs this rather than an inferred `impl Future`.
fn maybe_start_next_task<'a>(
    app_handle: &'a AppHandle,
    account: &'a GamesAccount,
    steam_id: &'a str,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'a>> {
    Box::pin(async move {
        let farming_settings = match settings::get(app_handle, steam_id).await {
            Ok(s) => s,
            Err(_) => return,
        };
        if !farming_settings.next_task_checkbox {
            return;
        }

        match farming_settings.next_task.as_deref() {
            Some("achievementUnlocker") => {
                let agent_manager = app_handle.state::<AgentManager>();
                let unlocker_manager =
                    app_handle.state::<achievement_unlocker::AchievementUnlockerManager>();
                let library_runs =
                    app_handle.state::<crate::achievements::library_run::LibraryRunRegistry>();
                match achievement_unlocker::commands::start_achievement_unlocker(
                    app_handle.clone(),
                    agent_manager,
                    unlocker_manager,
                    library_runs,
                    account.clone(),
                    1,
                )
                .await
                {
                    Ok(_) => {
                        tracing::info!(
                            steam_id,
                            "card farming: nothing left eligible, starting achievement unlocker next task"
                        )
                    }
                    Err(e) => {
                        tracing::warn!(steam_id, error = %e.code(), "card farming: failed to start next task (achievement unlocker)")
                    }
                }
            }
            Some("autoIdle") => {
                match auto_idle::commands::start_auto_idle_games(
                    app_handle.clone(),
                    app_handle.state::<auto_idle::rotation::AutoIdleRuntime>(),
                    account.clone(),
                )
                .await
                {
                    Ok(_) => {
                        tracing::info!(
                            steam_id,
                            "card farming: nothing left eligible, starting auto-idle next task"
                        )
                    }
                    Err(e) => {
                        tracing::warn!(steam_id, error = %e.code(), "card farming: failed to start next task (auto-idle)")
                    }
                }
            }
            _ => {}
        }
    })
}

struct FarmingSession {
    handle: JoinHandle<()>,
    stopped: Arc<AtomicBool>,
    state: Arc<Mutex<FarmingState>>,
    /// Session-scoped manual exclusions (Idling page's per-game "stop" toggle) - see
    /// [`CardFarmingManager::remove_active_game`]'s doc comment. Checked by [`resolve_candidates`]
    /// alongside the persisted blacklist, but never persisted itself and never survives past this
    /// session.
    excluded_app_ids: Arc<Mutex<HashSet<u32>>>,
    /// Lets [`CardFarmingManager::remove_active_game`] interrupt the current restart-cycle wait
    /// immediately instead of leaving a manually-stopped game showing as idling for up to the rest
    /// of that wait.
    wake: Arc<Notify>,
}

/// Tracks at most one farming cycle per account (keyed by resolved SteamID64, matching
/// `favorites`/`games`'s cache-keying convention), each running as its own background task.
#[derive(Default)]
pub struct CardFarmingManager {
    sessions: Mutex<HashMap<String, FarmingSession>>,
}

impl CardFarmingManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a farming cycle for `steam_id` if one isn't already running - idempotent, mirroring
    /// `favorites::add_favorite`'s "calling it again is a no-op" convention: a second `start` call
    /// while one is already in flight just returns its current state rather than restarting
    /// anything. Always spawns [`run_cycle`], even if nothing turns out to be eligible - only the
    /// spawned task ever emits [`FARMING_STATE_EVENT`], so a would-be early return here would leave
    /// the "nothing to farm" outcome with no way to ever reach the frontend.
    pub async fn start(
        &self,
        app_handle: &AppHandle,
        steam_id: String,
        account: GamesAccount,
        cookies: SteamCookies,
    ) -> AppResult<FarmingState> {
        {
            let sessions = self.sessions.lock().await;
            if let Some(session) = sessions.get(&steam_id) {
                return Ok(session.state.lock().await.clone());
            }
        }

        tracing::info!(steam_id, "card farming: session started");

        let state = Arc::new(Mutex::new(FarmingState {
            is_farming: true,
            started_at_ms: chrono::Utc::now().timestamp_millis(),
            ..Default::default()
        }));
        let stopped = Arc::new(AtomicBool::new(false));
        let excluded_app_ids = Arc::new(Mutex::new(HashSet::new()));
        let wake = Arc::new(Notify::new());

        let handle = tokio::spawn(run_cycle(
            app_handle.clone(),
            steam_id.clone(),
            account,
            cookies,
            state.clone(),
            stopped.clone(),
            excluded_app_ids.clone(),
            wake.clone(),
        ));

        let snapshot = state.lock().await.clone();
        self.sessions.lock().await.insert(
            steam_id,
            FarmingSession {
                handle,
                stopped,
                state,
                excluded_app_ids,
                wake,
            },
        );
        Ok(snapshot)
    }

    /// Stops `steam_id`'s farming cycle if one is running - idempotent (a no-op if nothing is
    /// tracked). Sets a flag rather than aborting the task outright, so the task always reaches
    /// its own cleanup (stop idling, clear state) instead of being killed mid-`replace_owner_claim`
    /// call and potentially leaving games idling with nothing left to stop them.
    pub async fn stop(&self, steam_id: &str) -> AppResult<()> {
        let session = self.sessions.lock().await.remove(steam_id);
        let Some(session) = session else {
            return Ok(());
        };
        session.stopped.store(true, Ordering::SeqCst);
        let _ = session.handle.await;
        Ok(())
    }

    pub async fn state(&self, steam_id: &str) -> FarmingState {
        match self.sessions.lock().await.get(steam_id) {
            Some(session) => session.state.lock().await.clone(),
            None => FarmingState::default(),
        }
    }

    /// Permanently excludes `app_id` from a running session for `steam_id` - the Idling page's
    /// per-card "stop" toggle already releases the idling claim itself via
    /// `idling::claims::IdleClaimsRegistry::release_app_id` (this session finds out its game
    /// stopped idling from that, not from here), but this manager tracks its own `active`/`queue`
    /// independently and would otherwise never learn a specific game was pulled out from under
    /// it - the next unrelated state change would silently resurrect it via the next
    /// `resolve_candidates`/`select_phase` pass. Deliberately doesn't add a [`CompletedFarm`] entry
    /// - a manual stop isn't "this game is done." Leaves the whitelist/blacklist untouched - a
    /// fresh session started later still considers this game. A no-op (`false`) if no session is
    /// running for `steam_id`, or the game isn't part of this session's `active`/`queue` at all.
    pub async fn remove_active_game(
        &self,
        app_handle: &AppHandle,
        steam_id: &str,
        app_id: u32,
    ) -> bool {
        let excluded_app_ids = {
            let sessions = self.sessions.lock().await;
            let Some(session) = sessions.get(steam_id) else {
                return false;
            };
            session.excluded_app_ids.clone()
        };

        excluded_app_ids.lock().await.insert(app_id);
        self.drop_game(app_handle, steam_id, app_id).await
    }

    /// Takes `app_id` out of a running session's `active`/`queue` and wakes the cycle to pick new
    /// targets. On its own this doesn't stop the next pass from choosing the game again - callers
    /// must already have made it ineligible, by excluding it ([`Self::remove_active_game`]) or by
    /// hiding it (`hidden_games::commands::hide_game`). Returns whether the game was in the session.
    pub async fn drop_game(&self, app_handle: &AppHandle, steam_id: &str, app_id: u32) -> bool {
        let (state, wake) = {
            let sessions = self.sessions.lock().await;
            let Some(session) = sessions.get(steam_id) else {
                return false;
            };
            (session.state.clone(), session.wake.clone())
        };

        let removed = {
            let mut s = state.lock().await;
            let before = s.active.len() + s.queue.len();
            s.active.retain(|p| p.app_id != app_id);
            s.queue.retain(|g| g.app_id != app_id);
            before != s.active.len() + s.queue.len()
        };

        if removed {
            tracing::info!(
                steam_id,
                app_id,
                "card farming: game removed from session (stopped or hidden by the user)"
            );
            emit_state(app_handle, steam_id, &state).await;
            wake.notify_one();
        }
        removed
    }

    async fn remove(&self, steam_id: &str) {
        self.sessions.lock().await.remove(steam_id);
    }
}

/// The cycle itself: resolve this iteration's eligible pool, pick a phase, run the restart-cycle
/// against its target(s), repeat - ending once nothing is eligible at all, [`CardFarmingManager::
/// stop`] set `stopped`, or a mid-cycle Steam Community session expiry was confirmed (see
/// [`FarmingState::session_expired`]). A transient badge-scrape failure is *not* an end condition
/// until it repeats [`MAX_CONSECUTIVE_SCRAPE_FAILURES`] times in a row - until then the previous
/// pass's targets just keep farming. All three converge on the same cleanup below, safe to run
/// once (`stop` awaits this very task before returning, so there's no concurrent double-run, but
/// `replace_owner_claim([])`/removing an already-removed session entry are idempotent regardless).
#[allow(clippy::too_many_arguments)]
async fn run_cycle(
    app_handle: AppHandle,
    steam_id: String,
    account: GamesAccount,
    cookies: SteamCookies,
    state: Arc<Mutex<FarmingState>>,
    stopped: Arc<AtomicBool>,
    excluded_app_ids: Arc<Mutex<HashSet<u32>>>,
    wake: Arc<Notify>,
) {
    // Session-scoped, survives across outer-loop iterations - see `FarmingProgress::active_since`'s
    // doc comment for why entries persist only while a game stays continuously selected as a
    // target, and `resolve_candidates`'s doc comment for how a dropped-out entry gets reconciled.
    let mut progress: HashMap<u32, FarmingProgress> = HashMap::new();
    // Only set at the one break site below where nothing is eligible at all - stays `false` for
    // every other way this loop can end (a manual stop, mid-wait `stopped` firing, or a resolve
    // error), so `maybe_start_next_task` only ever chains on a genuine "nothing left" finish.
    let mut queue_genuinely_empty = false;
    // The last pass's targets, re-run as-is while a scrape is failing transiently - keeps the
    // session farming through a Steam Community hiccup instead of ending it (see
    // `MAX_CONSECUTIVE_SCRAPE_FAILURES`).
    let mut last_idle_targets: Vec<IdleTarget> = Vec::new();
    let mut consecutive_scrape_failures: u32 = 0;

    while !stopped.load(Ordering::SeqCst) {
        // No drops accrue while another session on the account is playing a game (the daemon
        // holds this cycle's idle announces back - see `steam_agent::playing`'s module doc), so
        // hold off between cycles instead of re-scraping the badges page every few minutes for
        // nothing. A cycle already mid-way when the block starts just runs out its own timers.
        if steam_agent::is_playing_blocked(&app_handle, &account).await {
            tracing::info!(
                steam_id,
                "card farming: paused while another session is playing a game"
            );
            state.lock().await.next_check_at_ms = None;
            emit_state(&app_handle, &steam_id, &state).await;
            if steam_agent::wait_while_playing_blocked(&app_handle, &account, &stopped).await {
                break;
            }
            tracing::info!(steam_id, "card farming: resumed");
        }

        let farming_settings = settings::get(&app_handle, &steam_id)
            .await
            .unwrap_or_default();
        let excluded_snapshot = excluded_app_ids.lock().await.clone();

        let mut new_completed = Vec::new();
        let candidates = match resolve_candidates(
            &app_handle,
            &steam_id,
            &cookies,
            &farming_settings,
            &progress,
            &excluded_snapshot,
            &mut new_completed,
        )
        .await
        {
            Ok(c) => {
                consecutive_scrape_failures = 0;
                c
            }
            Err(AppError::CardFarmingScrapeFailed(reason))
                if consecutive_scrape_failures < MAX_CONSECUTIVE_SCRAPE_FAILURES =>
            {
                consecutive_scrape_failures += 1;
                tracing::warn!(
                    steam_id,
                    attempt = consecutive_scrape_failures,
                    max_attempts = MAX_CONSECUTIVE_SCRAPE_FAILURES,
                    reason,
                    "card farming: badge scrape failed, keeping current targets and retrying next cycle"
                );
                // The scrape is the first thing `resolve_candidates` does, so nothing was pushed
                // to `new_completed` before it failed - nothing to report here. A game manually
                // stopped from the Idling page since the last good pass must stay stopped, and so
                // must a hidden one.
                let hidden = hidden_games::cache::app_ids(&app_handle, &steam_id)
                    .await
                    .unwrap_or_default();
                last_idle_targets.retain(|t| {
                    !excluded_snapshot.contains(&t.app_id) && !hidden.contains(&t.app_id)
                });
                let wait = if last_idle_targets.is_empty() {
                    SCRAPE_RETRY_DELAY
                } else {
                    restart_cycle_duration(last_idle_targets.len())
                };
                state.lock().await.next_check_at_ms =
                    Some(chrono::Utc::now().timestamp_millis() + wait.as_millis() as i64);
                emit_state(&app_handle, &steam_id, &state).await;
                let outcome = if last_idle_targets.is_empty() {
                    race_wait(SCRAPE_RETRY_DELAY, &stopped, &wake)
                        .await
                        .unwrap_or(CycleOutcome::Completed)
                } else {
                    run_restart_cycle(&app_handle, &account, &last_idle_targets, &stopped, &wake)
                        .await
                };
                match outcome {
                    CycleOutcome::Stopped => break,
                    CycleOutcome::Completed | CycleOutcome::Woken => continue,
                }
            }
            Err(AppError::SteamCommunitySessionExpired(id)) => {
                let _ = credentials::clear(&id);
                let mut s = state.lock().await;
                s.session_expired = true;
                s.completed.extend(new_completed);
                drop(s);
                emit_state(&app_handle, &steam_id, &state).await;
                tracing::warn!(
                    steam_id,
                    "card farming: steam community session expired mid-cycle, stopping"
                );
                break;
            }
            Err(e) => {
                tracing::warn!(steam_id, error = %e.code(), "card farming: failed to resolve candidates, ending cycle");
                let mut s = state.lock().await;
                s.completed.extend(new_completed);
                drop(s);
                emit_state(&app_handle, &steam_id, &state).await;
                break;
            }
        };

        if !new_completed.is_empty() {
            // A targeted game that left the badge page dropped its last-known remaining cards -
            // the per-pass counting below never sees that final decrease (see `cards_dropped`).
            let final_drops: u32 = new_completed
                .iter()
                .filter(|c| matches!(c.reason, CompletedFarmReason::DropsExhausted))
                .filter_map(|c| progress.get(&c.app_id).map(|p| p.remaining))
                .sum();
            let mut s = state.lock().await;
            s.cards_dropped += final_drops;
            s.completed.extend(new_completed);
            drop(s);
            emit_state(&app_handle, &steam_id, &state).await;
        }

        let Some((phase, targets)) =
            select_phase(&candidates, farming_settings.allow_multi_game_farming)
        else {
            queue_genuinely_empty = true;
            break;
        };

        let target_ids: HashSet<u32> = targets.iter().map(|g| g.app_id).collect();
        let queue_list: Vec<GameWithDrops> = candidates
            .ready
            .into_iter()
            .chain(candidates.accumulating)
            .filter(|g| !target_ids.contains(&g.app_id))
            .collect();
        let queue_len = queue_list.len();

        // Only entries still selected as a target survive - see `FarmingProgress::active_since`'s
        // doc comment for why dropping to `queue` (even briefly) resets the clock, and why the
        // restart-cycle's own internal blips (below) never reach this point at all.
        progress.retain(|app_id, _| target_ids.contains(app_id));
        let now_ms = chrono::Utc::now().timestamp_millis();
        let mut active_progress = Vec::with_capacity(targets.len());
        let mut dropped_this_pass: u32 = 0;
        for game in &targets {
            let entry = progress
                .entry(game.app_id)
                .or_insert_with(|| FarmingProgress {
                    app_id: game.app_id,
                    name: game.name.clone(),
                    initial_remaining: game.remaining,
                    remaining: game.remaining,
                    playtime_hours: game.playtime_hours,
                    active_since: now_ms,
                });
            // Only a decrease is a drop - logged per drop (not per pass) so a user's log shows
            // whether cards are actually still dropping, e.g. for a "nothing's dropped in X hours"
            // report. A game's final drop shows up as "drops exhausted" in `resolve_candidates`
            // instead, since it's no longer in the scrape at all.
            if game.remaining < entry.remaining {
                tracing::info!(
                    steam_id,
                    app_id = game.app_id,
                    name = %game.name,
                    previous_remaining = entry.remaining,
                    remaining = game.remaining,
                    "card farming: card dropped"
                );
                dropped_this_pass += entry.remaining - game.remaining;
            }
            entry.remaining = game.remaining;
            entry.playtime_hours = game.playtime_hours;
            active_progress.push(entry.clone());
        }

        {
            let mut s = state.lock().await;
            s.phase = Some(phase);
            s.active = active_progress;
            s.queue = queue_list;
            s.cards_dropped += dropped_this_pass;
            s.next_check_at_ms =
                Some(now_ms + restart_cycle_duration(targets.len()).as_millis() as i64);
        }
        emit_state(&app_handle, &steam_id, &state).await;

        // One line per pass (~8 minutes for a full 32-game batch) - proves the cycle is alive and
        // shows whether the total is moving, without reading through the restart-cycle's own
        // per-step claim churn.
        tracing::info!(
            steam_id,
            phase = ?phase,
            targets = targets.len(),
            queued = queue_len,
            drops_remaining = targets.iter().map(|g| g.remaining).sum::<u32>(),
            "card farming: pass started"
        );

        let idle_targets: Vec<IdleTarget> = targets
            .iter()
            .map(|g| IdleTarget {
                app_id: g.app_id,
                name: g.name.clone(),
            })
            .collect();
        last_idle_targets = idle_targets.clone();

        match run_restart_cycle(&app_handle, &account, &idle_targets, &stopped, &wake).await {
            CycleOutcome::Stopped => break,
            CycleOutcome::Completed | CycleOutcome::Woken => continue,
        }
    }

    let _ = announce_idle_set(&app_handle, account.clone(), &[]).await;
    {
        let mut s = state.lock().await;
        s.is_farming = false;
        s.phase = None;
        s.active.clear();
        s.queue.clear();
        s.next_check_at_ms = None;
    }
    emit_state(&app_handle, &steam_id, &state).await;

    if queue_genuinely_empty {
        maybe_start_next_task(&app_handle, &account, &steam_id).await;
    }

    app_handle
        .state::<CardFarmingManager>()
        .remove(&steam_id)
        .await;
    tracing::info!(steam_id, "card farming: cycle ended");
}
