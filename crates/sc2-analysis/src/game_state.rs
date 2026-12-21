//! What a player had at any moment, for the game page's game state: each unit, structure and
//! upgrade as an entry with when it began, finished and left, so any moment can be read off.
//!
//! Built on [`crate::unit_spans`]. Modes are folded into their unit (a sieged Siege Tank is a
//! Siege Tank). A cocoon or egg is its result in production. Morphs the replay records only at
//! their finish (Orbital Command, Lair) are in production for their build time before it.

use crate::build_check::{StartEvidence, step_start};
use crate::build_times::{STRUCTURE_MORPHS, STRUCTURES, base_name, build_seconds};
use crate::supply_count::costs_supply;
use crate::unit_spans::{UnitSpan, WORKERS, unit_spans};
use sc2_model::{BuildStepKind, GAME_LOOPS_PER_SECOND, GameLoop, PlayerBuild, UnitLife};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateKind {
    Worker,
    Unit,
    Structure,
    Upgrade,
}

/// One thing the player had, or was making, for a stretch of the game.
#[derive(Debug, Clone, PartialEq)]
pub struct StateEntry {
    /// The replay name, modes folded in: `SiegeTank`, `WarpGate`, `Charge`.
    pub name: String,
    pub kind: StateKind,
    /// When it began being made.
    pub started: GameLoop,
    /// When it was finished; `None` if it never was.
    pub finished: Option<GameLoop>,
    /// When it stopped being this (died, morphed into something else); `None` if it lasted.
    pub ended: Option<GameLoop>,
}

/// Cocoons and eggs, and what comes out of them.
const COCOONS: &[(&str, &str)] = &[
    ("BanelingCocoon", "Baneling"),
    ("RavagerCocoon", "Ravager"),
    ("LurkerMPEgg", "LurkerMP"),
    ("BroodLordCocoon", "BroodLord"),
    ("OverlordCocoon", "Overseer"),
    ("TransportOverlordCocoon", "OverlordTransport"),
];
/// Units that cost no supply but are worth showing; others that cost none (Larva, Broodlings,
/// Interceptors, Changelings, MULEs) are spawned or summoned, not made.
const FREE_SHOWN_UNITS: &[&str] = &["Overlord", "Overseer", "OverlordTransport"];
/// Structures beyond the build's: morphs, bare add-ons left by a lift-off, creep.
const OTHER_STRUCTURES: &[&str] = &[
    "WarpGate",
    "Reactor",
    "TechLab",
    "NydusCanal",
    "ExtractorRich",
    "AssimilatorRich",
    "RefineryRich",
    "CreepTumor",
];
/// Modes outside [`base_name`]'s reach.
const STRUCTURE_MODES: &[(&str, &str)] = &[
    ("CreepTumorBurrowed", "CreepTumor"),
    ("CreepTumorQueen", "CreepTumor"),
];

/// Everything `player_id` had or made over the game, units and structures by when they began,
/// then upgrades. `units` are the replay's.
pub fn state_entries(
    units: &[UnitLife],
    build: Option<&PlayerBuild>,
    player_id: u8,
    evidence: &StartEvidence,
) -> Vec<StateEntry> {
    let mut entries: Vec<StateEntry> = unit_spans(units, player_id, evidence)
        .iter()
        .flat_map(span_entries)
        .collect();
    entries.sort_by_key(|entry| entry.started);
    entries.extend(
        build
            .into_iter()
            .flat_map(|build| upgrade_entries(build, evidence)),
    );
    entries
}

/// A span's entries, one per shown form; consecutive forms of the same unit (modes) merge.
fn span_entries(span: &UnitSpan) -> Vec<StateEntry> {
    let mut entries: Vec<StateEntry> = Vec::new();
    for (index, (from, unit_type)) in span.forms.iter().enumerate() {
        let name = shown_name(unit_type);
        if entries.last().is_some_and(|last| last.name == name) {
            continue;
        }
        let is_first = index == 0;
        let (started, finished) = form_times(span, index, *from, unit_type, is_first);
        if let Some(previous) = entries.last_mut() {
            previous.ended = Some(started.max(previous.started));
        }
        entries.push(StateEntry {
            kind: kind_of(&name),
            name,
            started,
            finished,
            ended: None,
        });
    }
    if let Some(last) = entries.last_mut() {
        last.ended = span.ended_at;
    }
    entries.retain(|entry| is_shown(&entry.name));
    entries
}

/// When the form at `index` began being made and was finished.
fn form_times(
    span: &UnitSpan,
    index: usize,
    from: GameLoop,
    unit_type: &str,
    is_first: bool,
) -> (GameLoop, Option<GameLoop>) {
    if is_first {
        return (from, span.completed_at);
    }
    if is_cocoon(unit_type) {
        // Finished when the next form, its result, appears; a cancelled morph never finishes.
        let result = shown_name(unit_type);
        let finished = span
            .forms
            .get(index + 1)
            .filter(|(_, next)| shown_name(next) == result)
            .map(|(at, _)| *at);
        return (from, finished);
    }
    if STRUCTURE_MORPHS.contains(&unit_type) {
        let started = build_seconds(unit_type).map_or(from, |seconds| {
            GameLoop(from.0.saturating_sub(loops(seconds)))
        });
        return (started, Some(from));
    }
    (from, Some(from))
}

fn loops(seconds: f64) -> u32 {
    // Truncation is safe: build times are short and positive.
    (seconds * GAME_LOOPS_PER_SECOND).round() as u32
}

fn is_cocoon(unit_type: &str) -> bool {
    COCOONS.iter().any(|(cocoon, _)| *cocoon == unit_type)
}

/// The name an entry is shown under: a cocoon's result, a mode's unit.
pub(crate) fn shown_name(unit_type: &str) -> String {
    if let Some((_, result)) = COCOONS.iter().find(|(cocoon, _)| *cocoon == unit_type) {
        return (*result).to_owned();
    }
    if let Some((_, base)) = STRUCTURE_MODES.iter().find(|(mode, _)| *mode == unit_type) {
        return (*base).to_owned();
    }
    base_name(unit_type)
}

pub(crate) fn is_shown(name: &str) -> bool {
    is_structure(name) || FREE_SHOWN_UNITS.contains(&name) || costs_supply(name)
}

pub(crate) fn is_structure(name: &str) -> bool {
    STRUCTURES.contains(&name)
        || STRUCTURE_MORPHS.contains(&name)
        || OTHER_STRUCTURES.contains(&name)
}

fn kind_of(name: &str) -> StateKind {
    if WORKERS.contains(&name) {
        StateKind::Worker
    } else if is_structure(name) {
        StateKind::Structure
    } else {
        StateKind::Unit
    }
}

/// Research and upgrades, from when they started to when they finished.
fn upgrade_entries<'a>(
    build: &'a PlayerBuild,
    evidence: &'a StartEvidence,
) -> impl Iterator<Item = StateEntry> + 'a {
    build
        .steps
        .iter()
        .filter(|step| step.kind == BuildStepKind::Researched)
        .map(|step| StateEntry {
            name: step.name.clone(),
            kind: StateKind::Upgrade,
            started: GameLoop(loops(step_start(step, evidence).seconds)),
            finished: Some(step.at),
            ended: None,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_model::{BuildStep, MapPoint, UnitTag};

    fn at(seconds: f64) -> GameLoop {
        GameLoop::from_seconds(seconds)
    }

    fn unit(tag: u32, unit_type: &str, created: f64, completed: Option<f64>) -> UnitLife {
        UnitLife {
            tag: UnitTag(tag),
            owner: 1,
            unit_type: unit_type.into(),
            position: MapPoint::default(),
            created_at: at(created),
            completed_at: completed.map(at),
            died_at: None,
            killed_by: None,
            killer: None,
            creator: None,
            type_changes: vec![],
        }
    }

    fn morphs(unit: UnitLife, changes: &[(f64, &str)]) -> UnitLife {
        UnitLife {
            type_changes: changes
                .iter()
                .map(|&(seconds, unit_type)| (at(seconds), unit_type.to_owned()))
                .collect(),
            ..unit
        }
    }

    /// Name, kind, and started, finished and ended in whole seconds.
    type Row = (String, StateKind, u32, Option<u32>, Option<u32>);

    fn entries(units: &[UnitLife]) -> Vec<Row> {
        let seconds = |at: GameLoop| at.as_seconds().round() as u32;
        state_entries(units, None, 1, &StartEvidence::default())
            .into_iter()
            .map(|entry| {
                (
                    entry.name,
                    entry.kind,
                    seconds(entry.started),
                    entry.finished.map(seconds),
                    entry.ended.map(seconds),
                )
            })
            .collect()
    }

    fn entry(
        name: &str,
        kind: StateKind,
        started: u32,
        finished: Option<u32>,
        ended: Option<u32>,
    ) -> Row {
        (name.to_owned(), kind, started, finished, ended)
    }

    #[test]
    fn modes_fold_into_the_unit_and_structures_run_from_placement() {
        let tank = morphs(
            unit(1, "SiegeTank", 300.0, Some(300.0)),
            &[(320.0, "SiegeTankSieged"), (340.0, "SiegeTank")],
        );
        let depot = morphs(
            unit(2, "SupplyDepot", 20.0, Some(41.0)),
            &[(50.0, "SupplyDepotLowered")],
        );
        assert_eq!(
            entries(&[depot, tank]),
            vec![
                entry("SupplyDepot", StateKind::Structure, 20, Some(41), None),
                // Trained: production worked back from its 32 s build time.
                entry("SiegeTank", StateKind::Unit, 268, Some(300), None),
            ],
        );
    }

    #[test]
    fn cocoons_are_their_result_in_production() {
        let roach = morphs(
            unit(1, "Roach", 200.0, Some(200.0)),
            &[(250.0, "RavagerCocoon"), (262.0, "Ravager")],
        );
        let cancelled = morphs(
            unit(2, "Zergling", 200.0, Some(200.0)),
            &[(250.0, "BanelingCocoon"), (255.0, "Zergling")],
        );
        assert_eq!(
            entries(&[roach, cancelled]),
            vec![
                entry("Roach", StateKind::Unit, 181, Some(200), Some(250)),
                entry("Zergling", StateKind::Unit, 183, Some(200), Some(250)),
                entry("Ravager", StateKind::Unit, 250, Some(262), None),
                // Cancelled: never finished, back to a Zergling.
                entry("Baneling", StateKind::Unit, 250, None, Some(255)),
                entry("Zergling", StateKind::Unit, 255, Some(255), None),
            ],
        );
    }

    #[test]
    fn morphs_recorded_at_their_finish_take_their_build_time() {
        let command_center = morphs(
            unit(1, "CommandCenter", 0.0, Some(0.0)),
            &[(125.0, "OrbitalCommand"), (400.0, "OrbitalCommandFlying")],
        );
        assert_eq!(
            entries(&[command_center]),
            vec![
                entry("CommandCenter", StateKind::Structure, 0, Some(0), Some(100)),
                entry("OrbitalCommand", StateKind::Structure, 100, Some(125), None),
            ],
        );
    }

    #[test]
    fn spawned_units_are_left_out_and_upgrades_run_from_start_to_finish() {
        let units = [
            unit(1, "Larva", 0.0, Some(0.0)),
            unit(2, "MULE", 90.0, Some(90.0)),
            unit(3, "Probe", 0.0, Some(0.0)),
        ];
        let build = PlayerBuild {
            player_id: 1,
            steps: vec![BuildStep {
                at: at(240.0),
                kind: BuildStepKind::Researched,
                name: "WarpGateResearch".into(),
                producer: None,
            }],
            workers_built: 0,
        };
        let shown: Vec<(String, StateKind, Option<u32>)> =
            state_entries(&units, Some(&build), 1, &StartEvidence::default())
                .into_iter()
                .map(|entry| {
                    let finished = entry.finished.map(|at| at.as_seconds().round() as u32);
                    (entry.name, entry.kind, finished)
                })
                .collect();
        assert_eq!(
            shown,
            vec![
                ("Probe".to_owned(), StateKind::Worker, Some(0)),
                ("WarpGateResearch".to_owned(), StateKind::Upgrade, Some(240)),
            ],
        );
    }
}
