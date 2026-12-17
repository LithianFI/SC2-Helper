//! When armies first met: the first time both sides together lost a fight's worth of army.
//!
//! Army losses only, so a scouting worker or a raided building doesn't count. In 1v1s
//! (yours, and pro games from 2025 tournaments) the first such window fell at a median of
//! about 6:00 for you and 5:45 for pros, with early harass (an Adept, a few Zerglings) staying
//! under the threshold.

use sc2_model::{GameLoop, StatsSnapshot};
use std::collections::BTreeMap;

/// Army resources lost by all players together within [`FIGHT_WINDOW_SECONDS`]: about four
/// Stalkers or eight Roaches' worth.
const FIGHT_MIN_RESOURCES: i32 = 400;
const FIGHT_WINDOW_SECONDS: f64 = 30.0;

/// The end of the first window in which the armies lost [`FIGHT_MIN_RESOURCES`] between them;
/// `None` if they never did.
pub fn first_fight(stats: &[StatsSnapshot]) -> Option<GameLoop> {
    let window = GameLoop::from_seconds(FIGHT_WINDOW_SECONDS).0;
    let mut by_player: BTreeMap<u8, Vec<&StatsSnapshot>> = BTreeMap::new();
    for snapshot in stats {
        by_player
            .entry(snapshot.player_id)
            .or_default()
            .push(snapshot);
    }
    // Army losses are running totals, so a window's losses are the difference across it.
    let lost_by = |snapshots: &[&StatsSnapshot], at: u32| {
        snapshots
            .iter()
            .take_while(|snapshot| snapshot.at.0 <= at)
            .last()
            .map_or(0, |snapshot| snapshot.army_lost)
    };
    let mut times: Vec<u32> = stats.iter().map(|snapshot| snapshot.at.0).collect();
    times.sort_unstable();
    times.dedup();
    times.into_iter().find_map(|at| {
        let start = at.saturating_sub(window);
        let lost: i32 = by_player
            .values()
            .map(|snapshots| lost_by(snapshots, at) - lost_by(snapshots, start))
            .sum();
        (lost >= FIGHT_MIN_RESOURCES).then_some(GameLoop(at))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(seconds: f64, player_id: u8, army_lost: i32) -> StatsSnapshot {
        StatsSnapshot {
            at: GameLoop::from_seconds(seconds),
            player_id,
            minerals: 0,
            vespene: 0,
            minerals_per_minute: 0,
            vespene_per_minute: 0,
            workers_active: 0,
            supply_used: 0,
            supply_cap: 0,
            army_value: 0,
            resources_lost: 0,
            resources_killed: 0,
            army_lost,
            army_killed: 0,
        }
    }

    #[test]
    fn both_sides_losses_within_the_window_make_a_fight() {
        let stats = [
            // Harass trickles in over minutes: 300 in all, never 400 within 30 s.
            snapshot(120.0, 1, 100),
            snapshot(120.0, 2, 0),
            snapshot(200.0, 1, 200),
            snapshot(280.0, 1, 300),
            // Then a fight: 250 + 250 within 30 s.
            snapshot(330.0, 1, 450),
            snapshot(330.0, 2, 150),
            snapshot(350.0, 1, 550),
            snapshot(350.0, 2, 250),
        ];
        assert_eq!(first_fight(&stats), Some(GameLoop::from_seconds(350.0)));
    }

    #[test]
    fn no_fight_without_enough_losses() {
        let stats = [snapshot(100.0, 1, 50), snapshot(500.0, 2, 300)];
        assert_eq!(first_fight(&stats), None);
    }
}
