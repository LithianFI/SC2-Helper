//! Probe production gaps: time each finished Nexus spent not training a Probe while the
//! player was still below their worker target.
//!
//! Only births are recorded, so each Probe's training is reconstructed backwards from its
//! birth, running faster while its Nexus was under Chrono Boost.

use crate::chrono::boosted_windows;
use crate::period::{Period, intersect, merge, subtract, total_seconds};
use sc2_model::{Command, GameLoop, StatsSnapshot, UnitLife, UnitTag};
use std::collections::HashMap;

const PROBE: &str = "Probe";
const PROBE_TRAIN_SECONDS: f64 = 12.0;
const CHRONO_SPEED_MULTIPLIER: f64 = 1.5;
/// Gaps shorter than this come from rounding in the reconstruction, not from the player.
const MIN_IDLE_SECONDS: f64 = 0.5;

#[derive(Debug, Clone, PartialEq)]
pub struct ProbeProduction {
    pub idle: Vec<Period>,
    pub idle_seconds: f64,
    /// Total finished-Nexus time while below the worker target, summed over Nexuses.
    pub nexus_seconds: f64,
}

pub struct ProbeInputs<'a> {
    pub nexuses: &'a [&'a UnitLife],
    pub units: &'a [UnitLife],
    pub chrono_casts: &'a [&'a Command],
    pub snapshots: &'a [&'a StatsSnapshot],
    pub worker_target: i32,
    pub game_end: GameLoop,
}

pub fn probe_production(inputs: &ProbeInputs<'_>) -> ProbeProduction {
    let below_target = below_worker_target(inputs.snapshots, inputs.worker_target, inputs.game_end);
    let boosted = boosted_windows(inputs.chrono_casts);
    let births = probe_births_by_nexus(inputs.units);

    let mut idle = Vec::new();
    let mut nexus_seconds = 0.0;
    for nexus in inputs.nexuses {
        let Some(completed_at) = nexus.completed_at else {
            continue;
        };
        let alive = [Period::new(
            completed_at,
            nexus.died_at.unwrap_or(inputs.game_end),
        )];
        let counted = intersect(&alive, &below_target);
        nexus_seconds += total_seconds(&counted);

        let chrono = merge(boosted.get(&nexus.tag).cloned().unwrap_or_default());
        let training = merge(
            births
                .get(&nexus.tag)
                .map(|born| {
                    born.iter()
                        .map(|&at| training_period(at, &chrono))
                        .collect()
                })
                .unwrap_or_default(),
        );
        idle.extend(
            subtract(&counted, &training)
                .into_iter()
                .filter(|gap| gap.seconds() >= MIN_IDLE_SECONDS),
        );
    }
    idle.sort_by_key(|period| period.start);
    ProbeProduction {
        idle_seconds: total_seconds(&idle),
        idle,
        nexus_seconds,
    }
}

fn probe_births_by_nexus(units: &[UnitLife]) -> HashMap<UnitTag, Vec<GameLoop>> {
    let mut births: HashMap<UnitTag, Vec<GameLoop>> = HashMap::new();
    for unit in units.iter().filter(|unit| unit.unit_type == PROBE) {
        if let Some(creator) = unit.creator {
            births.entry(creator).or_default().push(unit.created_at);
        }
    }
    births
}

/// Periods (merged) where the player's worker count was below `target`, judged per snapshot.
fn below_worker_target(
    snapshots: &[&StatsSnapshot],
    target: i32,
    game_end: GameLoop,
) -> Vec<Period> {
    let mut periods = Vec::new();
    for (index, snapshot) in snapshots.iter().enumerate() {
        if snapshot.workers_active >= target {
            continue;
        }
        let until = snapshots.get(index + 1).map_or(game_end, |next| next.at);
        periods.push(Period::new(snapshot.at, until));
    }
    // The first snapshot is at loop 1; production starts at loop 0.
    if let Some(first) = periods
        .first_mut()
        .filter(|first| first.start == GameLoop(1))
    {
        first.start = GameLoop(0);
    }
    merge(periods)
}

/// When a Probe born at `born` started training, given its Nexus's (merged) Chrono windows.
fn training_period(born: GameLoop, chrono: &[Period]) -> Period {
    let mut remaining = f64::from(GameLoop::from_seconds(PROBE_TRAIN_SECONDS).0);
    let mut cursor = f64::from(born.0);
    for window in chrono.iter().rev() {
        if f64::from(window.start.0) >= cursor {
            continue;
        }
        let window_end = f64::from(window.end.0).min(cursor);
        let normal = cursor - window_end;
        if normal >= remaining {
            return period_back_from(born, cursor - remaining);
        }
        remaining -= normal;
        cursor = window_end;

        let boosted_work = (cursor - f64::from(window.start.0)) * CHRONO_SPEED_MULTIPLIER;
        if boosted_work >= remaining {
            return period_back_from(born, cursor - remaining / CHRONO_SPEED_MULTIPLIER);
        }
        remaining -= boosted_work;
        cursor = f64::from(window.start.0);
    }
    period_back_from(born, cursor - remaining)
}

fn period_back_from(born: GameLoop, start: f64) -> Period {
    Period::new(GameLoop(start.max(0.0).round() as u32), born)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRAIN: u32 = 269; // 12 s rounded up to whole loops

    fn unit(tag: u32, unit_type: &str, created: u32, creator: Option<u32>) -> UnitLife {
        UnitLife {
            tag: UnitTag(tag),
            owner: 1,
            unit_type: unit_type.into(),
            position: Default::default(),
            created_at: GameLoop(created),
            completed_at: Some(GameLoop(created)),
            died_at: None,
            killed_by: None,
            creator: creator.map(UnitTag),
            type_changes: vec![],
        }
    }

    fn snapshot(at: u32, workers: i32) -> StatsSnapshot {
        StatsSnapshot {
            at: GameLoop(at),
            player_id: 1,
            minerals: 0,
            vespene: 0,
            minerals_per_minute: 0,
            vespene_per_minute: 0,
            workers_active: workers,
            supply_used: 0,
            supply_cap: 0,
            army_value: 0,
            resources_lost: 0,
            resources_killed: 0,
        }
    }

    fn run(
        units: &[UnitLife],
        casts: &[&Command],
        snapshots: &[StatsSnapshot],
        end: u32,
    ) -> ProbeProduction {
        let nexuses: Vec<&UnitLife> = units.iter().filter(|u| u.unit_type == "Nexus").collect();
        let snapshot_refs: Vec<&StatsSnapshot> = snapshots.iter().collect();
        probe_production(&ProbeInputs {
            nexuses: &nexuses,
            units,
            chrono_casts: casts,
            snapshots: &snapshot_refs,
            worker_target: 70,
            game_end: GameLoop(end),
        })
    }

    #[test]
    fn constant_production_has_no_gaps() {
        let mut units = vec![unit(1, "Nexus", 0, None)];
        units.extend((1..=4).map(|i| unit(10 + i, PROBE, i * TRAIN, Some(1))));
        let result = run(&units, &[], &[snapshot(1, 12)], 4 * TRAIN);
        assert!(result.idle.is_empty(), "{:?}", result.idle);
    }

    #[test]
    fn finds_the_gap_between_probes() {
        let units = vec![
            unit(1, "Nexus", 0, None),
            unit(11, PROBE, TRAIN, Some(1)),
            unit(12, PROBE, TRAIN + 224 + TRAIN, Some(1)), // 10 s pause
        ];
        let result = run(&units, &[], &[snapshot(1, 12)], 2 * TRAIN + 224);
        assert_eq!(
            result.idle,
            vec![Period::new(GameLoop(TRAIN), GameLoop(TRAIN + 224))]
        );
    }

    #[test]
    fn chrono_shortens_training() {
        // Fully boosted: 269 loops of work in ~179 loops.
        let chrono = [Period::new(GameLoop(0), GameLoop(1000))];
        let period = training_period(GameLoop(500), &chrono);
        assert_eq!(period.start, GameLoop(321));
    }

    #[test]
    fn stops_counting_at_worker_target() {
        let units = vec![unit(1, "Nexus", 0, None)];
        let snapshots = [snapshot(1, 60), snapshot(1000, 70)];
        let result = run(&units, &[], &snapshots, 2000);
        assert_eq!(result.idle, vec![Period::new(GameLoop(0), GameLoop(1000))]);
    }
}
