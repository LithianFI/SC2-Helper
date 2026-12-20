//! Each of a player's units and structures over its life: when it began being made, the forms it
//! took (morphs, modes, cocoons) and when it left. Supply counts and the game page's game state are
//! built on these, so they agree.
//!
//! Production starts are worked back from when units appeared, as for build steps. Hallucinations
//! are left out. A Drone that became a structure leaves when the structure was placed, though the
//! replay keeps it until the structure finishes.

use crate::build_check::{GATEWAY_UNITS, StartEvidence};
use crate::build_times::build_seconds;
use crate::chrono::work_start;
use sc2_model::{GameLoop, UnitLife, UnitTag};
use std::collections::{BTreeMap, HashMap};

/// Game seconds to train a worker (271 loops, measured; seconds are rounded up to loops). Workers
/// are not in the build times, which only cover build steps.
pub(crate) const WORKER_SECONDS: f64 = 12.09;
pub(crate) const WORKERS: &[&str] = &["Probe", "SCV", "Drone"];

/// Structures a Drone becomes. The replay keeps the Drone until the structure finishes (or dies
/// unfinished), but its supply is freed when the structure is placed.
pub(crate) const DRONE_STRUCTURES: &[&str] = &[
    "Hatchery",
    "Extractor",
    "ExtractorRich",
    "SpawningPool",
    "EvolutionChamber",
    "RoachWarren",
    "BanelingNest",
    "SpineCrawler",
    "SporeCrawler",
    "HydraliskDen",
    "LurkerDenMP",
    "InfestationPit",
    "Spire",
    "NydusNetwork",
    "UltraliskCavern",
];
/// A Drone leaves the replay up to this many loops after its structure finishes.
const DRONE_GONE_SLACK_LOOPS: u32 = 2;
/// Sentries create only hallucinations (and Force Fields), which cost no supply.
const HALLUCINATION_CASTER: &str = "Sentry";

/// One unit or structure over its life.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UnitSpan {
    /// Each form from when it began, in time order: the first is the type it was made as, from
    /// when its production started; later ones are morphs and modes.
    pub forms: Vec<(GameLoop, String)>,
    /// When it became usable; `None` if it never did.
    pub completed_at: Option<GameLoop>,
    /// When it left the game (for a Drone that became a structure: the placement).
    pub ended_at: Option<GameLoop>,
}

/// The spans of `player_id`'s units and structures; `units` are the replay's.
pub(crate) fn unit_spans(
    units: &[UnitLife],
    player_id: u8,
    evidence: &StartEvidence,
) -> Vec<UnitSpan> {
    let units: Vec<&UnitLife> = units
        .iter()
        .filter(|unit| unit.owner == player_id)
        .collect();
    let types: HashMap<UnitTag, &str> = units
        .iter()
        .map(|unit| (unit.tag, unit.unit_type.as_str()))
        .collect();
    let mut placements = structure_placements(&units);
    units
        .iter()
        .filter(|unit| !is_hallucination(unit, &types))
        .map(|unit| unit_span(unit, evidence, &mut placements))
        .collect()
}

fn unit_span(unit: &UnitLife, evidence: &StartEvidence, placements: &mut Placements) -> UnitSpan {
    let mut forms = vec![(production_start(unit, evidence), unit.unit_type.clone())];
    forms.extend(unit.type_changes.iter().cloned());
    let ended_at = unit.died_at.map(|died| {
        let placed = (unit.unit_type == "Drone")
            .then(|| take_placement(placements, died))
            .flatten();
        placed.unwrap_or(died)
    });
    UnitSpan {
        forms,
        completed_at: unit.completed_at,
        ended_at,
    }
}

fn is_hallucination(unit: &UnitLife, types: &HashMap<UnitTag, &str>) -> bool {
    unit.creator
        .and_then(|creator| types.get(&creator))
        .is_some_and(|creator_type| *creator_type == HALLUCINATION_CASTER)
}

/// Placement times of Drone-made structures, keyed by when their Drone left the replay.
type Placements = BTreeMap<GameLoop, Vec<GameLoop>>;

/// When each Drone-made structure was placed, keyed by when its Drone left the replay: when the
/// structure finished, or died unfinished.
fn structure_placements(units: &[&UnitLife]) -> Placements {
    let mut placements = Placements::new();
    for unit in units
        .iter()
        .filter(|unit| DRONE_STRUCTURES.contains(&unit.unit_type.as_str()))
    {
        if is_cancelled(unit) {
            continue;
        }
        if let Some(drone_gone) = unit.completed_at.or(unit.died_at) {
            placements
                .entry(drone_gone)
                .or_default()
                .push(unit.created_at);
        }
    }
    placements
}

/// Cancelled before it finished: the replay reads it as killed by its owner.
pub(crate) fn is_cancelled(unit: &UnitLife) -> bool {
    unit.completed_at.is_none() && unit.died_at.is_some() && unit.killed_by == Some(unit.owner)
}

/// When the structure was placed that a Drone gone at `died` became, if one finished just then.
fn take_placement(placements: &mut Placements, died: GameLoop) -> Option<GameLoop> {
    let earliest = GameLoop(died.0.saturating_sub(DRONE_GONE_SLACK_LOOPS));
    let (_, placed) = placements
        .range_mut(earliest..=died)
        .find(|(_, placed)| !placed.is_empty())?;
    placed.pop()
}

/// When the unit's production started: its creation for warp-ins and units there from the start;
/// for trained units, when they appeared less their training time, through Chrono Boosts. Works
/// as [`crate::step_start`] does, so a step's own unit starts exactly at the step.
fn production_start(unit: &UnitLife, evidence: &StartEvidence) -> GameLoop {
    let is_trained = unit.completed_at == Some(unit.created_at) && unit.created_at > GameLoop(0);
    if !is_trained {
        return unit.created_at;
    }
    let seconds = if WORKERS.contains(&unit.unit_type.as_str()) {
        Some(WORKER_SECONDS)
    } else {
        build_seconds(&unit.unit_type)
    };
    let Some(seconds) = seconds else {
        return unit.created_at;
    };
    let boosts = unit
        .creator
        .and_then(|creator| evidence.boosts.get(&creator))
        .map_or(&[][..], Vec::as_slice);
    let doubled_from = evidence
        .warp_gate_done
        .filter(|_| GATEWAY_UNITS.contains(&unit.unit_type.as_str()));
    work_start(unit.created_at, seconds, boosts, doubled_from)
}
