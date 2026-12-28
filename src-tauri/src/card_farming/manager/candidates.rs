use std::collections::{HashMap, HashSet};

use tauri::AppHandle;

use crate::error::AppResult;
use crate::games;
use crate::hidden_games;

use super::MAX_CONCURRENT_FARMING;
use super::super::{blacklist, refund_window, scraper, settings, whitelist};
use super::super::{
    CompletedFarm, CompletedFarmReason, FarmingProgress, GameWithDrops, Phase, SteamCookies,
};

/// One owned-games-cache entry's worth of data this module's checks care about - bundles real
/// playtime (skip-settings, refund-window playtime threshold) and purchase recency (refund-window
/// date threshold) so [`resolve_candidates`] only needs one cache read/lookup per game instead of a
/// separate one per check.
#[derive(Debug, Clone, Copy, Default)]
struct CachedGameInfo {
    playtime_forever_minutes: u64,
    last_refund_eligible_purchase_unix_seconds: Option<i64>,
}

/// Best-effort `app_id -> `[`CachedGameInfo`]` lookup from the owned-games cache. A read failure
/// degrades to an empty map (every game reads as "nothing known") rather than failing the caller
/// outright.
fn owned_game_cache_lookup(app_handle: &AppHandle, steam_id: &str) -> HashMap<u32, CachedGameInfo> {
    games::commands::get_owned_games_cache(app_handle.clone(), steam_id.to_string())
        .unwrap_or_default()
        .into_iter()
        .map(|g| {
            (
                g.app_id,
                CachedGameInfo {
                    playtime_forever_minutes: g.playtime_forever_minutes,
                    last_refund_eligible_purchase_unix_seconds: g
                        .last_refund_eligible_purchase_unix_seconds,
                },
            )
        })
        .collect()
}

/// Pure filter check, split out so it's unit-testable without network/settings-file I/O - checks
/// `skip_no_playtime`/`farm_unplayed_only`/`skip_refundable_games` against a game's cached real
/// playtime/purchase data. Returns the specific reason it should be excluded, or `None` if it passes
/// every check.
fn filter_reason(
    cached: CachedGameInfo,
    farming_settings: &settings::CardFarmingSettings,
    now_unix_seconds: i64,
) -> Option<CompletedFarmReason> {
    if farming_settings.skip_no_playtime && cached.playtime_forever_minutes == 0 {
        return Some(CompletedFarmReason::SkippedUnplayed);
    }
    if farming_settings.farm_unplayed_only && cached.playtime_forever_minutes > 0 {
        return Some(CompletedFarmReason::SkippedPlayed);
    }
    if farming_settings.skip_refundable_games
        && refund_window::farmable_at_if_in_refund_window(
            cached.last_refund_eligible_purchase_unix_seconds,
            cached.playtime_forever_minutes,
            now_unix_seconds,
        )
        .is_some()
    {
        return Some(CompletedFarmReason::RefundWindow);
    }
    None
}

/// A game's total playtime for the max-playtime check - the higher of the owned-games cache and this
/// pass's badge-page scrape. The cache only reflects the last `get_owned_games` fetch, so on its own
/// it would never see the playtime this session is adding; the scrape is fresh every pass, but only
/// reports tenths of an hour, and reads as `0.0` for a game whose row shows no playtime.
fn current_playtime_minutes(cached_minutes: u64, scraped_hours: f32) -> u64 {
    cached_minutes.max((scraped_hours * 60.0).round() as u64)
}

/// Whether `game` has reached its effective max-playtime cap. A failed settings read counts as not
/// over the cap, so one unreadable file can't drop games from a session that could otherwise finish.
async fn is_over_max_playtime(
    app_handle: &AppHandle,
    steam_id: &str,
    game: &GameWithDrops,
    cached: CachedGameInfo,
) -> bool {
    let playtime = current_playtime_minutes(cached.playtime_forever_minutes, game.playtime_hours);
    crate::max_playtime::settings::is_over_cap(app_handle, steam_id, game.app_id, playtime)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(app_id = game.app_id, error = %e.code(), "card farming: failed to read max playtime settings");
            false
        })
}

pub(super) struct ResolvedCandidates {
    pub(super) ready: Vec<GameWithDrops>,
    pub(super) accumulating: Vec<GameWithDrops>,
}

/// Scrapes the current games-with-drops list, scopes it to the whitelist when non-empty, filters
/// through blacklist/`excluded_app_ids`/skip-settings, and classifies the survivors into
/// ready/accumulating. Read-only against `progress` (every game this session currently has
/// `active`) - only consulted to decide *which* completion reason applies, never mutated here;
/// `run_cycle` owns all `progress` mutation in one place after this returns.
///
/// A game can drop out of eligibility two distinct ways, reported differently:
/// - **Not found in the fresh scrape at all** - its remaining drops hit zero. `DropsExhausted` if
///   `progress` shows it was actively being farmed (a genuine finish), `NoDropsRemaining` otherwise
///   (only reachable for a whitelist member that turns out to have never had real drops - the
///   general pool is built directly from the scrape, so a zero-drops game can never enter it, and
///   therefore never enters `progress`, in the first place).
/// - **Found, but excluded by blacklist/`excluded_app_ids`/a skip setting** - only reported (with
///   the precise reason, and pruned from the whitelist) when the game is a current whitelist
///   member; a general-pool game hitting this case (only possible if a setting changed mid-session,
///   since the general pool is pre-filtered before a game ever enters `progress`) is dropped
///   silently - filters exclude quietly everywhere except an explicit whitelist membership, which
///   warrants an explanation since the user opted it in deliberately.
/// - **Found, but at its max-playtime cap** - follows the same rules, with one addition: a
///   general-pool game that was actively being farmed is reported too, because this session's own
///   idling is what pushed it over, so it can happen with no setting having changed. This re-check
///   every pass is also what stops a game mid-session, at most one restart-cycle after it crosses
///   the cap. While scrapes are failing, `run_cycle` re-runs the previous targets without coming
///   through here, so the cap isn't re-checked until a scrape succeeds again.
pub(super) async fn resolve_candidates(
    app_handle: &AppHandle,
    steam_id: &str,
    cookies: &SteamCookies,
    farming_settings: &settings::CardFarmingSettings,
    progress: &HashMap<u32, FarmingProgress>,
    excluded_app_ids: &HashSet<u32>,
    completed: &mut Vec<CompletedFarm>,
) -> AppResult<ResolvedCandidates> {
    let games = scraper::get_games_with_drops(steam_id, cookies).await?;
    let games_by_app_id: HashMap<u32, GameWithDrops> =
        games.into_iter().map(|g| (g.app_id, g)).collect();

    // Hidden games come straight from the scrape like any other, so they're treated as blacklisted
    // here (a hidden game being farmed is dropped silently, not reported as finished). Read before
    // the whitelist, which already leaves hidden games out: the other way around, a game hidden in
    // between would still be in the whitelist and get removed from it below as blacklisted.
    let mut blacklisted = hidden_games::cache::app_ids(app_handle, steam_id).await?;
    blacklisted.extend(
        blacklist::read(app_handle, steam_id)
            .await?
            .into_iter()
            .map(|entry| entry.app_id),
    );
    let whitelist_entries = whitelist::read(app_handle, steam_id).await?;
    let game_cache = owned_game_cache_lookup(app_handle, steam_id);
    let now = chrono::Utc::now().timestamp();

    let mut ready = Vec::new();
    let mut accumulating = Vec::new();
    let classify = |game: GameWithDrops,
                    ready: &mut Vec<GameWithDrops>,
                    accumulating: &mut Vec<GameWithDrops>| {
        if game.playtime_hours >= farming_settings.hours_until_farmable as f32 {
            ready.push(game);
        } else {
            accumulating.push(game);
        }
    };

    if !whitelist_entries.is_empty() {
        for entry in &whitelist_entries {
            if excluded_app_ids.contains(&entry.app_id) {
                continue;
            }
            let Some(game) = games_by_app_id.get(&entry.app_id).cloned() else {
                let reason = if progress.contains_key(&entry.app_id) {
                    CompletedFarmReason::DropsExhausted
                } else {
                    CompletedFarmReason::NoDropsRemaining
                };
                prune_whitelist_member(
                    app_handle,
                    steam_id,
                    entry.app_id,
                    entry.name.clone(),
                    0,
                    reason,
                    None,
                    completed,
                )
                .await;
                continue;
            };
            if blacklisted.contains(&game.app_id) {
                // Defensive only - the browse tab's mutually-exclusive toggle shouldn't let a game
                // land on both lists, but if it somehow does, it must not farm. No completion
                // report - blacklisting already has its own, separate semantics.
                if let Err(e) = whitelist::remove(app_handle, steam_id, game.app_id).await {
                    tracing::warn!(app_id = game.app_id, error = %e.code(), "card farming: failed to remove blacklisted game from whitelist");
                }
                continue;
            }
            let cached = game_cache.get(&game.app_id).copied().unwrap_or_default();
            if let Some(reason) = filter_reason(cached, farming_settings, now) {
                let farmable_at = if matches!(reason, CompletedFarmReason::RefundWindow) {
                    refund_window::farmable_at_if_in_refund_window(
                        cached.last_refund_eligible_purchase_unix_seconds,
                        cached.playtime_forever_minutes,
                        now,
                    )
                } else {
                    None
                };
                prune_whitelist_member(
                    app_handle,
                    steam_id,
                    game.app_id,
                    game.name.clone(),
                    game.remaining,
                    reason,
                    farmable_at,
                    completed,
                )
                .await;
                continue;
            }
            if is_over_max_playtime(app_handle, steam_id, &game, cached).await {
                prune_whitelist_member(
                    app_handle,
                    steam_id,
                    game.app_id,
                    game.name.clone(),
                    game.remaining,
                    CompletedFarmReason::MaxPlaytime,
                    None,
                    completed,
                )
                .await;
                continue;
            }
            classify(game, &mut ready, &mut accumulating);
        }
    } else {
        let mut over_max_playtime = HashSet::new();
        for (app_id, game) in &games_by_app_id {
            if excluded_app_ids.contains(app_id) || blacklisted.contains(app_id) {
                continue;
            }
            let cached = game_cache.get(app_id).copied().unwrap_or_default();
            if filter_reason(cached, farming_settings, now).is_some() {
                continue;
            }
            if is_over_max_playtime(app_handle, steam_id, game, cached).await {
                over_max_playtime.insert(*app_id);
                continue;
            }
            classify(game.clone(), &mut ready, &mut accumulating);
        }
        if !over_max_playtime.is_empty() {
            tracing::info!(
                steam_id,
                skipped = over_max_playtime.len(),
                "card farming: skipped games at their max playtime"
            );
        }

        // Anything still tracked in `progress` that the loop above didn't re-admit either
        // genuinely finished (not in the raw scrape at all), reached its max playtime, or was
        // excluded by a filter that changed mid-session (still in the raw scrape, just no longer
        // eligible) - only the first two are reported, see this fn's doc comment.
        let still_eligible: HashSet<u32> = ready
            .iter()
            .chain(accumulating.iter())
            .map(|g| g.app_id)
            .collect();
        for (app_id, prog) in progress {
            if still_eligible.contains(app_id) {
                continue;
            }
            if let Some(game) = games_by_app_id.get(app_id) {
                if over_max_playtime.contains(app_id) {
                    tracing::info!(app_id, name = %prog.name, "card farming: max playtime reached");
                    completed.push(CompletedFarm {
                        app_id: *app_id,
                        name: prog.name.clone(),
                        remaining: game.remaining,
                        reason: CompletedFarmReason::MaxPlaytime,
                        farmable_at: None,
                    });
                }
                continue;
            }
            tracing::info!(app_id, name = %prog.name, "card farming: drops exhausted");
            completed.push(CompletedFarm {
                app_id: *app_id,
                name: prog.name.clone(),
                remaining: 0,
                reason: CompletedFarmReason::DropsExhausted,
                farmable_at: None,
            });
        }
    }

    Ok(ResolvedCandidates {
        ready,
        accumulating,
    })
}

#[allow(clippy::too_many_arguments)]
async fn prune_whitelist_member(
    app_handle: &AppHandle,
    steam_id: &str,
    app_id: u32,
    name: String,
    remaining: u32,
    reason: CompletedFarmReason,
    farmable_at: Option<i64>,
    completed: &mut Vec<CompletedFarm>,
) {
    if let Err(e) = whitelist::remove(app_handle, steam_id, app_id).await {
        tracing::warn!(app_id, error = %e.code(), "card farming: failed to remove game from whitelist");
    }
    tracing::info!(app_id, name = %name, reason = ?reason, "card farming: removed game from whitelist");
    completed.push(CompletedFarm {
        app_id,
        name,
        remaining,
        reason,
        farmable_at,
    });
}

/// Picks exactly one phase from `candidates` and its target(s) - pure and unit-testable, no
/// network/lock access. `None` means nothing is eligible at all (the cycle should end).
pub(super) fn select_phase(
    candidates: &ResolvedCandidates,
    allow_multi_game_farming: bool,
) -> Option<(Phase, Vec<GameWithDrops>)> {
    if !candidates.ready.is_empty() {
        if allow_multi_game_farming {
            let mut ready = candidates.ready.clone();
            // Fewest remaining drops first - same tie-break the solo case uses below, now
            // deciding who gets priority for the limited concurrent-farm slots when there are
            // more than MAX_CONCURRENT_FARMING games ready at once. Capping here (not just
            // relying on `idling::claims`'s own downstream cap) matters because this list also
            // drives `state.active`/`progress` - without it, games beyond the cap would show as
            // "farming" while actually only getting a few seconds of real idle time per cycle
            // (during the restart-cycle's individual sweep), never the full main window.
            ready.sort_by_key(|g| g.remaining);
            ready.truncate(MAX_CONCURRENT_FARMING);
            Some((Phase::ReadyFarm, ready))
        } else {
            let target = candidates.ready.iter().min_by_key(|g| g.remaining)?.clone();
            Some((Phase::ReadyFarm, vec![target]))
        }
    } else if !candidates.accumulating.is_empty() {
        let mut accumulating = candidates.accumulating.clone();
        // Highest playtime_hours first - closest to `hours_until_farmable` gets priority for the
        // limited slots when there are more than MAX_CONCURRENT_FARMING accumulating at once.
        accumulating.sort_by(|a, b| {
            b.playtime_hours
                .partial_cmp(&a.playtime_hours)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        accumulating.truncate(MAX_CONCURRENT_FARMING);
        Some((Phase::BulkIdle, accumulating))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(app_id: u32, remaining: u32, playtime_hours: f32) -> GameWithDrops {
        GameWithDrops {
            app_id,
            name: format!("Game {app_id}"),
            remaining,
            playtime_hours,
        }
    }

    #[test]
    fn select_phase_prefers_ready_farm_over_bulk_idle() {
        let candidates = ResolvedCandidates {
            ready: vec![game(1, 3, 5.0)],
            accumulating: vec![game(2, 5, 1.0)],
        };
        let (phase, targets) = select_phase(&candidates, false).unwrap();
        assert_eq!(phase, Phase::ReadyFarm);
        assert_eq!(
            targets.iter().map(|g| g.app_id).collect::<Vec<_>>(),
            vec![1]
        );
    }

    #[test]
    fn select_phase_solo_picks_fewest_remaining_first() {
        let candidates = ResolvedCandidates {
            ready: vec![game(1, 5, 5.0), game(2, 2, 5.0), game(3, 8, 5.0)],
            accumulating: vec![],
        };
        let (phase, targets) = select_phase(&candidates, false).unwrap();
        assert_eq!(phase, Phase::ReadyFarm);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].app_id, 2);
    }

    #[test]
    fn select_phase_multi_game_farming_targets_every_ready_game() {
        let candidates = ResolvedCandidates {
            ready: vec![game(1, 5, 5.0), game(2, 2, 5.0)],
            accumulating: vec![],
        };
        let (phase, targets) = select_phase(&candidates, true).unwrap();
        assert_eq!(phase, Phase::ReadyFarm);
        assert_eq!(targets.len(), 2);
    }

    #[test]
    fn select_phase_multi_game_farming_caps_at_max_concurrent_and_prioritizes_fewest_remaining() {
        // 40 ready games, remaining count equal to app_id (so app_id 0 has the fewest remaining,
        // app_id 39 the most) - only the 32 with the fewest remaining should be selected.
        let ready: Vec<GameWithDrops> = (0..40).map(|i| game(i, i, 5.0)).collect();
        let candidates = ResolvedCandidates {
            ready,
            accumulating: vec![],
        };
        let (phase, targets) = select_phase(&candidates, true).unwrap();
        assert_eq!(phase, Phase::ReadyFarm);
        assert_eq!(targets.len(), MAX_CONCURRENT_FARMING);
        assert!(targets.iter().any(|g| g.app_id == 0));
        assert!(targets.iter().any(|g| g.app_id == 31));
        assert!(!targets.iter().any(|g| g.app_id == 32));
        assert!(!targets.iter().any(|g| g.app_id == 39));
    }

    #[test]
    fn select_phase_bulk_idle_when_nothing_ready() {
        let candidates = ResolvedCandidates {
            ready: vec![],
            accumulating: vec![game(1, 5, 1.0), game(2, 5, 2.5)],
        };
        let (phase, targets) = select_phase(&candidates, false).unwrap();
        assert_eq!(phase, Phase::BulkIdle);
        assert_eq!(targets.len(), 2);
    }

    #[test]
    fn select_phase_bulk_idle_prioritizes_closest_to_threshold_when_over_cap() {
        let accumulating: Vec<GameWithDrops> =
            (0..40).map(|i| game(i, 1, i as f32 * 0.1)).collect();
        let candidates = ResolvedCandidates {
            ready: vec![],
            accumulating,
        };
        let (phase, targets) = select_phase(&candidates, false).unwrap();
        assert_eq!(phase, Phase::BulkIdle);
        assert_eq!(targets.len(), MAX_CONCURRENT_FARMING);
        // Highest playtime_hours (closest to threshold) must be included - id 39 has the highest,
        // id 0 the lowest and must be excluded once there are more than the cap.
        assert!(targets.iter().any(|g| g.app_id == 39));
        assert!(!targets.iter().any(|g| g.app_id == 0));
    }

    #[test]
    fn select_phase_none_when_nothing_eligible() {
        let candidates = ResolvedCandidates {
            ready: vec![],
            accumulating: vec![],
        };
        assert!(select_phase(&candidates, false).is_none());
    }

    #[test]
    fn current_playtime_uses_the_higher_of_cache_and_scrape() {
        // A stale cache must not hide playtime this session added, and a row with no playtime
        // (reads as 0.0) must not hide what the cache already knows.
        assert_eq!(current_playtime_minutes(60, 2.5), 150);
        assert_eq!(current_playtime_minutes(150, 0.0), 150);
        assert_eq!(current_playtime_minutes(0, 0.0), 0);
    }

    #[test]
    fn current_playtime_rounds_scraped_hours_to_whole_minutes() {
        assert_eq!(current_playtime_minutes(0, 1.6), 96);
        assert_eq!(current_playtime_minutes(0, 0.1), 6);
    }

    fn cached(playtime_minutes: u64, purchase: Option<i64>) -> CachedGameInfo {
        CachedGameInfo {
            playtime_forever_minutes: playtime_minutes,
            last_refund_eligible_purchase_unix_seconds: purchase,
        }
    }

    fn settings_with(
        skip_no_playtime: bool,
        farm_unplayed_only: bool,
        skip_refundable_games: bool,
    ) -> settings::CardFarmingSettings {
        settings::CardFarmingSettings {
            skip_no_playtime,
            farm_unplayed_only,
            skip_refundable_games,
            ..Default::default()
        }
    }

    #[test]
    fn filter_reason_skips_unplayed_when_requested() {
        let s = settings_with(true, false, false);
        assert!(matches!(
            filter_reason(cached(0, None), &s, 0),
            Some(CompletedFarmReason::SkippedUnplayed)
        ));
    }

    #[test]
    fn filter_reason_skips_played_when_farm_unplayed_only() {
        let s = settings_with(false, true, false);
        assert!(matches!(
            filter_reason(cached(60, None), &s, 0),
            Some(CompletedFarmReason::SkippedPlayed)
        ));
    }

    #[test]
    fn filter_reason_none_when_no_filters_apply() {
        let s = settings_with(false, false, false);
        assert!(filter_reason(cached(0, None), &s, 0).is_none());
    }

    #[test]
    fn filter_reason_skips_refundable_when_inside_window() {
        let s = settings_with(false, false, true);
        let now = 1_000_000;
        assert!(matches!(
            filter_reason(cached(0, Some(now)), &s, now),
            Some(CompletedFarmReason::RefundWindow)
        ));
    }

    #[test]
    fn filter_reason_refund_window_ignored_when_setting_off() {
        let s = settings_with(false, false, false);
        let now = 1_000_000;
        assert!(filter_reason(cached(0, Some(now)), &s, now).is_none());
    }
}
