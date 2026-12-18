//! Worker production gaps: time each finished town hall (Nexus, Command Center) spent not
//! training a worker while the player was still below their worker target.
//!
//! Only births are recorded, so each worker's training is reconstructed backwards from its
//! birth, running faster while its Nexus was under Chrono Boost. A Command Center can't train
//! while it morphs into an Orbital Command or Planetary Fortress, or while it flies: that time
//! isn't counted at all. The replay records a morph only when it finishes, so its start is
//! worked back from the morph's duration. Zerg has no town hall production; larvae model it.

use crate::chrono::{boosted_windows, work_start};
use crate::period::{Period, intersect, merge, subtract};
use crate::supply::while_snapshot;
use sc2_model::{Command, GameLoop, StatsSnapshot, UnitLife, UnitTag};
use std::collections::HashMap;

/// Probes and SCVs alike.
const WORKER_TRAIN_SECONDS: f64 = 12.0;
/// Gaps shorter than this come from rounding in the reconstruction, not from the player.
const MIN_IDLE_SECONDS: f64 = 0.5;
/// Town hall morphs by the type they finish as, with how long they take (game seconds).
const MORPHS: &[(&str, f64)] = &[("OrbitalCommand", 25.0), ("PlanetaryFortress", 36.0)];
/// A lifted-off building's type ends with this ("OrbitalCommandFlying").
const FLYING_SUFFIX: &str = "Flying";

#[derive(Debug, Clone, PartialEq)]
pub struct WorkerProduction {
    pub idle: Vec<Period>,
    /// Per town hall (so they may overlap each other): time it could train while below the
    /// worker target.
    pub counted: Vec<Period>,
}

pub struct WorkerInputs<'a> {
    /// The player's Nexuses or Command Centers (Orbitals and Planetaries are morphed ones).
    pub town_halls: &'a [&'a UnitLife],
    /// "Probe" or "SCV".
    pub worker: &'a str,
    pub units: &'a [UnitLife],
    /// Protoss Chrono Boosts; empty for Terran.
    pub chrono_casts: &'a [&'a Command],
    pub snapshots: &'a [&'a StatsSnapshot],
    pub worker_target: i32,
    pub game_end: GameLoop,
}

pub fn worker_production(inputs: &WorkerInputs<'_>) -> WorkerProduction {
    let below_target = below_worker_target(inputs.snapshots, inputs.worker_target, inputs.game_end);
    let boosted = boosted_windows(inputs.chrono_casts);
    let births = births_by_town_hall(inputs.units, inputs.worker);

    let mut idle = Vec::new();
    let mut all_counted = Vec::new();
    for town_hall in inputs.town_halls {
        let available = available(town_hall, inputs.game_end);
        let counted = intersect(&available, &below_target);

        let chrono = merge(boosted.get(&town_hall.tag).cloned().unwrap_or_default());
        let training = merge(
            births
                .get(&town_hall.tag)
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
        all_counted.extend(counted);
    }
    idle.sort_by_key(|period| period.start);
    WorkerProduction {
        idle,
        counted: all_counted,
    }
}

/// When the town hall could train: finished and standing, not morphing, not flying.
pub(crate) fn available(town_hall: &UnitLife, game_end: GameLoop) -> Vec<Period> {
    let Some(completed_at) = town_hall.completed_at else {
        return Vec::new();
    };
    let alive = [Period::new(
        completed_at,
        town_hall.died_at.unwrap_or(game_end),
    )];
    let mut busy = Vec::new();
    let mut lifted_at: Option<GameLoop> = None;
    for (at, unit_type) in &town_hall.type_changes {
        if let Some((_, seconds)) = MORPHS.iter().find(|(name, _)| name == unit_type) {
            let start = GameLoop(at.0.saturating_sub(GameLoop::from_seconds(*seconds).0));
            busy.push(Period::new(start.max(completed_at), *at));
        }
        match (unit_type.ends_with(FLYING_SUFFIX), lifted_at) {
            (true, None) => lifted_at = Some(*at),
            (false, Some(lifted)) => {
                busy.push(Period::new(lifted, *at));
                lifted_at = None;
            }
            _ => {}
        }
    }
    if let Some(lifted) = lifted_at {
        busy.push(Period::new(lifted, town_hall.died_at.unwrap_or(game_end)));
    }
    subtract(&alive, &merge(busy))
}

fn births_by_town_hall(units: &[UnitLife], worker: &str) -> HashMap<UnitTag, Vec<GameLoop>> {
    let mut births: HashMap<UnitTag, Vec<GameLoop>> = HashMap::new();
    for unit in units.iter().filter(|unit| unit.unit_type == worker) {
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
    while_snapshot(snapshots, game_end, |snapshot| {
        snapshot.workers_active < target
    })
}

/// When a worker born at `born` was training, given its town hall's (merged) Chrono windows.
fn training_period(born: GameLoop, chrono: &[Period]) -> Period {
    Period::new(work_start(born, WORKER_TRAIN_SECONDS, chrono, None), born)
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
            killer: None,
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
            army_lost: 0,
            army_killed: 0,
        }
    }

    const PROBE: &str = "Probe";

    fn run(
        units: &[UnitLife],
        casts: &[&Command],
        snapshots: &[StatsSnapshot],
        end: u32,
    ) -> WorkerProduction {
        run_for(units, "Nexus", PROBE, casts, snapshots, end)
    }

    fn run_for(
        units: &[UnitLife],
        town_hall: &str,
        worker: &str,
        casts: &[&Command],
        snapshots: &[StatsSnapshot],
        end: u32,
    ) -> WorkerProduction {
        let town_halls: Vec<&UnitLife> =
            units.iter().filter(|u| u.unit_type == town_hall).collect();
        let snapshot_refs: Vec<&StatsSnapshot> = snapshots.iter().collect();
        worker_production(&WorkerInputs {
            town_halls: &town_halls,
            worker,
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

    fn seconds(value: f64) -> u32 {
        GameLoop::from_seconds(value).0
    }

    #[test]
    fn a_command_center_morphing_or_flying_is_not_idle() {
        let mut command_center = unit(1, "CommandCenter", 0, None);
        command_center.type_changes = vec![
            // Orbital finished at 100 s: morphing from 75 s.
            (GameLoop(seconds(100.0)), "OrbitalCommand".into()),
            (GameLoop(seconds(200.0)), "OrbitalCommandFlying".into()),
            (GameLoop(seconds(230.0)), "OrbitalCommand".into()),
        ];
        let units = vec![
            command_center,
            // Trains until the morph starts, and right after it.
            unit(11, "SCV", seconds(75.0), Some(1)),
            unit(12, "SCV", seconds(112.0), Some(1)),
        ];
        let result = run_for(
            &units,
            "CommandCenter",
            "SCV",
            &[],
            &[snapshot(1, 12)],
            seconds(260.0),
        );
        let idle: Vec<(u32, u32)> = result
            .idle
            .iter()
            .map(|gap| {
                (
                    gap.start.as_seconds().round() as u32,
                    gap.end.as_seconds().round() as u32,
                )
            })
            .collect();
        // Before the first SCV started, then 112–200 s (before lifting) and 230–260 s.
        assert_eq!(idle, vec![(0, 63), (112, 200), (230, 260)]);
    }

    #[test]
    fn a_planetary_fortress_morph_takes_longer() {
        let mut command_center = unit(1, "CommandCenter", 0, None);
        command_center.type_changes = vec![(GameLoop(seconds(136.0)), "PlanetaryFortress".into())];
        let available = available(&command_center, GameLoop(seconds(200.0)));
        let spans: Vec<(u32, u32)> = available
            .iter()
            .map(|span| {
                (
                    span.start.as_seconds().round() as u32,
                    span.end.as_seconds().round() as u32,
                )
            })
            .collect();
        assert_eq!(spans, vec![(0, 100), (136, 200)]);
    }

    #[test]
    fn still_flying_at_the_end_is_never_available_again() {
        let mut command_center = unit(1, "CommandCenter", 0, None);
        command_center.type_changes = vec![(GameLoop(seconds(50.0)), "CommandCenterFlying".into())];
        let available = available(&command_center, GameLoop(seconds(200.0)));
        assert_eq!(
            available,
            vec![Period::new(GameLoop(0), GameLoop(seconds(50.0)))]
        );
    }
}
