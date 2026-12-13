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
/// Only the early game counts: later on, players stop injecting once they're maxed out,
/// which would make long games look worse.
pub const INJECT_WINDOW_MINUTES: f64 = 10.0;

/// Lair and Hive are morphs of a Hatchery, so they keep its unit type here.
const HATCHERY: &str = "Hatchery";
const LARVA: &str = "Larva";
const QUEEN: &str = "Queen";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InjectUsage {
    /// Injects that ran during the window.
    pub injects: u32,
    /// Summed over Hatcheries: time under inject, within the window.
    pub injected_seconds: f64,
    /// Summed over Hatcheries: time each was finished and a Queen existed, within the window.
    pub possible_seconds: f64,
}

pub fn inject_usage(units: &[UnitLife], player_id: u8, game_end: GameLoop) -> InjectUsage {
    let mut usage = InjectUsage {
        injects: 0,
        injected_seconds: 0.0,
        possible_seconds: 0.0,
    };
    let window_end = game_end.min(GameLoop::from_seconds(INJECT_WINDOW_MINUTES * 60.0));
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
        let end = hatchery.died_at.unwrap_or(game_end).min(window_end);
        let available = [Period::new(completed.max(first_queen), end)];
        if available[0].end <= available[0].start {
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
            .filter(|inject| inject.end > available[0].start && inject.start < available[0].end)
            .collect();
        usage.injects += injected.len() as u32;
        let covered = period::intersect(&period::merge(injected), &available);
        usage.injected_seconds += period::total_seconds(&covered);
        usage.possible_seconds += available[0].seconds();
    }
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
    use sc2_model::{MapPoint, UnitTag};

    const PLAYER: u8 = 1;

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
        let usage = inject_usage(&units, PLAYER, GameLoop::from_seconds(200.0));
        assert_eq!(usage.injects, 2);
        // Injected 101–159 of 100–200.
        assert!((usage.injected_seconds - 58.0).abs() < 0.1, "{usage:?}");
        assert!((usage.possible_seconds - 100.0).abs() < 0.1, "{usage:?}");
    }

    #[test]
    fn only_the_first_ten_minutes_count() {
        let mut units = vec![unit(1, HATCHERY, 0.0, None), unit(2, QUEEN, 540.0, None)];
        let mut tag = 10;
        // Runs 571–600 inside the window, then 600–629 outside.
        pop(&mut units, &mut tag, 1, 600.0);
        pop(&mut units, &mut tag, 1, 629.0);
        let usage = inject_usage(&units, PLAYER, GameLoop::from_seconds(900.0));
        assert_eq!(usage.injects, 1);
        assert!((usage.injected_seconds - 29.0).abs() < 0.1, "{usage:?}");
        assert!((usage.possible_seconds - 60.0).abs() < 0.1, "{usage:?}");
    }

    #[test]
    fn no_queen_means_nothing_to_measure() {
        let units = vec![unit(1, HATCHERY, 0.0, None)];
        let usage = inject_usage(&units, PLAYER, GameLoop::from_seconds(300.0));
        assert_eq!(usage.possible_seconds, 0.0);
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
        let usage = inject_usage(&units, PLAYER, GameLoop::from_seconds(200.0));
        assert_eq!(usage.injects, 1);
        // 100–200 for the first, 150–200 for the second.
        assert!((usage.possible_seconds - 150.0).abs() < 0.1, "{usage:?}");
        assert!((usage.injected_seconds - 29.0).abs() < 0.1, "{usage:?}");
    }
}
