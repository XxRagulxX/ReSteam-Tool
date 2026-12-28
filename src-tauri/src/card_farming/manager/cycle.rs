use std::sync::atomic::AtomicBool;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use tokio::sync::Notify;

use crate::async_utils::wait_ticking;
use crate::error::AppResult;
use crate::games::commands::GamesAccount;
use crate::idling::{self, IdleTarget, IdlingManager};
use crate::steam_agent::AgentManager;

/// How long the restart-cycle idles its target(s) before the first stop of each iteration.
const FULL_IDLE_DURATION: Duration = Duration::from_secs(5 * 60);
/// How long the restart-cycle pauses between the main idle window and the individual sweep.
const MICRO_PAUSE: Duration = Duration::from_secs(5);
/// How long each target gets idled, alone, during the restart-cycle's individual sweep.
const MICRO_IDLE_DURATION: Duration = Duration::from_secs(5);

pub(super) enum CycleOutcome {
    Completed,
    Stopped,
    Woken,
}

pub(super) async fn race_wait(
    duration: Duration,
    stopped: &AtomicBool,
    wake: &Notify,
) -> Option<CycleOutcome> {
    tokio::select! {
        stop_requested = wait_ticking(duration, stopped) => {
            stop_requested.then_some(CycleOutcome::Stopped)
        }
        _ = wake.notified() => Some(CycleOutcome::Woken),
    }
}

pub(super) async fn announce_idle_set(
    app_handle: &AppHandle,
    account: GamesAccount,
    targets: &[IdleTarget],
) -> AppResult<()> {
    let agent_manager = app_handle.state::<AgentManager>();
    let idling_manager = app_handle.state::<IdlingManager>();
    let claims = app_handle.state::<idling::claims::IdleClaimsRegistry>();
    claims
        .replace_owner_claim(
            app_handle,
            agent_manager,
            idling_manager,
            account,
            idling::claims::OWNER_CARD_FARMING,
            targets.to_vec(),
        )
        .await
        .map(|_| ())
}

/// Runs one full stop/pause/restart micro-cycle against `targets` - the same sequence whether
/// `targets.len()` is 1 (a solo ready-farm pick) or more (a bulk-idle batch, or a multi-game
/// ready-farm batch when `allow_multi_game_farming` is on): idle everything together for
/// [`FULL_IDLE_DURATION`], stop, pause [`MICRO_PAUSE`], then sweep every target individually
/// ([`MICRO_IDLE_DURATION`] each, stopped between each - exactly one target physically idling at any
/// instant during this step) before returning control to the caller for a fresh
/// re-scrape/reclassify. Every stop and start here is a real `IdleClaimsRegistry::
/// replace_owner_claim` call - cheap for agent mode (a single local IPC round trip to the daemon,
/// no Steam-side rate limit in this codebase) and for CLI mode (`IdlingManager::set_games` diffs
/// kill/spawn per process, fast even for a full batch) alike; the real wall-clock cost of the
/// individual sweep is the deliberate per-target dwell time itself, identical for both modes.
/// How long one [`run_restart_cycle`] over `target_count` games takes when nothing interrupts it -
/// the full idle, the pause, then a short individual sweep per target. Used only to stamp
/// [`FarmingState::next_check_at_ms`]; keep it in step with `run_restart_cycle`'s own waits.
pub(super) fn restart_cycle_duration(target_count: usize) -> Duration {
    FULL_IDLE_DURATION + MICRO_PAUSE + MICRO_IDLE_DURATION * target_count as u32
}

pub(super) async fn run_restart_cycle(
    app_handle: &AppHandle,
    account: &GamesAccount,
    targets: &[IdleTarget],
    stopped: &AtomicBool,
    wake: &Notify,
) -> CycleOutcome {
    if targets.is_empty() {
        return CycleOutcome::Completed;
    }

    if let Err(e) = announce_idle_set(app_handle, account.clone(), targets).await {
        tracing::warn!(error = %e.code(), "card farming: failed to start idling this cycle's targets");
    }
    if let Some(outcome) = race_wait(FULL_IDLE_DURATION, stopped, wake).await {
        let _ = announce_idle_set(app_handle, account.clone(), &[]).await;
        return outcome;
    }
    let _ = announce_idle_set(app_handle, account.clone(), &[]).await;

    if let Some(outcome) = race_wait(MICRO_PAUSE, stopped, wake).await {
        return outcome;
    }

    for target in targets {
        if let Err(e) =
            announce_idle_set(app_handle, account.clone(), std::slice::from_ref(target)).await
        {
            tracing::warn!(app_id = target.app_id, error = %e.code(), "card farming: failed to start idling during the individual sweep");
        }
        if let Some(outcome) = race_wait(MICRO_IDLE_DURATION, stopped, wake).await {
            let _ = announce_idle_set(app_handle, account.clone(), &[]).await;
            return outcome;
        }
        let _ = announce_idle_set(app_handle, account.clone(), &[]).await;
    }

    CycleOutcome::Completed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_cycle_duration_adds_one_short_sweep_per_target() {
        assert_eq!(restart_cycle_duration(0), FULL_IDLE_DURATION + MICRO_PAUSE);
        assert_eq!(
            restart_cycle_duration(3),
            FULL_IDLE_DURATION + MICRO_PAUSE + MICRO_IDLE_DURATION * 3
        );
    }
}
