//! Figures per game minute, so a time range (the early game, 6–12 min) can be cut from a
//! stored game: a range's value sums its minutes before working out ratios.

use crate::chrono::{ChronoMinute, ChronoUsage};
use crate::inject::InjectUsage;
use crate::larvae::LarvaUsage;
use crate::period::{self, Period};
use crate::worker_production::WorkerProduction;
use sc2_model::{GameLoop, StatsSnapshot};

/// One minute `[m:00, m+1:00)`; the game's last minute may be partial.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MinuteStats {
    pub supply_blocked_seconds: f64,
    /// Supply blocks that started in this minute.
    pub supply_blocks: u32,
    /// Workers at the minute's end, or at the game's end in its last minute.
    pub workers: i32,
    /// Regular stats snapshots in this minute, and their banked and income totals, for
    /// averages over a range.
    pub snapshots: u32,
    pub unspent_total: f64,
    pub income_total: f64,
    /// Protoss.
    pub chrono: Option<ChronoMinute>,
    /// Protoss and Terran: town hall time not training workers, out of the time it could.
    /// Named for Probes, as stored before Terran had it.
    pub probes: Option<IdleMinute>,
    /// Zerg: Hatchery time under inject, out of the time it could be.
    pub inject: Option<InjectMinute>,
    /// Zerg: Hatchery time at three or more larvae, out of its time.
    pub larvae: Option<IdleMinute>,
    /// Orders, selections and control group changes, for APM.
    pub actions: u32,
    /// Army resources lost and destroyed of the opponent's during the minute, for trades.
    pub army_lost: i32,
    pub army_killed: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct IdleMinute {
    pub idle_seconds: f64,
    pub possible_seconds: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InjectMinute {
    /// Injects that started in this minute.
    pub injects: u32,
    pub injected_seconds: f64,
    pub possible_seconds: f64,
}

pub struct MinuteInputs<'a> {
    pub snapshots: &'a [&'a StatsSnapshot],
    pub supply_blocks: &'a [Period],
    pub chrono: Option<&'a ChronoUsage>,
    pub probes: Option<&'a WorkerProduction>,
    pub inject: Option<&'a InjectUsage>,
    pub larvae: Option<&'a LarvaUsage>,
    /// When the player's actions happened.
    pub actions: &'a [GameLoop],
    pub game_end: GameLoop,
}

pub fn minute_stats(inputs: &MinuteInputs<'_>) -> Vec<MinuteStats> {
    let minutes = period::minute_count(inputs.game_end);
    // A replay saved before the game started has no minutes for its loop-0 snapshot to fall in.
    if minutes == 0 {
        return Vec::new();
    }
    let mut stats = vec![MinuteStats::default(); minutes];
    add_supply(&mut stats, inputs.supply_blocks);
    add_economy(&mut stats, inputs.snapshots, inputs.game_end);
    for at in inputs.actions.iter().filter(|at| **at <= inputs.game_end) {
        stats[period::minute_of(*at, minutes)].actions += 1;
    }
    if let Some(chrono) = inputs.chrono {
        for (minute, usage) in stats.iter_mut().zip(&chrono.by_minute) {
            minute.chrono = Some(*usage);
        }
    }
    if let Some(probes) = inputs.probes {
        let idle = idle_by_minute(&probes.idle, &probes.counted, minutes);
        for (minute, usage) in stats.iter_mut().zip(idle) {
            minute.probes = Some(usage);
        }
    }
    if let Some(larvae) = inputs.larvae {
        let idle = idle_by_minute(&larvae.idle, &larvae.possible, minutes);
        for (minute, usage) in stats.iter_mut().zip(idle) {
            minute.larvae = Some(usage);
        }
    }
    if let Some(inject) = inputs.inject {
        add_inject(&mut stats, inject);
    }
    stats
}

fn add_supply(stats: &mut [MinuteStats], blocks: &[Period]) {
    let minutes = stats.len();
    for block in blocks {
        stats[period::minute_of(block.start, minutes)].supply_blocks += 1;
    }
    for (minute, seconds) in stats
        .iter_mut()
        .zip(period::seconds_by_minute(blocks, minutes))
    {
        minute.supply_blocked_seconds = seconds;
    }
}

fn add_economy(stats: &mut [MinuteStats], snapshots: &[&StatsSnapshot], game_end: GameLoop) {
    let minutes = stats.len();
    for snapshot in regular(snapshots, game_end) {
        let minute = &mut stats[period::minute_of(snapshot.at, minutes)];
        minute.snapshots += 1;
        minute.unspent_total += f64::from(snapshot.minerals + snapshot.vespene);
        minute.income_total +=
            f64::from(snapshot.minerals_per_minute + snapshot.vespene_per_minute);
    }
    // The latest snapshot by a time; army figures are running totals, so a minute's share is
    // the difference between its end and its start.
    let latest = |at: GameLoop| {
        snapshots
            .iter()
            .take_while(|snapshot| snapshot.at <= at)
            .last()
    };
    for (index, minute) in stats.iter_mut().enumerate() {
        let start = GameLoop::from_seconds(index as f64 * sc2_model::SECONDS_PER_MINUTE);
        let end = GameLoop::from_seconds((index + 1) as f64 * sc2_model::SECONDS_PER_MINUTE)
            .min(game_end);
        let (before, after) = (latest(start), latest(end));
        minute.workers = after.map_or(0, |snapshot| snapshot.workers_active);
        let total = |snapshot: Option<&&StatsSnapshot>, value: fn(&StatsSnapshot) -> i32| {
            snapshot.map_or(0, |snapshot| value(snapshot))
        };
        minute.army_lost = total(after, |s| s.army_lost) - total(before, |s| s.army_lost);
        minute.army_killed = total(after, |s| s.army_killed) - total(before, |s| s.army_killed);
    }
}

/// The game appends extra, possibly duplicate snapshots at its end; averaging them would
/// weigh the end more, so only regular ones (strictly increasing, within the game) count.
fn regular<'a>(snapshots: &[&'a StatsSnapshot], game_end: GameLoop) -> Vec<&'a StatsSnapshot> {
    let mut kept: Vec<&StatsSnapshot> = Vec::new();
    for snapshot in snapshots.iter().filter(|snapshot| snapshot.at <= game_end) {
        if kept.last().is_none_or(|last| last.at < snapshot.at) {
            kept.push(snapshot);
        }
    }
    kept
}

fn add_inject(stats: &mut [MinuteStats], inject: &InjectUsage) {
    let minutes = stats.len();
    let injected = period::seconds_by_minute(&inject.injected, minutes);
    let possible = period::seconds_by_minute(&inject.possible, minutes);
    for (index, minute) in stats.iter_mut().enumerate() {
        minute.inject = Some(InjectMinute {
            injects: 0,
            injected_seconds: injected[index],
            possible_seconds: possible[index],
        });
    }
    for start in &inject.starts {
        if let Some(usage) = stats[period::minute_of(*start, minutes)].inject.as_mut() {
            usage.injects += 1;
        }
    }
}

fn idle_by_minute(idle: &[Period], possible: &[Period], minutes: usize) -> Vec<IdleMinute> {
    period::seconds_by_minute(idle, minutes)
        .into_iter()
        .zip(period::seconds_by_minute(possible, minutes))
        .map(|(idle_seconds, possible_seconds)| IdleMinute {
            idle_seconds,
            possible_seconds,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: f64) -> GameLoop {
        GameLoop::from_seconds(seconds)
    }

    fn snapshot(seconds: f64, workers: i32, bank: i32) -> StatsSnapshot {
        StatsSnapshot {
            at: at(seconds),
            player_id: 1,
            minerals: bank,
            vespene: 0,
            minerals_per_minute: 600,
            vespene_per_minute: 0,
            workers_active: workers,
            supply_used: 20,
            supply_cap: 30,
            army_value: 0,
            resources_lost: 0,
            resources_killed: 0,
            army_lost: 0,
            army_killed: 0,
        }
    }

    #[test]
    fn buckets_supply_economy_and_workers_by_minute() {
        let snapshots = [
            snapshot(0.1, 12, 50),
            snapshot(50.0, 16, 100),
            snapshot(70.0, 20, 300),
        ];
        let snapshot_refs: Vec<&StatsSnapshot> = snapshots.iter().collect();
        let blocks = [Period::new(at(55.0), at(65.0))];
        let stats = minute_stats(&MinuteInputs {
            snapshots: &snapshot_refs,
            supply_blocks: &blocks,
            chrono: None,
            probes: None,
            inject: None,
            larvae: None,
            actions: &[],
            game_end: at(90.0),
        });
        assert_eq!(stats.len(), 2);
        assert_eq!((stats[0].supply_blocks, stats[1].supply_blocks), (1, 0));
        assert!(
            (stats[0].supply_blocked_seconds - 5.0).abs() < 0.1,
            "{stats:?}"
        );
        assert!(
            (stats[1].supply_blocked_seconds - 5.0).abs() < 0.1,
            "{stats:?}"
        );
        assert_eq!((stats[0].workers, stats[1].workers), (16, 20));
        assert_eq!((stats[0].snapshots, stats[1].snapshots), (2, 1));
        assert!((stats[0].unspent_total - 150.0).abs() < 0.1);
        assert!(stats[0].chrono.is_none() && stats[0].inject.is_none());
    }

    #[test]
    fn zero_length_game_has_no_minutes() {
        let snapshots = [snapshot(0.0, 12, 50)];
        let snapshot_refs: Vec<&StatsSnapshot> = snapshots.iter().collect();
        let blocks = [Period::new(at(0.0), at(0.0))];
        let stats = minute_stats(&MinuteInputs {
            snapshots: &snapshot_refs,
            supply_blocks: &blocks,
            chrono: None,
            probes: None,
            inject: None,
            larvae: None,
            actions: &[],
            game_end: GameLoop(0),
        });
        assert!(stats.is_empty());
    }

    #[test]
    fn duplicate_end_snapshots_are_not_averaged() {
        let snapshots = [
            snapshot(1.0, 12, 100),
            snapshot(7.0, 20, 300),
            snapshot(7.0, 99, 9999),
        ];
        let snapshot_refs: Vec<&StatsSnapshot> = snapshots.iter().collect();
        let stats = minute_stats(&MinuteInputs {
            snapshots: &snapshot_refs,
            supply_blocks: &[],
            chrono: None,
            probes: None,
            inject: None,
            larvae: None,
            actions: &[],
            game_end: at(8.0),
        });
        assert_eq!(stats[0].snapshots, 2);
        assert!((stats[0].unspent_total - 400.0).abs() < 0.1, "{stats:?}");
    }
}
