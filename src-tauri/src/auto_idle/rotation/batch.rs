use std::collections::HashSet;

use crate::idling::{IdleTarget, MAX_CONCURRENT_GAMES};

/// One queue entry as the batch planner sees it.
#[derive(Debug, Clone)]
pub(super) struct Candidate {
    pub(super) target: IdleTarget,
    /// Enabled and not finished for this run (over-cap games are already gone from the queue).
    pub(super) eligible: bool,
}

#[derive(Debug)]
pub(super) struct BatchPlan {
    pub(super) batch: Vec<IdleTarget>,
    /// The app id the next batch starts from, or `None` when every eligible game fit.
    pub(super) next_start: Option<u32>,
}

/// Picks the next batch - see this module's doc comment. Walks `candidates` from `start` (or from
/// the top when `start` is `None` or no longer queued), wrapping around once, and takes eligible
/// games until the free slots are used up. A game another feature already claims is included
/// without costing a slot (it's idling either way), so a batch never comes up short because of
/// overlap.
pub(super) fn plan_batch(
    candidates: &[Candidate],
    start: Option<u32>,
    others: &HashSet<u32>,
) -> BatchPlan {
    let free_slots = MAX_CONCURRENT_GAMES.saturating_sub(others.len());
    let len = candidates.len();
    let start_index = start
        .and_then(|app_id| candidates.iter().position(|c| c.target.app_id == app_id))
        .unwrap_or(0);

    let mut batch = Vec::new();
    let mut used_slots = 0;
    let mut next_start = None;
    for offset in 0..len {
        let candidate = &candidates[(start_index + offset) % len];
        if !candidate.eligible {
            continue;
        }
        if others.contains(&candidate.target.app_id) {
            batch.push(candidate.target.clone());
            continue;
        }
        if used_slots == free_slots {
            next_start = Some(candidate.target.app_id);
            break;
        }
        batch.push(candidate.target.clone());
        used_slots += 1;
    }
    BatchPlan { batch, next_start }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidates(count: u32) -> Vec<Candidate> {
        (1..=count)
            .map(|app_id| Candidate {
                target: IdleTarget {
                    app_id,
                    name: app_id.to_string(),
                },
                eligible: true,
            })
            .collect()
    }

    fn ids(plan: &BatchPlan) -> Vec<u32> {
        plan.batch.iter().map(|t| t.app_id).collect()
    }

    #[test]
    fn small_queue_fits_in_one_batch_with_nothing_to_rotate() {
        let plan = plan_batch(&candidates(10), None, &HashSet::new());
        assert_eq!(ids(&plan), (1..=10).collect::<Vec<_>>());
        assert_eq!(plan.next_start, None);
    }

    #[test]
    fn large_queue_fills_all_slots_and_points_at_the_next_game() {
        let plan = plan_batch(&candidates(100), None, &HashSet::new());
        assert_eq!(ids(&plan), (1..=32).collect::<Vec<_>>());
        assert_eq!(plan.next_start, Some(33));
    }

    #[test]
    fn short_last_batch_wraps_around_to_the_top() {
        let all = candidates(36);
        let first = plan_batch(&all, None, &HashSet::new());
        let second = plan_batch(&all, first.next_start, &HashSet::new());
        let expected: Vec<u32> = (33..=36).chain(1..=28).collect();
        assert_eq!(ids(&second), expected);
        assert_eq!(second.next_start, Some(29));
    }

    #[test]
    fn other_features_slots_shrink_the_batch() {
        let others: HashSet<u32> = [900, 901].into();
        let plan = plan_batch(&candidates(100), None, &others);
        assert_eq!(plan.batch.len(), 30);
        assert_eq!(plan.next_start, Some(31));
    }

    #[test]
    fn game_already_claimed_by_another_feature_costs_no_slot() {
        let others: HashSet<u32> = [5].into();
        let plan = plan_batch(&candidates(100), None, &others);
        // 31 free slots, plus game 5 riding along for free.
        assert_eq!(plan.batch.len(), 32);
        assert_eq!(plan.next_start, Some(33));
    }

    #[test]
    fn ineligible_games_are_skipped() {
        let mut all = candidates(40);
        for candidate in all.iter_mut().take(10) {
            candidate.eligible = false;
        }
        let plan = plan_batch(&all, None, &HashSet::new());
        assert_eq!(ids(&plan), (11..=40).collect::<Vec<_>>());
        assert_eq!(plan.next_start, None);
    }

    #[test]
    fn unknown_start_falls_back_to_the_top() {
        let plan = plan_batch(&candidates(40), Some(12345), &HashSet::new());
        assert_eq!(plan.batch.first().map(|t| t.app_id), Some(1));
    }

    #[test]
    fn no_free_slots_claims_nothing_but_remembers_the_start() {
        let others: HashSet<u32> = (1000..1032).collect();
        let plan = plan_batch(&candidates(5), None, &others);
        assert!(plan.batch.is_empty());
        assert_eq!(plan.next_start, Some(1));
    }

    #[test]
    fn empty_queue_plans_nothing() {
        let plan = plan_batch(&[], Some(1), &HashSet::new());
        assert!(plan.batch.is_empty());
        assert_eq!(plan.next_start, None);
    }
}
