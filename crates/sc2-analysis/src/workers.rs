//! Worker count and income at fixed game times, comparable across games.

use sc2_model::{GameLoop, StatsSnapshot};

/// Game times at which worker counts and income are reported.
pub const CHECKPOINT_MINUTES: &[u32] = &[4, 6, 8, 10];
const SECONDS_PER_MINUTE: f64 = 60.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Checkpoint {
    pub at: GameLoop,
    pub workers: i32,
    /// Minerals + gas per minute.
    pub income: i32,
}

/// Workers and income at each checkpoint (latest snapshot at or before it), skipping
/// checkpoints after the game ended.
pub fn checkpoints(snapshots: &[&StatsSnapshot], game_end: GameLoop) -> Vec<Checkpoint> {
    CHECKPOINT_MINUTES
        .iter()
        .map(|&minutes| GameLoop::from_seconds(f64::from(minutes) * SECONDS_PER_MINUTE))
        .filter(|&at| at <= game_end)
        .filter_map(|at| {
            let latest = snapshots
                .iter()
                .take_while(|snapshot| snapshot.at <= at)
                .last()?;
            Some(Checkpoint {
                at,
                workers: latest.workers_active,
                income: latest.minerals_per_minute + latest.vespene_per_minute,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(at: u32, income: i32, workers: i32) -> StatsSnapshot {
        StatsSnapshot {
            at: GameLoop(at),
            player_id: 1,
            minerals: 0,
            vespene: 0,
            minerals_per_minute: income,
            vespene_per_minute: 0,
            workers_active: workers,
            supply_used: 0,
            supply_cap: 0,
            army_value: 0,
            resources_lost: 0,
            resources_killed: 0,
            army_lost: 0,
            army_killed: 0,
        }
    }

    #[test]
    fn checkpoints_take_the_latest_snapshot_and_stop_at_game_end() {
        let four_minutes = GameLoop::from_seconds(240.0);
        let stats = [
            snapshot(1, 500, 12),
            snapshot(four_minutes.0 - 10, 1800, 31),
        ];
        let refs: Vec<&StatsSnapshot> = stats.iter().collect();
        let points = checkpoints(&refs, GameLoop::from_seconds(300.0));
        assert_eq!(
            points,
            vec![Checkpoint {
                at: four_minutes,
                workers: 31,
                income: 1800
            }]
        );
    }
}
