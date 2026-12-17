//! Idle larvae: time each Hatchery sat at three or more larvae, when it makes no more on its
//! own. Larvae waiting there are production the player could have spent.
//!
//! Every larva's creator is its Hatchery (starting larvae too; checked on 105 replays), and a
//! larva stops being one when it morphs into an Egg.

use crate::inject::{HATCHERY, LARVA};
use crate::period::{self, Period};
use sc2_model::{GameLoop, UnitLife, UnitTag};
use std::collections::HashMap;

/// A Hatchery stops spawning larvae on its own at this many.
const NATURAL_LARVA_LIMIT: i32 = 3;

/// Over the whole game; a time range is cut from these by minute.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LarvaUsage {
    /// Per Hatchery (so they may overlap each other): time at three or more larvae.
    pub idle: Vec<Period>,
    /// Per Hatchery: time it was finished, while the player was not maxed out.
    pub possible: Vec<Period>,
}

/// `not_maxed` must be merged.
pub fn larva_usage(
    units: &[UnitLife],
    player_id: u8,
    not_maxed: &[Period],
    game_end: GameLoop,
) -> LarvaUsage {
    let larvae = larvae_by_hatchery(units, game_end);
    let mut usage = LarvaUsage::default();
    let hatcheries = units
        .iter()
        .filter(|unit| unit.owner == player_id && unit.unit_type == HATCHERY);
    for hatchery in hatcheries {
        let Some(completed) = hatchery.completed_at else {
            continue;
        };
        let alive = [Period::new(
            completed,
            hatchery.died_at.unwrap_or(game_end).min(game_end),
        )];
        let possible = period::intersect(&alive, not_maxed);
        let full = at_limit(larvae.get(&hatchery.tag).map_or(&[][..], Vec::as_slice));
        usage.idle.extend(period::intersect(&full, &possible));
        usage.possible.extend(possible);
    }
    usage
}

/// When each Hatchery's larvae were larvae, by Hatchery.
fn larvae_by_hatchery(units: &[UnitLife], game_end: GameLoop) -> HashMap<UnitTag, Vec<Period>> {
    let mut by_hatchery: HashMap<UnitTag, Vec<Period>> = HashMap::new();
    for larva in units.iter().filter(|unit| unit.unit_type == LARVA) {
        let Some(hatchery) = larva.creator else {
            continue;
        };
        let morphed = larva.type_changes.first().map(|(at, _)| *at);
        let end = [larva.died_at, morphed, Some(game_end)]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(game_end);
        by_hatchery
            .entry(hatchery)
            .or_default()
            .push(Period::new(larva.created_at, end));
    }
    by_hatchery
}

/// Merged periods where at least `NATURAL_LARVA_LIMIT` of `larvae` existed at once.
fn at_limit(larvae: &[Period]) -> Vec<Period> {
    // Ends sort before starts at the same loop, so a larva replaced on the same loop
    // doesn't count as an extra one.
    let mut changes: Vec<(GameLoop, i32)> = larvae
        .iter()
        .flat_map(|larva| [(larva.start, 1), (larva.end, -1)])
        .collect();
    changes.sort();
    let mut periods = Vec::new();
    let mut count = 0;
    let mut since = None;
    for (at, change) in changes {
        count += change;
        match (count >= NATURAL_LARVA_LIMIT, since) {
            (true, None) => since = Some(at),
            (false, Some(start)) => {
                periods.push(Period::new(start, at));
                since = None;
            }
            _ => {}
        }
    }
    period::merge(periods)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::period::total_seconds;
    use sc2_model::MapPoint;

    const PLAYER: u8 = 1;

    fn at(seconds: f64) -> GameLoop {
        GameLoop::from_seconds(seconds)
    }

    fn unit(tag: u32, unit_type: &str, created: f64, creator: Option<u32>) -> UnitLife {
        UnitLife {
            tag: UnitTag::from_parts(tag, 1),
            owner: PLAYER,
            unit_type: unit_type.to_owned(),
            position: MapPoint { x: 0, y: 0 },
            created_at: at(created),
            completed_at: Some(at(created)),
            died_at: None,
            killed_by: None,
            killer: None,
            creator: creator.map(|tag| UnitTag::from_parts(tag, 1)),
            type_changes: Vec::new(),
        }
    }

    fn larva(tag: u32, created: f64, egg_at: Option<f64>) -> UnitLife {
        let mut larva = unit(tag, LARVA, created, Some(1));
        larva.type_changes = egg_at
            .map(|seconds| (at(seconds), "Egg".to_owned()))
            .into_iter()
            .collect();
        larva
    }

    #[test]
    fn idle_while_three_larvae_wait() {
        let units = vec![
            unit(1, HATCHERY, 0.0, None),
            larva(10, 0.0, Some(20.0)),
            larva(11, 0.0, None),
            larva(12, 0.0, None),
            // Back to three at 31 s.
            larva(13, 31.0, None),
        ];
        let everything = [Period::new(at(0.0), at(100.0))];
        let usage = larva_usage(&units, PLAYER, &everything, at(100.0));
        // 0–20, then 31–100.
        assert!((total_seconds(&usage.idle) - 89.0).abs() < 0.1, "{usage:?}");
        assert!(
            (total_seconds(&usage.possible) - 100.0).abs() < 0.1,
            "{usage:?}"
        );
    }

    #[test]
    fn maxed_out_time_does_not_count() {
        let units = vec![
            unit(1, HATCHERY, 0.0, None),
            larva(10, 0.0, None),
            larva(11, 0.0, None),
            larva(12, 0.0, None),
        ];
        let not_maxed = [Period::new(at(0.0), at(40.0))];
        let usage = larva_usage(&units, PLAYER, &not_maxed, at(100.0));
        assert!((total_seconds(&usage.idle) - 40.0).abs() < 0.1, "{usage:?}");
        assert!(
            (total_seconds(&usage.possible) - 40.0).abs() < 0.1,
            "{usage:?}"
        );
    }

    #[test]
    fn two_larvae_are_not_idle() {
        let units = vec![
            unit(1, HATCHERY, 0.0, None),
            larva(10, 0.0, None),
            larva(11, 0.0, None),
        ];
        let everything = [Period::new(at(0.0), at(100.0))];
        assert!(
            larva_usage(&units, PLAYER, &everything, at(100.0))
                .idle
                .is_empty()
        );
    }
}
