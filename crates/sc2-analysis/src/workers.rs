use sc2_model::{GameLoop, StatsSnapshot};

/// Game times at which worker counts are reported.
pub const WORKER_CHECKPOINT_MINUTES: &[u32] = &[3, 5, 7, 10];
const SECONDS_PER_MINUTE: f64 = 60.0;

/// Worker count at each checkpoint (latest snapshot at or before it), skipping
/// checkpoints after the game ended. `snapshots` must be one player's, in time order.
pub fn workers_at_checkpoints(
    snapshots: &[&StatsSnapshot],
    game_end: GameLoop,
) -> Vec<(GameLoop, i32)> {
    WORKER_CHECKPOINT_MINUTES
        .iter()
        .map(|&minutes| GameLoop::from_seconds(f64::from(minutes) * SECONDS_PER_MINUTE))
        .filter(|&at| at <= game_end)
        .filter_map(|at| {
            let latest = snapshots
                .iter()
                .take_while(|snapshot| snapshot.at <= at)
                .last()?;
            Some((at, latest.workers_active))
        })
        .collect()
}
