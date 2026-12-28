use std::cmp::Ordering as CmpOrdering;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use tauri::{AppHandle, Manager};
use tokio::sync::Mutex;

use crate::achievements::{self, AchievementDto};
use crate::games::commands::GamesAccount;
use crate::steam_utility_exe;

use super::{add_completed, emit_state, max_playtime_applies};
use super::super::{
    cache, order, settings, AchievementUnlockerEntry, AchievementUnlockerState,
    CompletedUnlockReason, ScanProgress, WaitingForSteam, WaitingGame,
};

/// A schema achievement, already filtered/ordered/annotated - what survives [`scan_game`] and
/// feeds [`unlock_game`]. `delay_next_unlock_ms` is `Some` only when a custom per-achievement delay
/// was configured (`order::AchievementOrderEntry::delay_next_unlock`); otherwise a fresh random
/// delay (from `settings.interval`) is drawn once per game in [`unlock_game`], matching `main`'s
/// `delayMap` (computed once per game, reused for both the real wait and the displayed projection).
#[derive(Clone)]
pub(super) struct ScannedAchievement {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) icon_locked: String,
    pub(super) icon: String,
    pub(super) percent: Option<f32>,
    pub(super) delay_next_unlock_ms: Option<u64>,
}

/// What [`scan_game`] found for one queued game.
enum ScanOutcome {
    /// Read successfully (or failed in a way that drops the game) - an empty `achievements`
    /// list means "nothing to unlock, remove it from the queue".
    Scanned(ScannedGame),
    /// Steam won't load this one game right now (a Steam Families lock) - stays queued for the
    /// next pass. Carries the error code, for [`WaitingForSteam::reason`].
    Deferred(String),
    /// The local Steam client can't serve any game right now - stays queued, and the rest of
    /// this pass's scan stops too, since every remaining game would fail the same way.
    SteamUnavailable(String),
}

/// A game a scan pass left queued (see [`ScanOutcome`]), with the code that held it back.
pub(super) struct DeferredGame {
    pub(super) app_id: u32,
    pub(super) name: String,
    pub(super) code: String,
    /// The whole client was unavailable, not just this game - see [`ScanOutcome::SteamUnavailable`].
    pub(super) client_wide: bool,
}

/// Builds the running screen's "waiting for Steam" notice from a pass's deferred games. A
/// client-wide reason wins over a per-game one, since it's what's actually blocking everything,
/// and lists no games because it holds back the whole queue alike.
pub(super) fn waiting_for_steam(deferred: &[DeferredGame], retry_at_ms: i64) -> Option<WaitingForSteam> {
    if let Some(client_wide) = deferred.iter().find(|g| g.client_wide) {
        return Some(WaitingForSteam {
            reason: client_wide.code.clone(),
            games: Vec::new(),
            retry_at_ms,
        });
    }
    let first = deferred.first()?;
    Some(WaitingForSteam {
        reason: first.code.clone(),
        games: deferred
            .iter()
            .map(|g| WaitingGame {
                app_id: g.app_id,
                name: g.name.clone(),
            })
            .collect(),
        retry_at_ms,
    })
}

pub(super) struct ScannedGame {
    pub(super) app_id: u32,
    pub(super) name: String,
    pub(super) achievements: Vec<ScannedAchievement>,
    pub(super) delay_before_first_unlock_ms: u64,
    /// The initial `ActiveGameProgress::achievement_count` value - the per-game max-unlocks
    /// override if one exists, otherwise every achievement found. Deliberately `unwrap_or`, not
    /// `main`'s `maxAchievementUnlocks || achievements.length` - a JS-falsy `0` override would
    /// silently fall back to "no override" there; `Option::unwrap_or` doesn't have that gotcha.
    pub(super) achievement_count: u32,
    /// Already unlocked / every achievement in the schema, at scan time - the starting point for
    /// [`ActiveGameProgress::unlocked`]/[`ActiveGameProgress::total`].
    pub(super) already_unlocked: u32,
    pub(super) schema_total: u32,
}

/// What [`run_scan_phase`] hands back to the run loop.
pub(super) struct ScanPhaseResult {
    /// Games with achievements left to unlock, in queue order.
    pub(super) ready: Vec<ScannedGame>,
    /// Games left queued because Steam couldn't serve them right now (see [`ScanOutcome`]) -
    /// tells the run loop to wait before re-scanning instead of looping straight back into the
    /// same failure, and what to tell the user while it does.
    pub(super) deferred: Vec<DeferredGame>,
}

/// Fetches and prepares `entry`'s achievement data for unlocking - filters out already-achieved
/// achievements (and, if `settings.hidden` is on, hidden ones too), applies a saved custom order if
/// one exists (dropping skipped achievements, sorting the rest by saved position with unordered
/// achievements falling back to percent-descending at the end - matches `main`'s
/// `fetchAchievements`), or falls back to plain percent-descending. A game with a schema that
/// reports any `protected_achievement` is treated as having nothing to unlock (matches `main`'s
/// same "can't safely automate this game" treatment). Never hard-errors - any failure (fetch,
/// settings, order) also resolves to "nothing to unlock", matching `main`'s catch-all behavior of
/// removing a game from the queue on any non-actionable scan result, not just a clean empty list.
///
/// The one exception is a fetch failure that clears on its own (see
/// `steam_utility_exe::is_temporary_failure`): CLI mode's local Steam client being closed,
/// signed out or still starting, or a family-shared game locked while its owner plays it. Those
/// return [`ScanOutcome::Deferred`]/[`ScanOutcome::SteamUnavailable`] instead, keeping the game
/// queued - dropping it as "nothing to unlock" would silently empty the user's queue just
/// because Steam was briefly unavailable.
async fn scan_game(
    app_handle: &AppHandle,
    account: &GamesAccount,
    steam_id: &str,
    entry: &AchievementUnlockerEntry,
) -> ScanOutcome {
    let empty = |achievement_count| {
        ScanOutcome::Scanned(ScannedGame {
            app_id: entry.app_id,
            name: entry.name.clone(),
            achievements: Vec::new(),
            delay_before_first_unlock_ms: 0,
            achievement_count,
            already_unlocked: 0,
            schema_total: 0,
        })
    };

    let unlocker_settings = match settings::get(app_handle, steam_id).await {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(app_id = entry.app_id, error = %e.code(), "achievement unlocker: failed to read settings during scan");
            return empty(0);
        }
    };
    let max_unlocks = settings::get_max_unlocks(app_handle, steam_id, entry.app_id)
        .await
        .unwrap_or(None);

    let agent_manager = app_handle.state::<crate::steam_agent::AgentManager>();
    // Backend automation loop, no frontend locale to follow - the fetched name/description are
    // only ever used in `tracing::` log lines below, not shown to the user, so "english" is fine.
    let data = match achievements::commands::get_achievement_data(
        agent_manager,
        account.clone(),
        entry.app_id,
        "english".to_string(),
    )
    .await
    {
        Ok(d) => d,
        Err(e) => {
            let code = e.code();
            if steam_utility_exe::is_steam_unavailable(&code) {
                tracing::warn!(app_id = entry.app_id, name = %entry.name, error = %code, "achievement unlocker: local Steam client unavailable, keeping the queue for the next pass");
                return ScanOutcome::SteamUnavailable(code);
            }
            if steam_utility_exe::is_temporary_failure(&code) {
                tracing::warn!(app_id = entry.app_id, name = %entry.name, error = %code, "achievement unlocker: Steam won't load this game right now, keeping it queued for the next pass");
                return ScanOutcome::Deferred(code);
            }
            tracing::warn!(app_id = entry.app_id, name = %entry.name, error = %code, "achievement unlocker: failed to fetch achievement data, removing from queue");
            return empty(0);
        }
    };

    if data.achievements.iter().any(|a| a.protected_achievement) {
        tracing::info!(app_id = entry.app_id, name = %entry.name, "achievement unlocker: game has protected achievements, removing from queue");
        return empty(0);
    }

    // Achievements from DLC this account doesn't own, and archived ones, are dropped up front -
    // Steam would reject their unlocks (see `AchievementDto::is_unlock_blocked`), so queueing them
    // would only burn their delays on guaranteed failures.
    let unowned_dlc = data.unowned_dlc_group_ids();
    let eligible: Vec<&AchievementDto> = data
        .achievements
        .iter()
        .filter(|a| {
            !a.achieved
                && (!unlocker_settings.hidden || !a.hidden)
                && !a.is_unlock_blocked(&unowned_dlc)
        })
        .collect();
    let archived = data
        .achievements
        .iter()
        .filter(|a| !a.achieved && a.archived)
        .count();
    if archived > 0 {
        tracing::info!(
            app_id = entry.app_id,
            name = %entry.name,
            archived,
            "achievement unlocker: skipping archived achievements"
        );
    }
    if !unowned_dlc.is_empty() {
        tracing::info!(
            app_id = entry.app_id,
            name = %entry.name,
            unowned_dlc_sets = unowned_dlc.len(),
            "achievement unlocker: skipping achievements from DLC the account doesn't own"
        );
    }

    let saved_order = order::get(app_handle, steam_id, entry.app_id)
        .await
        .ok()
        .flatten();
    tracing::info!(
        app_id = entry.app_id,
        name = %entry.name,
        has_custom_order = saved_order.is_some(),
        "achievement unlocker: scanned game"
    );

    let (achievements, delay_before_first_unlock_ms) = if let Some(saved) = &saved_order {
        let position: HashMap<&str, usize> = saved
            .achievements
            .iter()
            .enumerate()
            .map(|(i, e)| (e.id.as_str(), i))
            .collect();
        let skipped: HashSet<&str> = saved
            .achievements
            .iter()
            .filter(|e| e.skip)
            .map(|e| e.id.as_str())
            .collect();
        let delay_by_id: HashMap<&str, f64> = saved
            .achievements
            .iter()
            .filter_map(|e| e.delay_next_unlock.map(|d| (e.id.as_str(), d)))
            .collect();

        let mut ordered: Vec<&AchievementDto> = eligible
            .into_iter()
            .filter(|a| !skipped.contains(a.id.as_str()))
            .collect();
        ordered.sort_by(
            |a, b| match (position.get(a.id.as_str()), position.get(b.id.as_str())) {
                (Some(pa), Some(pb)) => pa.cmp(pb),
                (Some(_), None) => CmpOrdering::Less,
                (None, Some(_)) => CmpOrdering::Greater,
                (None, None) => b
                    .percent
                    .unwrap_or(0.0)
                    .partial_cmp(&a.percent.unwrap_or(0.0))
                    .unwrap_or(CmpOrdering::Equal),
            },
        );

        let scanned: Vec<ScannedAchievement> = ordered
            .into_iter()
            .map(|a| ScannedAchievement {
                id: a.id.clone(),
                name: a.name.clone(),
                icon_locked: a.icon_locked.clone(),
                icon: a.icon_normal.clone(),
                percent: a.percent,
                delay_next_unlock_ms: delay_by_id
                    .get(a.id.as_str())
                    .map(|minutes| (*minutes * 60_000.0) as u64),
            })
            .collect();
        let delay_ms = saved
            .delay_before_first_unlock
            .map(|minutes| (minutes * 60_000.0) as u64)
            .unwrap_or(0);
        (scanned, delay_ms)
    } else {
        let mut sorted = eligible;
        sorted.sort_by(|a, b| {
            b.percent
                .unwrap_or(0.0)
                .partial_cmp(&a.percent.unwrap_or(0.0))
                .unwrap_or(CmpOrdering::Equal)
        });
        let scanned: Vec<ScannedAchievement> = sorted
            .into_iter()
            .map(|a| ScannedAchievement {
                id: a.id.clone(),
                name: a.name.clone(),
                icon_locked: a.icon_locked.clone(),
                icon: a.icon_normal.clone(),
                percent: a.percent,
                delay_next_unlock_ms: None,
            })
            .collect();
        (scanned, 0)
    };

    let achievement_count = max_unlocks
        .unwrap_or(achievements.len() as u32)
        .min(achievements.len() as u32);

    ScanOutcome::Scanned(ScannedGame {
        app_id: entry.app_id,
        name: entry.name.clone(),
        achievements,
        delay_before_first_unlock_ms,
        achievement_count,
        already_unlocked: data.achievements.iter().filter(|a| a.achieved).count() as u32,
        schema_total: data.achievements.len() as u32,
    })
}

/// Counts one more game as scanned and publishes the new progress - clears it once every game in
/// the pass has been counted.
async fn bump_scan_progress(
    app_handle: &AppHandle,
    steam_id: &str,
    state: &Mutex<AchievementUnlockerState>,
    checked: &AtomicU32,
    total: u32,
) {
    let n = checked.fetch_add(1, Ordering::SeqCst) + 1;
    {
        let mut s = state.lock().await;
        s.scan_progress = if n < total {
            Some(ScanProgress { checked: n, total })
        } else {
            None
        };
    }
    emit_state(app_handle, steam_id, state).await;
}

/// Phase 1 of one pass: scans every game in `backlog` concurrently across `worker_count` workers,
/// removing from the queue (via `cache::remove`) any game that resolves to nothing left to unlock,
/// and returns every game that does. Reports live `ScanProgress` via `state`/the state event as
/// each game finishes, matching `main`'s scan-progress UI.
///
/// **Returns games in their original queue order, not scan-completion order** - each entry keeps
/// its original backlog index as it's pulled off the shared work-stealing queue, and the per-worker
/// results are sorted back into that order before returning. Without this, two games with the same
/// achievement-data fetch latency landing on different workers would come back in whatever order
/// each worker happened to finish scanning, silently discarding the queue position the user set
/// (including via drag-reorder) once `worker_count > 1` - `run_unlock_phase`'s own work-stealing
/// still means multiple games run concurrently, but which one is *offered to a free worker first*
/// should track queue order.
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_scan_phase(
    app_handle: &AppHandle,
    account: &GamesAccount,
    steam_id: &str,
    backlog: Vec<AchievementUnlockerEntry>,
    worker_count: u32,
    state: &Arc<Mutex<AchievementUnlockerState>>,
    excluded_app_ids: &Arc<Mutex<HashSet<u32>>>,
    stopped: &Arc<AtomicBool>,
) -> ScanPhaseResult {
    let total = backlog.len() as u32;
    {
        let mut s = state.lock().await;
        s.scan_progress = Some(ScanProgress { checked: 0, total });
    }
    emit_state(app_handle, steam_id, state).await;

    let idle = settings::get(app_handle, steam_id)
        .await
        .unwrap_or_default()
        .idle;
    // Best-effort playtime lookup for the max-playtime exclusion below - read once for the whole
    // pass rather than per game, same reasoning as `auto_idle::rotation`'s batch building.
    let playtime_by_app_id: Arc<HashMap<u32, u64>> = Arc::new(
        crate::games::commands::get_owned_games_cache(app_handle.clone(), steam_id.to_string())
            .unwrap_or_default()
            .into_iter()
            .map(|g| (g.app_id, g.playtime_forever_minutes))
            .collect(),
    );

    let queue = Arc::new(Mutex::new(VecDeque::from_iter(
        backlog.into_iter().enumerate(),
    )));
    let checked = Arc::new(AtomicU32::new(0));
    // See `ScanOutcome` - `deferred` holds every game left queued because Steam couldn't serve it,
    // `steam_unavailable` additionally stops every worker from scanning further.
    let deferred: Arc<Mutex<Vec<DeferredGame>>> = Arc::new(Mutex::new(Vec::new()));
    let steam_unavailable = Arc::new(AtomicBool::new(false));
    let mut handles = Vec::new();

    for _ in 0..worker_count {
        let queue = queue.clone();
        let checked = checked.clone();
        let app_handle = app_handle.clone();
        let account = account.clone();
        let steam_id = steam_id.to_string();
        let state = state.clone();
        let stopped = stopped.clone();
        let playtime_by_app_id = playtime_by_app_id.clone();
        let excluded_app_ids = excluded_app_ids.clone();
        let deferred = deferred.clone();
        let steam_unavailable = steam_unavailable.clone();

        handles.push(tokio::spawn(async move {
            let mut ready = Vec::new();
            loop {
                if stopped.load(Ordering::SeqCst) || steam_unavailable.load(Ordering::SeqCst) {
                    break;
                }
                let entry = { queue.lock().await.pop_front() };
                let Some((queue_index, entry)) = entry else { break };

                let playtime = playtime_by_app_id.get(&entry.app_id).copied().unwrap_or(0);
                let over_cap = max_playtime_applies(idle, &excluded_app_ids, entry.app_id).await
                    && crate::max_playtime::settings::is_over_cap(
                        &app_handle,
                        &steam_id,
                        entry.app_id,
                        playtime,
                    )
                    .await
                    .unwrap_or(false);
                if over_cap {
                    if let Err(e) = cache::remove(&app_handle, &steam_id, entry.app_id).await {
                        tracing::warn!(app_id = entry.app_id, error = %e.code(), "achievement unlocker: failed to remove over-max-playtime game from queue");
                    } else {
                        tracing::info!(app_id = entry.app_id, "achievement unlocker: removed over-max-playtime game from queue");
                    }
                    add_completed(
                        &state,
                        entry.app_id,
                        &entry.name,
                        0,
                        0,
                        CompletedUnlockReason::MaxPlaytime,
                    )
                    .await;
                    bump_scan_progress(&app_handle, &steam_id, &state, &checked, total).await;
                    continue;
                }

                let outcome = scan_game(&app_handle, &account, &steam_id, &entry).await;
                bump_scan_progress(&app_handle, &steam_id, &state, &checked, total).await;

                let (code, client_wide) = match outcome {
                    ScanOutcome::Scanned(scanned) => {
                        if scanned.achievements.is_empty() {
                            if let Err(e) = cache::remove(&app_handle, &steam_id, entry.app_id).await
                            {
                                tracing::warn!(app_id = entry.app_id, error = %e.code(), "achievement unlocker: failed to remove exhausted game from queue");
                            }
                            add_completed(
                                &state,
                                entry.app_id,
                                &entry.name,
                                0,
                                0,
                                CompletedUnlockReason::NothingToUnlock,
                            )
                            .await;
                            emit_state(&app_handle, &steam_id, &state).await;
                        } else {
                            ready.push((queue_index, scanned));
                        }
                        continue;
                    }
                    ScanOutcome::Deferred(code) => (code, false),
                    ScanOutcome::SteamUnavailable(code) => {
                        steam_unavailable.store(true, Ordering::SeqCst);
                        (code, true)
                    }
                };
                deferred.lock().await.push(DeferredGame {
                    app_id: entry.app_id,
                    name: entry.name.clone(),
                    code,
                    client_wide,
                });
            }
            ready
        }));
    }

    let mut ready = Vec::new();
    for handle in handles {
        if let Ok(mut v) = handle.await {
            ready.append(&mut v);
        }
    }
    ready.sort_by_key(|(queue_index, _)| *queue_index);

    {
        let mut s = state.lock().await;
        s.scan_progress = None;
    }
    emit_state(app_handle, steam_id, state).await;

    let deferred = std::mem::take(&mut *deferred.lock().await);
    ScanPhaseResult {
        ready: ready.into_iter().map(|(_, scanned)| scanned).collect(),
        deferred,
    }
}
