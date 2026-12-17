//! Inject (Spawn Larva) uptime: how much of the time each Hatchery was being injected.
//!
//! Injects are found from their result, not from commands: a finished inject makes three
//! larvae appear at once at the Hatchery, 29 s after the cast, while natural larvae appear
//! one at a time. Commands would also count spam clicks and casts without energy. An
//! inject still running when the game ends has no larvae yet and is missed.

use crate::period::{self, Period};
use sc2_model::{GameLoop, UnitLife};

// Balance values (LotV, patch 5.0.x); confirmed on replays: larvae appear 28.8–29.0 s
// after the inject command.
const INJECT_SECONDS: f64 = 29.0;
const LARVAE_PER_INJECT: usize = 3;
/// An inject's larvae appear within this of each other (0.4 s seen).
const POP_WINDOW_SECONDS: f64 = 1.0;

/// Lair and Hive are morphs of a Hatchery, so they keep its unit type here.
pub const HATCHERY: &str = "Hatchery";
pub const LARVA: &str = "Larva";
const QUEEN: &str = "Queen";

/// Over the whole game; a time range is cut from these by minute.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InjectUsage {
    /// When each inject started.
    pub starts: Vec<GameLoop>,
    /// Per Hatchery (so they may overlap each other): time under inject.
    pub injected: Vec<Period>,
    /// Per Hatchery: time it was finished and a Queen existed.
    pub possible: Vec<Period>,
}

/// `not_maxed` must be merged; time maxed out doesn't count, as injects can't be spent then.
pub fn inject_usage(
    units: &[UnitLife],
    player_id: u8,
    not_maxed: &[Period],
    game_end: GameLoop,
) -> InjectUsage {
    let mut usage = InjectUsage::default();
    let Some(first_queen) = first_queen(units, player_id) else {
        return usage;
    };
    let hatcheries = units
        .iter()
        .filter(|unit| unit.owner == player_id && unit.unit_type == HATCHERY);
    for hatchery in hatcheries {
        let Some(completed) = hatchery.completed_at else {
            continue;
        };
        let end = hatchery.died_at.unwrap_or(game_end).min(game_end);
        let available =
            period::intersect(&[Period::new(completed.max(first_queen), end)], not_maxed);
        if available.is_empty() {
            continue;
        }
        let injected: Vec<Period> = pops(units, hatchery)
            .into_iter()
            .map(|pop| {
                Period::new(
                    GameLoop::from_seconds(pop.as_seconds() - INJECT_SECONDS),
                    pop,
                )
            })
            .filter(|inject| {
                available
                    .iter()
                    .any(|part| inject.end > part.start && inject.start < part.end)
            })
            .collect();
        usage
            .starts
            .extend(injected.iter().map(|inject| inject.start));
        let covered = period::intersect(&period::merge(injected), &available);
        usage.injected.extend(covered);
        usage.possible.extend(available);
    }
    usage.starts.sort();
    usage
}

/// Queens are recorded when they finish.
fn first_queen(units: &[UnitLife], player_id: u8) -> Option<GameLoop> {
    units
        .iter()
        .filter(|unit| unit.owner == player_id && unit.unit_type == QUEEN)
        .map(|unit| unit.created_at)
        .min()
}

/// When each inject on `hatchery` finished: groups of three larvae from it at once.
fn pops(units: &[UnitLife], hatchery: &UnitLife) -> Vec<GameLoop> {
    let mut births: Vec<GameLoop> = units
        .iter()
        // Loop 0 is the starting larvae.
        .filter(|unit| unit.unit_type == LARVA && unit.created_at > GameLoop(0))
        .filter(|unit| unit.creator == Some(hatchery.tag))
        .map(|unit| unit.created_at)
        .collect();
    births.sort();
    let mut pops = Vec::new();
    let mut index = 0;
    while index < births.len() {
        let group_end = GameLoop::from_seconds(births[index].as_seconds() + POP_WINDOW_SECONDS);
        let size = births[index..]
            .iter()
            .take_while(|&&born| born <= group_end)
            .count();
        if size >= LARVAE_PER_INJECT {
            pops.push(births[index]);
            index += size;
        } else {
            index += 1;
        }
    }
    pops
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::period::total_seconds;
    use sc2_model::{MapPoint, UnitTag};

    const PLAYER: u8 = 1;
    const EVERYTHING: [Period; 1] = [Period {
        start: GameLoop(0),
        end: GameLoop(u32::MAX),
    }];

    fn unit(tag: u32, unit_type: &str, created: f64, creator: Option<u32>) -> UnitLife {
        let created_at = GameLoop::from_seconds(created);
        UnitLife {
            tag: UnitTag::from_parts(tag, 1),
            owner: PLAYER,
            unit_type: unit_type.to_owned(),
            position: MapPoint { x: 0, y: 0 },
            created_at,
            completed_at: Some(created_at),
            died_at: None,
            killed_by: None,
            killer: None,
            creator: creator.map(|tag| UnitTag::from_parts(tag, 1)),
            type_changes: Vec::new(),
        }
    }

    /// Three larvae from `hatchery` at `seconds`, 0.2 s apart.
    fn pop(units: &mut Vec<UnitLife>, next_tag: &mut u32, hatchery: u32, seconds: f64) {
        for offset in [0.0, 0.2, 0.4] {
            units.push(unit(*next_tag, LARVA, seconds + offset, Some(hatchery)));
            *next_tag += 1;
        }
    }

    #[test]
    fn uptime_from_larva_groups_from_the_first_queen() {
        let mut units = vec![unit(1, HATCHERY, 0.0, None), unit(2, QUEEN, 100.0, None)];
        let mut tag = 10;
        pop(&mut units, &mut tag, 1, 130.0);
        pop(&mut units, &mut tag, 1, 159.0);
        // Natural larvae, one at a time, are not injects.
        units.push(unit(99, LARVA, 140.0, Some(1)));
        units.push(unit(98, LARVA, 151.0, Some(1)));
        let usage = inject_usage(&units, PLAYER, &EVERYTHING, GameLoop::from_seconds(200.0));
        assert_eq!(usage.starts.len(), 2);
        // Injected 101–159 of 100–200.
        assert!(
            (total_seconds(&usage.injected) - 58.0).abs() < 0.1,
            "{usage:?}"
        );
        assert!(
            (total_seconds(&usage.possible) - 100.0).abs() < 0.1,
            "{usage:?}"
        );
    }

    #[test]
    fn counts_the_whole_game() {
        let mut units = vec![unit(1, HATCHERY, 0.0, None), unit(2, QUEEN, 540.0, None)];
        let mut tag = 10;
        pop(&mut units, &mut tag, 1, 600.0);
        pop(&mut units, &mut tag, 1, 629.0);
        let usage = inject_usage(&units, PLAYER, &EVERYTHING, GameLoop::from_seconds(900.0));
        assert_eq!(usage.starts.len(), 2);
        assert!(
            (total_seconds(&usage.injected) - 58.0).abs() < 0.1,
            "{usage:?}"
        );
        assert!(
            (total_seconds(&usage.possible) - 360.0).abs() < 0.1,
            "{usage:?}"
        );
    }

    #[test]
    fn no_queen_means_nothing_to_measure() {
        let units = vec![unit(1, HATCHERY, 0.0, None)];
        let usage = inject_usage(&units, PLAYER, &EVERYTHING, GameLoop::from_seconds(300.0));
        assert!(usage.possible.is_empty());
    }

    #[test]
    fn each_hatchery_counts_from_when_it_finished() {
        let mut units = vec![
            unit(1, HATCHERY, 0.0, None),
            unit(2, QUEEN, 100.0, None),
            unit(3, HATCHERY, 150.0, None),
        ];
        let mut tag = 10;
        pop(&mut units, &mut tag, 3, 190.0);
        let usage = inject_usage(&units, PLAYER, &EVERYTHING, GameLoop::from_seconds(200.0));
        assert_eq!(usage.starts.len(), 1);
        // 100–200 for the first, 150–200 for the second.
        assert!(
            (total_seconds(&usage.possible) - 150.0).abs() < 0.1,
            "{usage:?}"
        );
        assert!(
            (total_seconds(&usage.injected) - 29.0).abs() < 0.1,
            "{usage:?}"
        );
    }
}
