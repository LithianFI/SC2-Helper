//! What else was going on when a game turned: each side's macro around the turn, and for a
//! fight, the armies that met. Production idle is per race: town halls not training workers
//! (Protoss, Terran), Hatcheries sitting on three or more larvae (Zerg).

use crate::fights::Fight;
use crate::period::Period;
use crate::timings::combat_upgrade_level;
use crate::{AnalysisSettings, analyse_player};
use sc2_model::{BuildStepKind, GameLoop, Race, Replay, StatsSnapshot};
use std::collections::BTreeMap;

const TOWN_HALLS: &[&str] = &["Nexus", "CommandCenter", "Hatchery"];
/// At this supply a bank is normal: there is nothing left to spend it on.
const MAXED_SUPPLY: i32 = 190;
const WEAPONS: &str = "Weapons";
const ARMOR: &str = "Armors";

#[derive(Debug, Clone, PartialEq)]
pub struct MacroContext {
    pub own: MacroSide,
    pub enemy: MacroSide,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MacroSide {
    /// Within the turn's window.
    pub supply_blocked_seconds: f64,
    /// Within the window, as a share (0–1) of the time town halls could produce: Nexus or
    /// Command Center time not training workers (below the worker target), Zerg Hatchery time
    /// at three or more larvae. A share, as town hall seconds summed over three Nexuses read as
    /// more idle time than the window had. `None` when no town hall could produce.
    pub production_idle_share: Option<f64>,
    /// Within the window, as a share (0–1) of the time army production could work while the
    /// player could spend (Gateways, Warp Gates, Robos, Stargates; Barracks, Factories,
    /// Starports, a Reactor counting twice): time it didn't. Explains a bank: idle production
    /// to use, or busy production too small for the income. `None` for Zerg (larvae model
    /// it) and when nothing could produce.
    pub army_production_idle_share: Option<f64>,
    /// At the turn.
    pub workers: i32,
    /// Finished town halls standing at the turn.
    pub bases: u32,
    /// When it was decided.
    pub is_maxed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FightContext {
    pub own: ArmySide,
    pub enemy: ArmySide,
    /// What killed most of the own side's losses, as the replay names it.
    pub own_top_killer: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArmySide {
    /// Supply in army (all supply but workers) as the fight started.
    pub army_supply: i32,
    /// Highest finished combat upgrade levels of any kind (ground, air, …) by the fight.
    pub weapons: u8,
    pub armor: u8,
}

pub(crate) fn macro_context(
    replay: &Replay,
    players: (u8, u8),
    window: Period,
    at: GameLoop,
    decided_at: GameLoop,
) -> MacroContext {
    let side = |player_id| macro_side(replay, player_id, window, at, decided_at);
    MacroContext {
        own: side(players.0),
        enemy: side(players.1),
    }
}

pub(crate) fn macro_side(
    replay: &Replay,
    player_id: u8,
    window: Period,
    at: GameLoop,
    decided_at: GameLoop,
) -> MacroSide {
    let analysis = analyse_player(replay, player_id, &AnalysisSettings::default());
    let race = replay
        .players
        .iter()
        .find(|player| player.player_id == player_id)
        .map(|player| player.race);
    // (idle, could produce) per town hall.
    let production = analysis.as_ref().and_then(|analysis| match race {
        Some(Race::Protoss | Race::Terran) => analysis
            .worker_production
            .as_ref()
            .map(|production| (&production.idle, &production.counted)),
        Some(Race::Zerg) => analysis
            .larvae
            .as_ref()
            .map(|larvae| (&larvae.idle, &larvae.possible)),
        _ => None,
    });
    let snapshot = |time| snapshot_at(&replay.stats, player_id, time);
    MacroSide {
        supply_blocked_seconds: analysis.as_ref().map_or(0.0, |analysis| {
            seconds_within(&analysis.supply_blocks, window)
        }),
        production_idle_share: production
            .and_then(|(idle, possible)| share(idle, possible, window)),
        army_production_idle_share: analysis
            .as_ref()
            .and_then(|analysis| analysis.production.as_ref())
            .and_then(|production| share(&production.idle, &production.possible, window)),
        workers: snapshot(at).map_or(0, |snapshot| snapshot.workers_active),
        bases: bases_at(replay, player_id, at),
        is_maxed: snapshot(decided_at).is_some_and(|snapshot| snapshot.supply_used >= MAXED_SUPPLY),
    }
}

pub(crate) fn fight_context(replay: &Replay, fight: &Fight, players: (u8, u8)) -> FightContext {
    let side = |player_id| army_side(replay, player_id, fight.start);
    FightContext {
        own: side(players.0),
        enemy: side(players.1),
        own_top_killer: top_killer(fight, players.0),
    }
}

fn army_side(replay: &Replay, player_id: u8, at: GameLoop) -> ArmySide {
    let army_supply = snapshot_at(&replay.stats, player_id, at)
        .map_or(0, |snapshot| snapshot.supply_used - snapshot.workers_active);
    let mut levels = (0, 0);
    let finished = replay
        .build_of(player_id)
        .into_iter()
        .flat_map(|build| &build.steps)
        .filter(|step| step.kind == BuildStepKind::Researched && step.at <= at);
    for step in finished {
        let Some(level) = combat_upgrade_level(&step.name) else {
            continue;
        };
        if step.name.contains(WEAPONS) {
            levels.0 = levels.0.max(level);
        } else if step.name.contains(ARMOR) {
            levels.1 = levels.1.max(level);
        }
    }
    ArmySide {
        army_supply,
        weapons: levels.0,
        armor: levels.1,
    }
}

fn top_killer(fight: &Fight, player_id: u8) -> Option<String> {
    let mut by_killer: BTreeMap<&str, u32> = BTreeMap::new();
    for side in fight
        .sides
        .iter()
        .filter(|side| side.player_id == player_id)
    {
        for loss in &side.losses_to {
            if let Some(killer) = &loss.killer {
                *by_killer.entry(killer).or_default() += loss.count;
            }
        }
    }
    by_killer
        .into_iter()
        .max_by_key(|&(_, count)| count)
        .map(|(killer, _)| killer.to_owned())
}

/// The player's latest snapshot at or before `at`.
fn snapshot_at(stats: &[StatsSnapshot], player_id: u8, at: GameLoop) -> Option<&StatsSnapshot> {
    stats
        .iter()
        .filter(|snapshot| snapshot.player_id == player_id && snapshot.at <= at)
        .max_by_key(|snapshot| snapshot.at)
}

fn bases_at(replay: &Replay, player_id: u8, at: GameLoop) -> u32 {
    replay
        .units
        .iter()
        .filter(|unit| unit.owner == player_id && TOWN_HALLS.contains(&unit.unit_type.as_str()))
        .filter(|unit| unit.completed_at.is_some_and(|done| done <= at))
        .filter(|unit| unit.died_at.is_none_or(|died| died > at))
        .count() as u32
}

/// `idle` time as a share of `possible` time inside `window`; `None` when nothing was possible.
fn share(idle: &[Period], possible: &[Period], window: Period) -> Option<f64> {
    let possible = seconds_within(possible, window);
    (possible > 0.0).then(|| seconds_within(idle, window) / possible)
}

/// Time of `periods` inside `window`; overlapping periods (one per town hall) each count.
fn seconds_within(periods: &[Period], window: Period) -> f64 {
    periods
        .iter()
        .map(|period| {
            let start = period.start.max(window.start);
            let end = period.end.min(window.end);
            if end > start {
                Period::new(start, end).seconds()
            } else {
                0.0
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fights::{FightSide, LossesTo};
    use sc2_model::{BuildStep, MapPoint, PlayerBuild, UnitLife, UnitTag};

    fn at(seconds: f64) -> GameLoop {
        GameLoop::from_seconds(seconds)
    }

    #[test]
    fn only_the_part_inside_the_window_counts() {
        let periods = [
            Period::new(at(10.0), at(30.0)),
            // A second town hall idle at the same time counts again.
            Period::new(at(20.0), at(40.0)),
            Period::new(at(100.0), at(110.0)),
        ];
        let seconds = seconds_within(&periods, Period::new(at(25.0), at(60.0)));
        assert!((seconds - 20.0).abs() < 0.1, "{seconds}");
    }

    fn town_hall(tag: u32, unit_type: &str, completed: f64, died: Option<f64>) -> UnitLife {
        UnitLife {
            tag: UnitTag(tag),
            owner: 1,
            unit_type: unit_type.into(),
            position: MapPoint { x: 0, y: 0 },
            created_at: GameLoop(0),
            completed_at: Some(at(completed)),
            died_at: died.map(at),
            killed_by: None,
            killer: None,
            creator: None,
            // An Orbital Command is still the Command Center it started as.
            type_changes: vec![(at(completed + 30.0), "OrbitalCommand".into())],
        }
    }

    fn replay(units: Vec<UnitLife>, builds: Vec<PlayerBuild>) -> Replay {
        Replay {
            map: "Test".into(),
            ended_at_unix: 0,
            game_build: 0,
            duration: at(900.0),
            players: vec![],
            builds,
            stats: vec![],
            units,
            commands: vec![],
            actions: vec![],
            map_record: Default::default(),
        }
    }

    #[test]
    fn bases_are_finished_town_halls_still_standing() {
        let units = vec![
            town_hall(1, "CommandCenter", 0.0, None),
            town_hall(2, "CommandCenter", 200.0, None),
            town_hall(3, "CommandCenter", 100.0, Some(250.0)),
            town_hall(4, "CommandCenter", 400.0, None),
        ];
        assert_eq!(bases_at(&replay(units, vec![]), 1, at(300.0)), 2);
    }

    #[test]
    fn upgrades_count_once_finished_by_the_fight() {
        let step = |seconds, name: &str| BuildStep {
            at: at(seconds),
            kind: BuildStepKind::Researched,
            name: name.into(),
            producer: None,
        };
        let build = PlayerBuild {
            player_id: 1,
            steps: vec![
                step(300.0, "ZergMissileWeaponsLevel1"),
                step(350.0, "ZergGroundArmorsLevel1"),
                step(500.0, "ZergMissileWeaponsLevel2"),
                step(310.0, "GlialReconstitution"),
            ],
            workers_built: 0,
        };
        let side = army_side(&replay(vec![], vec![build]), 1, at(400.0));
        assert_eq!((side.weapons, side.armor), (1, 1));
    }

    #[test]
    fn the_top_killer_is_what_killed_most_of_the_side() {
        let loss = |unit: &str, killer: Option<&str>, count| LossesTo {
            unit: unit.into(),
            killer: killer.map(str::to_owned),
            count,
        };
        let fight = Fight {
            start: at(400.0),
            end: at(420.0),
            sides: vec![FightSide {
                player_id: 1,
                army_before: 0,
                army_after: 0,
                army_lost: 0,
                units_lost: vec![],
                workers_lost: 0,
                structures_lost: 0,
                losses_to: vec![
                    loss("Zealot", Some("LurkerMP"), 4),
                    loss("Stalker", Some("Hydralisk"), 3),
                    loss("Stalker", Some("LurkerMP"), 2),
                    loss("Adept", None, 9),
                ],
            }],
        };
        assert_eq!(top_killer(&fight, 1).as_deref(), Some("LurkerMP"));
    }
}
