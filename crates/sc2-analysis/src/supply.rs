//! Supply blocks: times a player was at their supply cap (below 200).
//!
//! Snapshots tell us supply used (including units queued, which reserve supply) only
//! every ~7 s, but the cap is known exactly from when supply structures finish. So a block
//! starts at the first snapshot showing used >= cap and ends at the first cap increase
//! after that, or at the next snapshot that is no longer blocked (units died), whichever
//! is first. Block starts can therefore be up to one snapshot interval late.

use crate::period::Period;
use sc2_model::{GameLoop, StatsSnapshot, UnitLife};

pub const MAX_SUPPLY: i32 = 200;
/// At or above this a player counts as maxed out: hardly any unit fits any more.
const MAXED_SUPPLY: i32 = 198;

/// Supply provided per structure or unit, for all races.
const SUPPLY_PROVIDERS: &[(&str, i32)] = &[
    ("Nexus", 15),
    ("Pylon", 8),
    ("CommandCenter", 15),
    ("SupplyDepot", 8),
    ("Hatchery", 6),
    ("Overlord", 8),
];

/// The exact supply cap over time, as `(from, cap)` steps in time order.
pub fn cap_steps(units: &[UnitLife], player_id: u8) -> Vec<(GameLoop, i32)> {
    let mut changes: Vec<(GameLoop, i32)> = Vec::new();
    for unit in units.iter().filter(|unit| unit.owner == player_id) {
        let Some(provided) = supply_provided(&unit.unit_type) else {
            continue;
        };
        let Some(completed_at) = unit.completed_at else {
            continue;
        };
        changes.push((completed_at, provided));
        if let Some(died_at) = unit.died_at {
            changes.push((died_at, -provided));
        }
    }
    changes.sort_by_key(|(at, _)| *at);

    let mut steps: Vec<(GameLoop, i32)> = Vec::new();
    let mut cap = 0;
    for (at, change) in changes {
        cap += change;
        match steps.last_mut() {
            Some(last) if last.0 == at => last.1 = cap,
            _ => steps.push((at, cap)),
        }
    }
    steps
}

/// Morphed forms (Orbital, Lair, Overseer, lowered depots) keep the supply of the
/// type they were created as, so only base types are listed.
fn supply_provided(unit_type: &str) -> Option<i32> {
    SUPPLY_PROVIDERS
        .iter()
        .find(|(name, _)| *name == unit_type)
        .map(|(_, provided)| *provided)
}

pub fn cap_at(steps: &[(GameLoop, i32)], at: GameLoop) -> i32 {
    steps
        .iter()
        .take_while(|(from, _)| *from <= at)
        .last()
        .map_or(0, |(_, cap)| *cap)
}

fn is_blocked(snapshot: &StatsSnapshot) -> bool {
    snapshot.supply_cap < MAX_SUPPLY && snapshot.supply_used >= snapshot.supply_cap
}

/// Merged periods where `holds` was true of the latest snapshot, from game start (the first
/// snapshot is at loop 1) to `game_end`. `snapshots` must be one player's, in time order.
pub fn while_snapshot(
    snapshots: &[&StatsSnapshot],
    game_end: GameLoop,
    holds: impl Fn(&StatsSnapshot) -> bool,
) -> Vec<Period> {
    let mut periods = Vec::new();
    for (index, snapshot) in snapshots.iter().enumerate() {
        if !holds(snapshot) {
            continue;
        }
        let until = snapshots.get(index + 1).map_or(game_end, |next| next.at);
        let start = if index == 0 { GameLoop(0) } else { snapshot.at };
        periods.push(Period::new(start, until.min(game_end)));
    }
    crate::period::merge(periods)
}

/// When the player was below maxed-out supply.
pub fn not_maxed(snapshots: &[&StatsSnapshot], game_end: GameLoop) -> Vec<Period> {
    while_snapshot(snapshots, game_end, |snapshot| {
        snapshot.supply_used < MAXED_SUPPLY
    })
}

/// `snapshots` must be one player's, in time order.
pub fn supply_blocks(
    snapshots: &[&StatsSnapshot],
    cap_steps: &[(GameLoop, i32)],
    game_end: GameLoop,
) -> Vec<Period> {
    let mut blocks = Vec::new();
    let mut index = 0;
    while index < snapshots.len() {
        if !is_blocked(snapshots[index]) {
            index += 1;
            continue;
        }
        let start = snapshots[index].at;
        let unblocked_at = snapshots[index + 1..]
            .iter()
            .find(|snapshot| !is_blocked(snapshot))
            .map_or(game_end, |snapshot| snapshot.at);
        let end =
            next_cap_raise(cap_steps, start).map_or(unblocked_at, |raise| raise.min(unblocked_at));
        blocks.push(Period::new(start, end));
        // A snapshot exactly at `end` may already show the next block.
        while index < snapshots.len() && snapshots[index].at < end.max(GameLoop(start.0 + 1)) {
            index += 1;
        }
    }
    blocks
}

fn next_cap_raise(steps: &[(GameLoop, i32)], after: GameLoop) -> Option<GameLoop> {
    let cap_then = cap_at(steps, after);
    steps
        .iter()
        .find(|(at, cap)| *at > after && *cap > cap_then)
        .map(|(at, _)| *at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_model::UnitTag;

    fn snapshot(at: u32, used: i32, cap: i32) -> StatsSnapshot {
        StatsSnapshot {
            at: GameLoop(at),
            player_id: 1,
            minerals: 0,
            vespene: 0,
            minerals_per_minute: 0,
            vespene_per_minute: 0,
            workers_active: 0,
            supply_used: used,
            supply_cap: cap,
            army_value: 0,
            resources_lost: 0,
            resources_killed: 0,
            army_lost: 0,
            army_killed: 0,
        }
    }

    fn structure(unit_type: &str, completed: u32, died: Option<u32>) -> UnitLife {
        UnitLife {
            tag: UnitTag(completed),
            owner: 1,
            unit_type: unit_type.into(),
            position: Default::default(),
            created_at: GameLoop(0),
            completed_at: Some(GameLoop(completed)),
            died_at: died.map(GameLoop),
            killed_by: None,
            killer: None,
            creator: None,
            type_changes: vec![],
        }
    }

    #[test]
    fn cap_follows_completions_and_deaths() {
        let units = vec![
            structure("Nexus", 0, None),
            structure("Pylon", 400, Some(900)),
            structure("Pylon", 400, None),
            structure("Probe", 10, None),
        ];
        let steps = cap_steps(&units, 1);
        assert_eq!(
            steps,
            vec![(GameLoop(0), 15), (GameLoop(400), 31), (GameLoop(900), 23)]
        );
        assert_eq!(cap_at(&steps, GameLoop(899)), 31);
    }

    #[test]
    fn block_ends_when_pylon_finishes() {
        let steps = vec![(GameLoop(0), 15), (GameLoop(500), 23)];
        let snaps = [
            snapshot(160, 14, 15),
            snapshot(320, 15, 15),
            snapshot(480, 15, 15),
            snapshot(640, 17, 23),
        ];
        let refs: Vec<&StatsSnapshot> = snaps.iter().collect();
        assert_eq!(
            supply_blocks(&refs, &steps, GameLoop(1000)),
            vec![Period::new(GameLoop(320), GameLoop(500))]
        );
    }

    #[test]
    fn maxed_is_not_blocked() {
        let snaps = [snapshot(160, 200, 200), snapshot(320, 200, 216)];
        let refs: Vec<&StatsSnapshot> = snaps.iter().collect();
        assert!(supply_blocks(&refs, &[], GameLoop(1000)).is_empty());
    }
}
