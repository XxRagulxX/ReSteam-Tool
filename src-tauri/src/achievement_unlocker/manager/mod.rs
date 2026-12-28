//! The unlock automation loop, combining the queue (`cache`), settings/max-unlocks (`settings`),
//! and per-game order (`order`) into a running background task. Structurally mirrors
//! `card_farming::manager`: a `Manager` type owns at most one session per account (keyed by
//! resolved SteamID64), `start`/`stop` are idempotent, and the actual work runs as a
//! `tokio::spawn`ed task the manager doesn't otherwise touch.
//!
//! **Two-phase passes**: each pass first scans the *entire* current queue for achievement data
//! concurrently (dropping games with nothing left to unlock as it goes), then - only once scanning
//! is fully done - unlocks the games found to have achievements remaining, also concurrently up to
//! `worker_count` workers. Looping back to a fresh `cache::read` after each pass picks up games
//! added to the queue mid-run. `worker_count` (1, or up to [`MAX_CONCURRENT_GAMES`] for gamer-tier
//! accounts with `multipleGames` on) is resolved by the frontend and passed in as
//! `max_concurrent_games` - this module just clamps it, tier gating lives at the frontend call site.
//!
//! **`max_concurrent_games` is re-read at the start of every pass, not just once at session start**
//! - stored as a shared [`AtomicU32`] that `commands::update_achievement_unlocker_concurrency` can
//! update live, so a session started under Gamer tier re-clamps to 1 on its *next* pass after a
//! downgrade instead of continuing to unlock multiple games indefinitely.
//!
//! **Idling is claimed for the whole active set, not per-game** - `set_game_idling` tracks which
//! active app ids currently want to be idled (only past their initial delay, not schedule-waiting)
//! in one shared map, and re-announces this session's entire set as one owner claim via
//! `idling::claims::IdleClaimsRegistry::replace_owner_claim` whenever it changes, so it reconciles
//! with card farming's and manual idling's own claims instead of stomping on them.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Timelike;
use rand::Rng;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

use crate::async_utils::wait_ticking;
use crate::auto_idle;
use crate::card_farming;
use crate::error::AppResult;
use crate::games::commands::GamesAccount;
use crate::idling::{self, IdleTarget, IdlingManager};
use crate::steam_agent::{self, AgentManager};

use super::settings::ScheduleTime;
use super::{
    cache, settings, AchievementUnlockerState, ActiveGameProgress, CompletedUnlock,
    CompletedUnlockReason, UpcomingAchievement, ACHIEVEMENT_UNLOCKER_STATE_EVENT,
};

mod scan;
mod unlock;

use scan::{run_scan_phase, ScannedAchievement, ScannedGame, ScanPhaseResult, waiting_for_steam};
use unlock::run_unlock_phase;

/// Mirrors `idling`'s own concurrent-games cap (see `card_farming::manager`'s identical constant
/// and doc comment for why it's redefined locally rather than reaching into `idling`'s internals).
pub const MAX_CONCURRENT_GAMES: u32 = 32;

/// Grace period before a worker starts unlocking its first game for the session - matches `main`'s
/// hardcoded 10s.
pub(super) const INITIAL_DELAY: Duration = Duration::from_secs(10);

/// Wait between finishing one game and starting the next *when running single-game (worker_count
/// == 1) and the next game has no `delayBeforeFirstUnlock` of its own* - matches `main`'s
/// hardcoded 2 minutes. Skipped entirely in multi-game mode (each worker's games already overlap
/// in time, so there's no "switching" to pace) and skipped when the next game already has its own
/// configured delay (redundant otherwise).
pub(super) const INTER_GAME_DELAY: Duration = Duration::from_secs(120);

/// How long to wait before re-scanning when a pass found nothing to unlock only because Steam
/// couldn't serve the queued games right now (see [`ScanOutcome`]) - without a wait, the loop
/// would immediately re-scan and spin for as long as Steam stays closed or a game stays locked.
const DEFERRED_RESCAN_DELAY: Duration = Duration::from_secs(60);

/// How many of this session's unlocks [`AchievementUnlockerState::recent`] keeps, newest first.
pub const RECENT_LIMIT: usize = 10;

/// Whether the max-playtime cap applies to `app_id` in this session. The cap only limits playtime,
/// and unlocking on its own doesn't add any - only idling does - so a game this session will never
/// idle (idling turned off, or the user stopped it from the Idling page) keeps unlocking whatever
/// its playtime is, rather than being dequeued as "max playtime reached". An exclusion lasts the
/// rest of the session (see `remove_active_game`), so this can't flip back and resume counting
/// against the cap for the same game.
pub(super) async fn max_playtime_applies(
    idle: bool,
    excluded_app_ids: &Mutex<HashSet<u32>>,
    app_id: u32,
) -> bool {
    idle && !excluded_app_ids.lock().await.contains(&app_id)
}

/// Time a game has actually spent idling during [`unlock_game`], for estimating its playtime
/// forward from the cached baseline. Wall-clock time since the game started would also count
/// schedule waits and pauses for another session playing, neither of which adds Steam playtime,
/// and so would stop a game short of its real cap.
#[derive(Default)]
pub(super) struct IdlePlaytime {
    elapsed: Duration,
    started_at: Option<Instant>,
}

impl IdlePlaytime {
    fn set_idling(&mut self, idle: bool, now: Instant) {
        if idle {
            self.started_at.get_or_insert(now);
        } else if let Some(started_at) = self.started_at.take() {
            self.elapsed += now.duration_since(started_at);
        }
    }

    fn estimated_minutes(&self, baseline: u64, now: Instant) -> u64 {
        let elapsed = self.elapsed
            + self
                .started_at
                .map(|start| now.duration_since(start))
                .unwrap_or_default();
        baseline + elapsed.as_secs() / 60
    }
}

struct UnlockerSession {
    handle: JoinHandle<()>,
    stopped: Arc<AtomicBool>,
    state: Arc<Mutex<AchievementUnlockerState>>,
    /// Live-updatable worker count - see this module's doc comment on why a session-start-only
    /// value isn't enough. Re-read (and re-clamped) at the top of every pass in [`run_loop`].
    max_concurrent_games: Arc<AtomicU32>,
    /// Shared with the spawned `run_loop` task so [`AchievementUnlockerManager::
    /// remove_active_game`] can immediately drop a game's idling claim and, via
    /// `excluded_app_ids`, permanently block it from being re-idled for the rest of this session -
    /// see that method's doc comment for the resurrection this closes.
    idling_apps: Arc<Mutex<HashMap<u32, String>>>,
    excluded_app_ids: Arc<Mutex<HashSet<u32>>>,
    game_stops: Arc<GameStops>,
}

/// One stop flag per game a worker currently holds, so a single game can be stopped without ending
/// the session. [`unlock_game`] only watches its own game's flag, so stopping the whole session has
/// to set every one of them ([`Self::stop_all`]) as well as the session's own flag.
#[derive(Default)]
pub(super) struct GameStops(Mutex<HashMap<u32, Arc<AtomicBool>>>);

impl GameStops {
    /// Registers a game a worker just picked up. Reads `session_stopped` under the lock, so a
    /// session stop landing at the same moment is seen either here or by [`Self::stop_all`].
    async fn register(&self, app_id: u32, session_stopped: &AtomicBool) -> Arc<AtomicBool> {
        let mut flags = self.0.lock().await;
        let flag = Arc::new(AtomicBool::new(session_stopped.load(Ordering::SeqCst)));
        flags.insert(app_id, flag.clone());
        flag
    }

    async fn unregister(&self, app_id: u32) {
        self.0.lock().await.remove(&app_id);
    }

    async fn stop(&self, app_id: u32) {
        if let Some(flag) = self.0.lock().await.get(&app_id) {
            flag.store(true, Ordering::SeqCst);
        }
    }

    /// Call after setting the session's own flag - see [`Self::register`].
    async fn stop_all(&self) {
        for flag in self.0.lock().await.values() {
            flag.store(true, Ordering::SeqCst);
        }
    }
}

/// Tracks at most one unlocker session per account (keyed by resolved SteamID64, matching
/// `card_farming::CardFarmingManager`'s convention), each running as its own background task.
#[derive(Default)]
pub struct AchievementUnlockerManager {
    sessions: Mutex<HashMap<String, UnlockerSession>>,
}

impl AchievementUnlockerManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts an unlocker session for `steam_id` if one isn't already running - idempotent, same
    /// "a second call while one is already in flight just returns its current state" convention
    /// `card_farming::CardFarmingManager::start` already uses. Returns a default/not-running state
    /// (no task spawned) if the queue is currently empty.
    pub async fn start(
        &self,
        app_handle: &AppHandle,
        steam_id: String,
        account: GamesAccount,
        max_concurrent_games: u32,
    ) -> AppResult<AchievementUnlockerState> {
        {
            let sessions = self.sessions.lock().await;
            if let Some(session) = sessions.get(&steam_id) {
                return Ok(session.state.lock().await.clone());
            }
        }

        let queue = cache::read(app_handle, &steam_id).await?;
        if queue.is_empty() {
            return Ok(AchievementUnlockerState::default());
        }

        let worker_count = max_concurrent_games.clamp(1, MAX_CONCURRENT_GAMES);
        tracing::info!(
            steam_id,
            queue_len = queue.len(),
            worker_count,
            "achievement unlocker: session started"
        );
        let state = Arc::new(Mutex::new(AchievementUnlockerState {
            is_running: true,
            started_at_ms: chrono::Utc::now().timestamp_millis(),
            ..Default::default()
        }));
        let stopped = Arc::new(AtomicBool::new(false));
        let max_concurrent_games = Arc::new(AtomicU32::new(worker_count));
        let idling_apps: Arc<Mutex<HashMap<u32, String>>> = Arc::new(Mutex::new(HashMap::new()));
        let excluded_app_ids: Arc<Mutex<HashSet<u32>>> = Arc::new(Mutex::new(HashSet::new()));
        let game_stops = Arc::new(GameStops::default());

        let handle = tokio::spawn(run_loop(
            app_handle.clone(),
            steam_id.clone(),
            account,
            max_concurrent_games.clone(),
            state.clone(),
            stopped.clone(),
            idling_apps.clone(),
            excluded_app_ids.clone(),
            game_stops.clone(),
        ));

        let snapshot = state.lock().await.clone();
        self.sessions.lock().await.insert(
            steam_id,
            UnlockerSession {
                handle,
                stopped,
                state,
                max_concurrent_games,
                idling_apps,
                excluded_app_ids,
                game_stops,
            },
        );
        Ok(snapshot)
    }

    /// Live-updates `steam_id`'s running session's worker count, if one is running - a no-op
    /// otherwise (nothing to correct). Re-clamped the same way `start` clamps its initial value.
    /// Takes effect at the start of the session's *next* pass (see [`run_loop`]'s doc comment) -
    /// never interrupts whichever game is currently mid-unlock.
    pub async fn set_max_concurrent_games(&self, steam_id: &str, max_concurrent_games: u32) {
        if let Some(session) = self.sessions.lock().await.get(steam_id) {
            session.max_concurrent_games.store(
                max_concurrent_games.clamp(1, MAX_CONCURRENT_GAMES),
                Ordering::SeqCst,
            );
        }
    }

    /// Stops `steam_id`'s session if one is running - idempotent. Sets a flag and awaits the task's
    /// own cleanup rather than aborting it outright, same reasoning as `CardFarmingManager::stop`:
    /// aborting mid-`set_idle_games` call could leave a game idling with nothing left to stop it.
    pub async fn stop(&self, steam_id: &str) -> AppResult<()> {
        let session = self.sessions.lock().await.remove(steam_id);
        let Some(session) = session else {
            return Ok(());
        };
        session.stopped.store(true, Ordering::SeqCst);
        session.game_stops.stop_all().await;
        let _ = session.handle.await;
        Ok(())
    }

    /// Whether `steam_id` has a session actively working its queue - checked via the session's own
    /// `is_running` rather than map membership, since a session whose queue emptied naturally can
    /// still be tracked here after its loop has ended.
    pub async fn is_running(&self, steam_id: &str) -> bool {
        self.state(steam_id).await.is_running
    }

    pub async fn state(&self, steam_id: &str) -> AchievementUnlockerState {
        match self.sessions.lock().await.get(steam_id) {
            Some(session) => session.state.lock().await.clone(),
            None => AchievementUnlockerState::default(),
        }
    }

    /// Excludes `app_id` from idling for the rest of a running session for `steam_id` - the
    /// Idling page's per-card "stop" toggle already releases the actual idling claim via
    /// `idling::claims::IdleClaimsRegistry::release_app_id` (this session finds out its game
    /// stopped idling from that, not from here), but this manager tracks its own desired idling
    /// set (`idling_apps`) independently and would otherwise never learn a specific game was
    /// pulled out from under it - the next unrelated `set_game_idling` call (a different worker's
    /// game starting/stopping its own idling) re-announces this session's *entire* current
    /// `idling_apps` map, silently resurrecting the game the user just stopped. Removing it from
    /// `idling_apps` here closes that immediate resurrection path; recording it in
    /// `excluded_app_ids` additionally stops *this same* game's own worker from re-idling it later
    /// (e.g. resuming after a schedule-wait pause) - see `unlock_game`'s one
    /// `set_game_idling(..., true)` call site.
    ///
    /// Deliberately doesn't touch the achievement-unlocking work itself (the queue, `active`, or
    /// the worker currently processing this game) - unlike card farming, where idling *is* the
    /// entire activity, achievement unlocking only optionally idles a game
    /// (`settings::AchievementUnlockerSettings::idle`) as a side effect, so stopping a game's
    /// idling from the Idling page shouldn't also silently abandon its in-progress unlock queue
    /// entry. A no-op (`false`, nothing logged) if no session is running for `steam_id` or the
    /// game wasn't currently idling under it - `excluded_app_ids` is still recorded either way,
    /// pre-emptively covering a game mid-schedule-wait that hasn't started idling yet.
    pub async fn remove_active_game(&self, steam_id: &str, app_id: u32) -> bool {
        // See `CardFarmingManager::remove_active_game`'s identical doc comment for why the
        // manager-wide `sessions` lock is dropped before the per-session locks below.
        let (idling_apps, excluded_app_ids) = {
            let sessions = self.sessions.lock().await;
            let Some(session) = sessions.get(steam_id) else {
                return false;
            };
            (
                session.idling_apps.clone(),
                session.excluded_app_ids.clone(),
            )
        };
        excluded_app_ids.lock().await.insert(app_id);
        let removed = idling_apps.lock().await.remove(&app_id).is_some();
        if removed {
            tracing::info!(
                steam_id,
                app_id,
                "achievement unlocker: game excluded from idling for the rest of this session (manually stopped via idling page)"
            );
        }
        removed
    }

    /// Stops working on `app_id` in a running session, unlocking and idling both, and lets its
    /// worker move on to the next game - for a game the user just hid. The queue entry isn't
    /// touched: the hidden game is left out of later passes by `cache::read`, and unhiding it
    /// brings it back into the next one. Callers must hide the game before calling this, since a
    /// worker about to start it only checks the hidden list (see `run_unlock_phase`).
    pub async fn drop_game(&self, app_handle: &AppHandle, steam_id: &str, app_id: u32) {
        let (state, idling_apps, game_stops) = {
            let sessions = self.sessions.lock().await;
            let Some(session) = sessions.get(steam_id) else {
                return;
            };
            (
                session.state.clone(),
                session.idling_apps.clone(),
                session.game_stops.clone(),
            )
        };
        game_stops.stop(app_id).await;
        idling_apps.lock().await.remove(&app_id);

        let removed = {
            let mut s = state.lock().await;
            let before = s.active.len() + s.queued.len();
            s.active.retain(|g| g.app_id != app_id);
            s.queued.retain(|g| g.app_id != app_id);
            before != s.active.len() + s.queued.len()
        };
        if removed {
            tracing::info!(
                steam_id,
                app_id,
                "achievement unlocker: game dropped from session (hidden by the user)"
            );
            emit_state(app_handle, steam_id, &state).await;
        }
    }

    async fn remove(&self, steam_id: &str) {
        self.sessions.lock().await.remove(steam_id);
    }
}

/// Reason the outer loop in [`run_loop`] ended - only [`EndReason::QueueEmpty`] triggers next-task
/// chaining, mirroring `main`'s `finalize()` only ever being reached when the backlog is genuinely
/// empty (never on a user-initiated stop or a hard read error).
enum EndReason {
    Stopped,
    QueueEmpty,
    Error,
}

pub(super) async fn emit_state(
    app_handle: &AppHandle,
    steam_id: &str,
    state: &Mutex<AchievementUnlockerState>,
) {
    let snapshot = state.lock().await.clone();
    let _ = app_handle.emit(
        ACHIEVEMENT_UNLOCKER_STATE_EVENT,
        serde_json::json!({ "steamId": steam_id, "state": snapshot }),
    );
}

pub(in crate::achievement_unlocker::manager) async fn add_active(
    state: &Mutex<AchievementUnlockerState>,
    game: &ScannedGame,
    is_initial_delay: bool,
) {
    let mut s = state.lock().await;
    s.active.push(ActiveGameProgress {
        app_id: game.app_id,
        name: game.name.clone(),
        is_initial_delay,
        initial_delay_ends_at_ms: is_initial_delay
            .then(|| chrono::Utc::now().timestamp_millis() + INITIAL_DELAY.as_millis() as i64),
        is_waiting_for_schedule: false,
        achievement_count: game.achievement_count,
        upcoming: Vec::new(),
        unlocked: game.already_unlocked,
        total: game.schema_total,
    });
}

pub(super) async fn remove_active(state: &Mutex<AchievementUnlockerState>, app_id: u32) {
    let mut s = state.lock().await;
    s.active.retain(|g| g.app_id != app_id);
}

/// Records a game's outcome for this session's "finished" summary - see [`CompletedUnlock`]'s doc
/// comment for which exit paths call this (and which deliberately don't).
pub(super) async fn add_completed(
    state: &Mutex<AchievementUnlockerState>,
    app_id: u32,
    name: &str,
    unlocked: u32,
    total: u32,
    reason: CompletedUnlockReason,
) {
    let mut s = state.lock().await;
    s.completed.push(CompletedUnlock {
        app_id,
        name: name.to_string(),
        unlocked,
        total,
        reason,
    });
}

pub(super) async fn update_game(
    state: &Mutex<AchievementUnlockerState>,
    app_id: u32,
    f: impl FnOnce(&mut ActiveGameProgress),
) {
    let mut s = state.lock().await;
    if let Some(g) = s.active.iter_mut().find(|g| g.app_id == app_id) {
        f(g);
    }
}

/// Projects every achievement this session still has to unlock in one game, starting at
/// `achievements[start_index..]`, and when each will unlock: the first lands at
/// `now_ms + initial_delay_ms`, each subsequent one adds the *previous* achievement's own resolved
/// delay (`delays[i - 1]`) - the same values actually used to pace the real unlocks, so the
/// projection and the real wait can never disagree. `limit` is how many unlocks are left before the
/// game is done, so a per-game max-unlocks override doesn't list achievements it will never reach.
fn project_upcoming(
    achievements: &[ScannedAchievement],
    delays: &[u64],
    start_index: usize,
    initial_delay_ms: u64,
    limit: usize,
    now_ms: i64,
) -> Vec<UpcomingAchievement> {
    let mut unlock_at_ms = now_ms + initial_delay_ms as i64;
    achievements
        .iter()
        .zip(delays)
        .skip(start_index)
        .take(limit)
        .map(|(achievement, delay_ms)| {
            let upcoming = UpcomingAchievement {
                id: achievement.id.clone(),
                name: achievement.name.clone(),
                icon_locked: achievement.icon_locked.clone(),
                icon: achievement.icon.clone(),
                percent: achievement.percent,
                unlock_at_ms,
            };
            unlock_at_ms += *delay_ms as i64;
            upcoming
        })
        .collect()
}

/// Refreshes a running game's [`ActiveGameProgress::upcoming`] - see [`project_upcoming`].
pub(in crate::achievement_unlocker::manager) async fn update_upcoming(
    state: &Mutex<AchievementUnlockerState>,
    app_id: u32,
    achievements: &[ScannedAchievement],
    delays: &[u64],
    start_index: usize,
    initial_delay_ms: u64,
) {
    let now_ms = chrono::Utc::now().timestamp_millis();
    update_game(state, app_id, |g| {
        g.upcoming = project_upcoming(
            achievements,
            delays,
            start_index,
            initial_delay_ms,
            g.achievement_count as usize,
            now_ms,
        );
    })
    .await;
}

pub(super) fn random_delay_ms(min_minutes: u32, max_minutes: u32) -> u64 {
    let min_ms = min_minutes as u64 * 60_000;
    let max_ms = max_minutes as u64 * 60_000;
    if max_ms <= min_ms {
        return min_ms;
    }
    min_ms + rand::thread_rng().gen_range(0..=(max_ms - min_ms))
}

/// Whether the current local wall-clock time falls within `[from, to)`, wrapping past midnight if
/// `to` is earlier than `from` (an overnight schedule, e.g. 22:00 to 06:00) - ported from `main`'s
/// `isWithinSchedule` (`src/shared/utils/handleAutomation.ts`), just against `chrono::Local` instead
/// of `@internationalized/date`'s `Time`.
pub(super) fn is_within_schedule(from: ScheduleTime, to: ScheduleTime) -> bool {
    let now = chrono::Local::now();
    let current = (now.hour(), now.minute());
    let from_t = (from.hour as u32, from.minute as u32);
    let to_t = (to.hour as u32, to.minute as u32);
    if to_t < from_t {
        current >= from_t || current < to_t
    } else {
        current >= from_t && current < to_t
    }
}

/// Blocks until `is_within_schedule(from, to)` is true, re-checking every 60s (ticked via
/// [`wait_ticking`] so a stop takes effect within ~1s, not up to a full minute late) - returns
/// `true` if a stop was detected while waiting.
pub(super) async fn wait_until_in_schedule(
    from: ScheduleTime,
    to: ScheduleTime,
    stopped: &AtomicBool,
) -> bool {
    while !is_within_schedule(from, to) {
        if wait_ticking(Duration::from_secs(60), stopped).await {
            return true;
        }
    }
    false
}

/// Claims or releases `app_id` in this session's own desired idling set, then re-announces this
/// session's *entire* set as one owner claim via `idling::claims::IdleClaimsRegistry` while still
/// holding the lock - serializes concurrent announces from different workers into one consistent
/// sequence, same coarse-lock reasoning `achievement_unlocker::order`'s per-path lock map already
/// documents. The registry itself unions this claim with every other owner's (manual/auto-idle/
/// card-farming), so this no longer risks dropping games another owner started - see
/// `idling::claims`'s module doc comment.
pub(super) async fn set_game_idling(
    idling_apps: &Mutex<HashMap<u32, String>>,
    app_handle: &AppHandle,
    account: &GamesAccount,
    app_id: u32,
    name: &str,
    want_idling: bool,
) {
    let mut apps = idling_apps.lock().await;
    if want_idling {
        apps.insert(app_id, name.to_string());
        tracing::info!(app_id, name, "achievement unlocker: started idling");
    } else {
        apps.remove(&app_id);
        tracing::info!(app_id, name, "achievement unlocker: stopped idling");
    }
    let targets: Vec<IdleTarget> = apps
        .iter()
        .map(|(id, n)| IdleTarget {
            app_id: *id,
            name: n.clone(),
        })
        .collect();
    let agent_manager = app_handle.state::<AgentManager>();
    let idling_manager = app_handle.state::<IdlingManager>();
    let claims = app_handle.state::<idling::claims::IdleClaimsRegistry>();
    if let Err(e) = claims
        .replace_owner_claim(
            app_handle,
            agent_manager,
            idling_manager,
            account.clone(),
            idling::claims::OWNER_ACHIEVEMENT_UNLOCKER,
            targets,
        )
        .await
    {
        tracing::warn!(app_id, error = %e.code(), "achievement unlocker: failed to update the idling set");
    }
}

/// Once the queue is genuinely empty (see [`EndReason::QueueEmpty`]), starts whatever
/// `settings.next_task` names, if `next_task_checkbox` is on: `"cardFarming"` or `"autoIdle"`
/// (`auto_idle::commands::start_auto_idle_games`).
///
/// A plain `fn` returning a boxed trait object, not `async fn` (which would return an opaque
/// `impl Future`) - `card_farming::manager` has its own `maybe_start_next_task` that can chain
/// back into this exact module (`next_task: "achievementUnlocker"`), and each one's `tokio::spawn`
/// call (`CardFarmingManager::start`/`AchievementUnlockerManager::start`) already needs its own
/// session-loop function's hidden type to be `Send`. Left as `async fn`, that hidden-type
/// computation becomes genuinely self-referential across the two modules - rustc's opaque-type
/// resolver can't solve it ("fetching the hidden types of an opaque inside of the defining scope
/// is not supported"). Declaring the return type explicitly here (rather than letting it be
/// inferred) removes this function from that opaque-type graph entirely; `card_farming::manager`'s
/// own `maybe_start_next_task` needs the identical treatment for the same reason.
fn maybe_start_next_task<'a>(
    app_handle: &'a AppHandle,
    account: &'a GamesAccount,
    steam_id: &'a str,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'a>> {
    Box::pin(async move {
        let unlocker_settings = match settings::get(app_handle, steam_id).await {
            Ok(s) => s,
            Err(_) => return,
        };
        if !unlocker_settings.next_task_checkbox {
            return;
        }

        match unlocker_settings.next_task.as_deref() {
            Some("cardFarming") => {
                let agent_manager = app_handle.state::<AgentManager>();
                let card_farming_manager = app_handle.state::<card_farming::CardFarmingManager>();
                match card_farming::commands::start_farming(
                    app_handle.clone(),
                    agent_manager,
                    card_farming_manager,
                    account.clone(),
                    None,
                )
                .await
                {
                    Ok(_) => {
                        tracing::info!(
                            steam_id,
                            "achievement unlocker: queue empty, starting card farming next task"
                        )
                    }
                    Err(e) => {
                        tracing::warn!(steam_id, error = %e.code(), "achievement unlocker: failed to start next task (card farming)")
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
                            "achievement unlocker: queue empty, starting auto-idle next task"
                        )
                    }
                    Err(e) => {
                        tracing::warn!(steam_id, error = %e.code(), "achievement unlocker: failed to start next task (auto-idle)")
                    }
                }
            }
            _ => {}
        }
    })
}

/// The session itself: repeats scan-then-unlock passes until the queue is genuinely empty or a stop
/// is requested, then releases any idling this session claimed, clears the tracked state, chains
/// into the next task if configured (only on a genuine empty-queue ending), and deregisters itself
/// from the manager.
#[allow(clippy::too_many_arguments)]
async fn run_loop(
    app_handle: AppHandle,
    steam_id: String,
    account: GamesAccount,
    max_concurrent_games: Arc<AtomicU32>,
    state: Arc<Mutex<AchievementUnlockerState>>,
    stopped: Arc<AtomicBool>,
    idling_apps: Arc<Mutex<HashMap<u32, String>>>,
    excluded_app_ids: Arc<Mutex<HashSet<u32>>>,
    game_stops: Arc<GameStops>,
) {
    let end_reason;

    loop {
        if stopped.load(Ordering::SeqCst) {
            end_reason = EndReason::Stopped;
            break;
        }

        // Don't start a scan pass while another session is playing - a scan request landing in
        // the brief reconnect window right after a "playing elsewhere" kick fails, and
        // `scan_game` treats any failure as "nothing to unlock", which would silently drop that
        // game from the queue. See `steam_agent::playing`'s module doc.
        if steam_agent::wait_while_playing_blocked(&app_handle, &account, &stopped).await {
            end_reason = EndReason::Stopped;
            break;
        }

        let backlog = match cache::read(&app_handle, &steam_id).await {
            Ok(b) => b,
            Err(e) => {
                tracing::warn!(steam_id, error = %e.code(), "achievement unlocker: failed to read queue, ending session");
                end_reason = EndReason::Error;
                break;
            }
        };
        if backlog.is_empty() {
            end_reason = EndReason::QueueEmpty;
            break;
        }

        // Re-read fresh for every pass (see this module's doc comment) rather than once at
        // session start - the one point a subscription downgrade mid-run actually takes effect.
        let worker_count = max_concurrent_games
            .load(Ordering::SeqCst)
            .clamp(1, MAX_CONCURRENT_GAMES);

        let ScanPhaseResult { ready, deferred } = run_scan_phase(
            &app_handle,
            &account,
            &steam_id,
            backlog,
            worker_count,
            &state,
            &excluded_app_ids,
            &stopped,
        )
        .await;
        if stopped.load(Ordering::SeqCst) {
            end_reason = EndReason::Stopped;
            break;
        }
        if ready.is_empty() {
            let retry_at_ms =
                chrono::Utc::now().timestamp_millis() + DEFERRED_RESCAN_DELAY.as_millis() as i64;
            if let Some(waiting) = waiting_for_steam(&deferred, retry_at_ms) {
                tracing::info!(
                    steam_id,
                    reason = %waiting.reason,
                    wait_secs = DEFERRED_RESCAN_DELAY.as_secs(),
                    "achievement unlocker: Steam can't load any queued game right now, waiting before the next pass"
                );
                state.lock().await.waiting = Some(waiting);
                emit_state(&app_handle, &steam_id, &state).await;
                let was_stopped = wait_ticking(DEFERRED_RESCAN_DELAY, &stopped).await;
                state.lock().await.waiting = None;
                emit_state(&app_handle, &steam_id, &state).await;
                if was_stopped {
                    end_reason = EndReason::Stopped;
                    break;
                }
            }
            continue;
        }

        run_unlock_phase(
            &app_handle,
            &account,
            &steam_id,
            ready,
            worker_count,
            &state,
            &idling_apps,
            &excluded_app_ids,
            &game_stops,
            &stopped,
        )
        .await;
    }

    let had_idling = {
        let mut apps = idling_apps.lock().await;
        let had = !apps.is_empty();
        apps.clear();
        had
    };
    if had_idling {
        let agent_manager = app_handle.state::<AgentManager>();
        let idling_manager = app_handle.state::<IdlingManager>();
        let claims = app_handle.state::<idling::claims::IdleClaimsRegistry>();
        if let Err(e) = claims
            .replace_owner_claim(
                &app_handle,
                agent_manager,
                idling_manager,
                account.clone(),
                idling::claims::OWNER_ACHIEVEMENT_UNLOCKER,
                Vec::new(),
            )
            .await
        {
            tracing::warn!(steam_id, error = %e.code(), "achievement unlocker: failed to release idling on session end");
        }
    }

    {
        let mut s = state.lock().await;
        s.is_running = false;
        s.active.clear();
        s.scan_progress = None;
        s.queued.clear();
        s.waiting = None;
    }
    emit_state(&app_handle, &steam_id, &state).await;

    if matches!(end_reason, EndReason::QueueEmpty) {
        maybe_start_next_task(&app_handle, &account, &steam_id).await;
    }

    app_handle
        .state::<AchievementUnlockerManager>()
        .remove(&steam_id)
        .await;
    tracing::info!(steam_id, "achievement unlocker: session ended");
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::scan::{DeferredGame, ScannedAchievement, waiting_for_steam};

    #[tokio::test]
    async fn max_playtime_only_applies_to_a_game_that_will_idle() {
        let excluded = Mutex::new(HashSet::from([440]));
        assert!(max_playtime_applies(true, &excluded, 570).await);
        assert!(!max_playtime_applies(false, &excluded, 570).await);
        assert!(!max_playtime_applies(true, &excluded, 440).await);
    }

    #[tokio::test]
    async fn stopping_one_game_leaves_the_others_running() {
        let session_stopped = AtomicBool::new(false);
        let stops = GameStops::default();
        let hidden = stops.register(440, &session_stopped).await;
        let other = stops.register(570, &session_stopped).await;

        stops.stop(440).await;

        assert!(hidden.load(Ordering::SeqCst));
        assert!(!other.load(Ordering::SeqCst));
        assert!(!session_stopped.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn stopping_the_session_stops_every_game() {
        let session_stopped = AtomicBool::new(false);
        let stops = GameStops::default();
        let before = stops.register(440, &session_stopped).await;

        session_stopped.store(true, Ordering::SeqCst);
        stops.stop_all().await;
        let after = stops.register(570, &session_stopped).await;

        assert!(before.load(Ordering::SeqCst));
        assert!(after.load(Ordering::SeqCst));
    }

    fn scanned(id: &str) -> ScannedAchievement {
        ScannedAchievement {
            id: id.to_string(),
            name: id.to_string(),
            icon_locked: String::new(),
            icon: String::new(),
            percent: None,
            delay_next_unlock_ms: None,
        }
    }

    fn projected(start_index: usize, initial_delay_ms: u64, limit: usize) -> Vec<(String, i64)> {
        let achievements: Vec<_> = ["a", "b", "c", "d", "e", "f", "g"].map(scanned).into();
        let delays = [10, 20, 30, 40, 50, 60, 70];
        project_upcoming(
            &achievements,
            &delays,
            start_index,
            initial_delay_ms,
            limit,
            1_000,
        )
        .into_iter()
        .map(|u| (u.id, u.unlock_at_ms))
        .collect()
    }

    #[test]
    fn upcoming_lists_every_remaining_achievement_with_cumulative_delays() {
        let upcoming = projected(1, 5, 6);
        assert_eq!(upcoming.len(), 6);
        assert_eq!(upcoming[0], ("b".to_string(), 1_005));
        assert_eq!(upcoming[1], ("c".to_string(), 1_025));
        assert_eq!(upcoming[5], ("g".to_string(), 1_205));
    }

    #[test]
    fn upcoming_stops_at_the_max_unlocks_override() {
        let upcoming = projected(0, 0, 2);
        assert_eq!(
            upcoming,
            [("a".to_string(), 1_000), ("b".to_string(), 1_010)]
        );
    }

    #[test]
    fn upcoming_is_empty_past_the_last_achievement() {
        assert!(projected(7, 0, 3).is_empty());
    }

    fn deferred(app_id: u32, code: &str, client_wide: bool) -> DeferredGame {
        DeferredGame {
            app_id,
            name: format!("Game {app_id}"),
            code: code.to_string(),
            client_wide,
        }
    }

    #[test]
    fn nothing_deferred_means_no_waiting_notice() {
        assert!(waiting_for_steam(&[], 0).is_none());
    }

    #[test]
    fn a_family_lock_lists_the_locked_games() {
        let waiting = waiting_for_steam(
            &[
                deferred(1, "steam_game_unavailable", false),
                deferred(2, "steam_game_unavailable", false),
            ],
            42,
        )
        .expect("deferred games produce a notice");
        assert_eq!(waiting.reason, "steam_game_unavailable");
        assert_eq!(waiting.games.len(), 2);
        assert_eq!(waiting.retry_at_ms, 42);
    }

    #[test]
    fn a_client_wide_failure_wins_and_lists_no_games() {
        let waiting = waiting_for_steam(
            &[
                deferred(1, "steam_game_unavailable", false),
                deferred(2, "steam_not_ready", true),
            ],
            0,
        )
        .expect("deferred games produce a notice");
        assert_eq!(waiting.reason, "steam_not_ready");
        assert!(waiting.games.is_empty());
    }

    #[test]
    fn unlocking_without_idling_does_not_add_playtime() {
        let now = Instant::now();
        let playtime = IdlePlaytime::default();
        assert_eq!(
            playtime.estimated_minutes(100, now + Duration::from_secs(600)),
            100
        );
    }

    #[test]
    fn idling_while_unlocking_adds_whole_minutes() {
        let now = Instant::now();
        let mut playtime = IdlePlaytime::default();
        playtime.set_idling(true, now);
        assert_eq!(
            playtime.estimated_minutes(100, now + Duration::from_secs(59)),
            100
        );
        assert_eq!(
            playtime.estimated_minutes(100, now + Duration::from_secs(600)),
            110
        );
    }

    #[test]
    fn schedule_wait_does_not_consume_playtime_cap() {
        let now = Instant::now();
        let mut playtime = IdlePlaytime::default();
        let resumed = now + Duration::from_secs(600);
        assert_eq!(playtime.estimated_minutes(100, resumed), 100);
        playtime.set_idling(true, resumed);
        assert_eq!(
            playtime.estimated_minutes(100, resumed + Duration::from_secs(600)),
            110
        );
    }

    #[test]
    fn pause_preserves_idle_time_and_resumes_without_counting_the_wait() {
        let now = Instant::now();
        let mut playtime = IdlePlaytime::default();
        playtime.set_idling(true, now);
        playtime.set_idling(false, now + Duration::from_secs(30));
        let resumed = now + Duration::from_secs(3630);
        assert_eq!(playtime.estimated_minutes(100, resumed), 100);
        playtime.set_idling(true, resumed);
        assert_eq!(
            playtime.estimated_minutes(100, resumed + Duration::from_secs(30)),
            101
        );
    }
}
