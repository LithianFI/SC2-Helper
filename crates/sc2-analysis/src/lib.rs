//! Coaching metrics derived from a parsed [`Replay`], for one player at a time.

mod abilities;
mod build_check;
mod build_diff;
mod build_draft;
mod build_times;
mod chrono;
mod fights;
mod game_state;
mod inject;
mod larvae;
mod minimap;
mod minutes;
mod opening_timings;
mod openings;
mod period;
mod production;
mod review;
mod supply;
mod supply_count;
mod timings;
mod turn_context;
mod unit_spans;
pub mod win_model;
mod worker_production;
mod workers;

pub use build_check::{
    PlannedStep, ResearchCommand, StartEvidence, StartedItem, StepCheck, StepStart, check_build,
    is_structure, known_name, known_names, started_items, step_start,
};
pub use build_diff::{
    BuildDiff, BuildSide, BuildSplit, DiffRow, FellBehind, ItemKind, PaceContext, PaceSide, Side,
    build_diff, pace_context,
};
pub use build_draft::{DraftItem, DraftStep, chrono_text, draft_build, readable_name};
pub use chrono::{ChronoCast, ChronoMinute, ChronoUsage};
pub use fights::{Fight, FightSide, LossesTo, UnitsLost, fights};
pub use game_state::{StateEntry, StateKind, state_entries};
pub use inject::InjectUsage;
pub use larvae::LarvaUsage;
pub use minimap::{MapMarks, ResourceMark, StructureMark, UnitTrack, map_marks};
pub use minutes::{IdleMinute, InjectMinute, MinuteStats};
pub use opening_timings::{
    MIN_GAMES, OPENING_BUILD_SECONDS, StepSpread, StepTiming, most_typical, opening_items,
    opening_timings,
};
pub use openings::{OpeningTag, opening_tags};
pub use period::Period;
pub use production::ProductionUsage;
pub use review::{TurnCause, TurningPoint, turning_point};
pub use supply::cap_steps;
pub use supply_count::{SupplyCount, supply_count};
pub use timings::KeyTimings;
pub use turn_context::{ArmySide, FightContext, MacroContext, MacroSide};
pub use worker_production::WorkerProduction;
pub use workers::{CHECKPOINT_MINUTES, Checkpoint};

use sc2_model::{Command, GameLoop, Race, Replay, StatsSnapshot, UnitLife, UnitTag};
use std::collections::{HashMap, HashSet};

/// Bump whenever a metric's calculation changes, so stored games get re-analysed.
pub const ANALYSIS_VERSION: u32 = 16;

#[derive(Debug, Clone, PartialEq)]
pub struct AnalysisSettings {
    /// Worker count at which the player is expected to stop making workers; production
    /// gaps after reaching it are not counted.
    pub worker_target: i32,
}

/// Typical Protoss saturation on three to four bases.
const DEFAULT_WORKER_TARGET: i32 = 70;

impl Default for AnalysisSettings {
    fn default() -> Self {
        Self {
            worker_target: DEFAULT_WORKER_TARGET,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayerAnalysis {
    pub player_id: u8,
    pub supply_blocks: Vec<Period>,
    /// Workers and income at fixed game times.
    pub checkpoints: Vec<Checkpoint>,
    pub timings: KeyTimings,
    /// Protoss only; also `None` when the game build's ability ids are unknown.
    pub chrono: Option<ChronoUsage>,
    /// Town halls not training workers: Protoss and Terran.
    pub worker_production: Option<WorkerProduction>,
    /// Army production buildings idle while the player could spend: Protoss and Terran.
    pub production: Option<ProductionUsage>,
    /// Zerg only.
    pub inject: Option<InjectUsage>,
    /// Zerg only.
    pub larvae: Option<LarvaUsage>,
    /// How the player opened, earliest first.
    pub opening: Vec<OpeningTag>,
    /// Items started in the first [`OPENING_BUILD_SECONDS`], workers left out, by start time.
    pub opening_build: Vec<StartedItem>,
    /// The time-based figures above by game minute, for time ranges.
    pub minutes: Vec<MinuteStats>,
}

/// Returns `None` if `player_id` is not a player in the replay.
pub fn analyse_player(
    replay: &Replay,
    player_id: u8,
    settings: &AnalysisSettings,
) -> Option<PlayerAnalysis> {
    let player = replay
        .players
        .iter()
        .find(|player| player.player_id == player_id)?;
    let snapshots: Vec<&StatsSnapshot> = replay
        .stats
        .iter()
        .filter(|stats| stats.player_id == player_id)
        .collect();
    let cap_steps = supply::cap_steps(&replay.units, player_id);
    let supply_blocks = supply::supply_blocks(&snapshots, &cap_steps, replay.duration);

    let (chrono, worker_production) = match player.race {
        Race::Protoss => protoss_metrics(replay, player_id, &snapshots, settings),
        Race::Terran => (
            None,
            Some(terran_worker_production(
                replay, player_id, &snapshots, settings,
            )),
        ),
        _ => (None, None),
    };
    let production = matches!(player.race, Race::Protoss | Race::Terran)
        .then(|| army_production(replay, player_id, &snapshots, &supply_blocks));
    let (inject, larvae) = if player.race == Race::Zerg {
        zerg_metrics(replay, player_id, &snapshots)
    } else {
        (None, None)
    };
    let minutes = minutes::minute_stats(&minutes::MinuteInputs {
        snapshots: &snapshots,
        supply_blocks: &supply_blocks,
        chrono: chrono.as_ref(),
        probes: worker_production.as_ref(),
        inject: inject.as_ref(),
        larvae: larvae.as_ref(),
        actions: &action_times(replay, player_id),
        game_end: replay.duration,
    });
    Some(PlayerAnalysis {
        player_id,
        supply_blocks,
        checkpoints: workers::checkpoints(&snapshots, replay.duration),
        timings: key_timings(replay, player_id),
        chrono,
        worker_production,
        production,
        inject,
        larvae,
        opening: opening_tags(replay, player_id),
        opening_build: opening_items(replay, player_id),
        minutes,
    })
}

fn army_production(
    replay: &Replay,
    player_id: u8,
    snapshots: &[&StatsSnapshot],
    supply_blocks: &[Period],
) -> ProductionUsage {
    production::production_usage(&production::ProductionInputs {
        player_id,
        units: &replay.units,
        chrono_casts: &chrono_commands(replay, player_id),
        warp_gate_done: warp_gate_done(replay, player_id),
        snapshots,
        supply_blocks,
        game_end: replay.duration,
    })
}

/// Inject and larva use, counted only while not maxed out.
fn zerg_metrics(
    replay: &Replay,
    player_id: u8,
    snapshots: &[&StatsSnapshot],
) -> (Option<InjectUsage>, Option<LarvaUsage>) {
    let not_maxed = supply::not_maxed(snapshots, replay.duration);
    let inject = inject::inject_usage(&replay.units, player_id, &not_maxed, replay.duration);
    let larvae = larvae::larva_usage(&replay.units, player_id, &not_maxed, replay.duration);
    (Some(inject), Some(larvae))
}

fn key_timings(replay: &Replay, player_id: u8) -> KeyTimings {
    let mut timings = replay
        .build_of(player_id)
        .map(timings::key_timings)
        .unwrap_or_default();
    if let Some(build) = replay.build_of(player_id) {
        (timings.first_upgrade, timings.second_level_upgrade) =
            timings::upgrade_starts(build, &start_evidence(replay, player_id));
    }
    timings.first_fight = fights::first_fight(&replay.stats);
    timings
}

fn action_times(replay: &Replay, player_id: u8) -> Vec<GameLoop> {
    replay
        .actions
        .iter()
        .filter(|action| action.player_id == player_id)
        .map(|action| action.at)
        .collect()
}

/// The player's Chrono Boost casts with their targets, in time order; empty for other races
/// and for game versions whose Chrono ability id is unknown.
pub fn chrono_casts(replay: &Replay, player_id: u8) -> Vec<ChronoCast> {
    let is_protoss = replay
        .players
        .iter()
        .any(|player| player.player_id == player_id && player.race == Race::Protoss);
    if !is_protoss {
        return Vec::new();
    }
    chrono::casts_with_targets(&chrono_commands(replay, player_id), &units_by_tag(replay))
}

const WARP_GATE_RESEARCH: &str = "WarpGateResearch";

/// The player's research commands, their buildings' Chrono Boosts and when Warp Gate was done,
/// for exact start times.
pub fn start_evidence(replay: &Replay, player_id: u8) -> StartEvidence {
    let boosts = chrono::boosted_windows(&chrono_commands(replay, player_id))
        .into_iter()
        .map(|(building, windows)| (building, period::merge(windows)))
        .collect();
    StartEvidence {
        research: research_commands(replay, player_id),
        boosts,
        warp_gate_done: warp_gate_done(replay, player_id),
    }
}

fn warp_gate_done(replay: &Replay, player_id: u8) -> Option<GameLoop> {
    replay.build_of(player_id).and_then(|build| {
        build
            .steps
            .iter()
            .find(|step| step.name == WARP_GATE_RESEARCH)
            .map(|step| step.at)
    })
}

/// The player's research commands, in time order. Empty for game versions whose research
/// ability ids are unknown.
fn research_commands(replay: &Replay, player_id: u8) -> Vec<ResearchCommand> {
    replay
        .commands
        .iter()
        .filter(|command| command.player_id == player_id)
        .filter_map(|command| {
            let name = abilities::research(
                replay.game_build,
                command.ability_id,
                command.ability_command,
            )?;
            Some(ResearchCommand {
                at: command.at,
                name,
            })
        })
        .collect()
}

fn chrono_commands(replay: &Replay, player_id: u8) -> Vec<&Command> {
    let Some(ability_id) = abilities::chrono_boost(replay.game_build) else {
        return Vec::new();
    };
    replay
        .commands
        .iter()
        .filter(|command| command.player_id == player_id && command.ability_id == ability_id)
        .collect()
}

fn units_by_tag(replay: &Replay) -> HashMap<UnitTag, &UnitLife> {
    replay.units.iter().map(|unit| (unit.tag, unit)).collect()
}

fn protoss_metrics(
    replay: &Replay,
    player_id: u8,
    snapshots: &[&StatsSnapshot],
    settings: &AnalysisSettings,
) -> (Option<ChronoUsage>, Option<WorkerProduction>) {
    let nexuses: Vec<&UnitLife> = replay
        .units
        .iter()
        .filter(|unit| unit.owner == player_id && unit.unit_type == chrono::NEXUS)
        .collect();
    // Without the ability id, probe gaps are still useful; they just ignore Chrono speed-ups.
    let chrono_casts = chrono_commands(replay, player_id);

    let chrono = abilities::chrono_boost(replay.game_build)
        .map(|_| chrono::chrono_usage(&nexuses, &chrono_casts, replay.duration));
    let probes = worker_production::worker_production(&worker_production::WorkerInputs {
        town_halls: &nexuses,
        worker: PROBE,
        units: &replay.units,
        chrono_casts: &chrono_casts,
        snapshots,
        worker_target: settings.worker_target,
        game_end: replay.duration,
    });
    (chrono, Some(probes))
}

const PROBE: &str = "Probe";
const SCV: &str = "SCV";
/// Orbital Commands and Planetary Fortresses keep the type they started as.
const COMMAND_CENTER: &str = "CommandCenter";

/// Command Centers that never train an SCV are left out: they are macro Orbitals, built for
/// MULEs and scans (30 % of pro Terrans' Command Centers, in half their games), and would count
/// as idle until the worker target. An expansion that never made an SCV is missed with them.
fn terran_worker_production(
    replay: &Replay,
    player_id: u8,
    snapshots: &[&StatsSnapshot],
    settings: &AnalysisSettings,
) -> WorkerProduction {
    let trained_from: HashSet<UnitTag> = replay
        .units
        .iter()
        .filter(|unit| unit.owner == player_id && unit.unit_type == SCV)
        .filter_map(|unit| unit.creator)
        .collect();
    let command_centers: Vec<&UnitLife> = replay
        .units
        .iter()
        .filter(|unit| unit.owner == player_id && unit.unit_type == COMMAND_CENTER)
        .filter(|unit| trained_from.contains(&unit.tag))
        .collect();
    worker_production::worker_production(&worker_production::WorkerInputs {
        town_halls: &command_centers,
        worker: SCV,
        units: &replay.units,
        chrono_casts: &[],
        snapshots,
        worker_target: settings.worker_target,
        game_end: replay.duration,
    })
}
