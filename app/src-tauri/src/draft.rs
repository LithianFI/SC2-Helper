//! "Save as build": drafts a build order from one player's opening in a stored game and
//! writes it as a new build file.

use crate::builds::BuildsFolder;
use crate::commands::{GameRef, default_player, load_game};
use crate::detail::{opponent_names, shown_player};
use crate::key_steps::key_steps;
use crate::library::Library;
use sc2_analysis::{
    DraftItem, DraftStep, chrono_casts, draft_build, start_evidence, started_items, supply_count,
};
use sc2_live::{NewBuild, NewBuildStep, save_new_build};
use sc2_model::SECONDS_PER_MINUTE;
use sc2_model::{Player, Race, Replay};
use serde::Serialize;
use tauri::State;

/// Longer cut-offs are refused: past the opening it is no longer a build order.
const MAX_CUTOFF_MINUTES: f64 = 20.0;
const MAX_NAME_CHARS: usize = 100;
const ESTIMATE_NOTE: &str =
    "Times are when each step started; research with no command in the replay is estimated.";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftPlayerView {
    pub player_id: u8,
    pub name: String,
    pub race: &'static str,
    /// Builds are filed by matchup, so the player's race must be known.
    pub can_draft: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildDraftView {
    pub players: Vec<DraftPlayerView>,
    pub player_id: u8,
    pub matchup: String,
    /// A suggested name; the user may change it before saving.
    pub name: String,
    pub notes: String,
    pub steps: Vec<DraftStepView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftStepView {
    pub at_seconds: f64,
    pub text: String,
    pub is_estimated: bool,
    pub supply: Option<u32>,
}

/// The draft for `player_id`, or for the page's player (else the first one with a known
/// race) if `None`.
#[tauri::command]
pub fn draft_build_from_game(
    library: State<'_, Library>,
    game: GameRef,
    player_id: Option<u8>,
    cutoff_seconds: f64,
    include_chrono: bool,
) -> Result<BuildDraftView, String> {
    let (replay, owner) = load_game(&library, &game)?;
    let default = default_player(&game, &replay, owner);
    let player = draft_player(&replay, player_id, shown_player(&replay, owner, default))?;
    let steps = draft(&replay, player, cutoff_seconds, include_chrono)?;
    Ok(BuildDraftView {
        players: replay.players.iter().map(draft_player_view).collect(),
        player_id: player.player_id,
        matchup: replay.matchup_for(player),
        name: format!(
            "{} {} – {}",
            player.name,
            replay.matchup_for(player),
            replay.map
        ),
        notes: notes(&replay, player),
        steps: steps.iter().map(draft_step_view).collect(),
    })
}

/// Writes the draft as a new file; returns its id, e.g. `PvT/hero-pvt-washout-le.toml`.
/// The steps are drafted again here rather than taken from the UI.
#[tauri::command]
pub fn save_build_from_game(
    folder: State<'_, BuildsFolder>,
    library: State<'_, Library>,
    game: GameRef,
    player_id: u8,
    cutoff_seconds: f64,
    include_chrono: bool,
    name: String,
) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err(format!("the name must be 1–{MAX_NAME_CHARS} characters"));
    }
    let (replay, _) = load_game(&library, &game)?;
    let player = draft_player(&replay, Some(player_id), None)?;
    let steps = draft(&replay, player, cutoff_seconds, include_chrono)?;
    let build = NewBuild {
        name: name.to_owned(),
        notes: Some(notes(&replay, player)),
        // Any map: a build seen on one map is usually played on others too.
        maps: Vec::new(),
        speak_until_seconds: None,
        steps: new_build_steps(&steps),
        reminders: Vec::new(),
    };
    save_new_build(&folder.0, &replay.matchup_for(player), &build)
        .map_err(|error| error.to_string())
}

fn draft_player<'a>(
    replay: &'a Replay,
    wanted: Option<u8>,
    shown: Option<&'a Player>,
) -> Result<&'a Player, String> {
    let player = match wanted {
        Some(id) => replay
            .players
            .iter()
            .find(|player| player.player_id == id)
            .ok_or_else(|| format!("the game has no player {id}"))?,
        None => shown
            .filter(|player| can_draft(player))
            .or_else(|| replay.players.iter().find(|player| can_draft(player)))
            .ok_or("no player in this game has a known race")?,
    };
    if !can_draft(player) {
        return Err(format!(
            "{}'s race is unknown, so the build has no matchup",
            player.name
        ));
    }
    Ok(player)
}

fn can_draft(player: &Player) -> bool {
    matches!(player.race, Race::Protoss | Race::Terran | Race::Zerg)
}

fn draft(
    replay: &Replay,
    player: &Player,
    cutoff_seconds: f64,
    include_chrono: bool,
) -> Result<Vec<DraftStep>, String> {
    if !(cutoff_seconds > 0.0 && cutoff_seconds <= MAX_CUTOFF_MINUTES * SECONDS_PER_MINUTE) {
        return Err(format!(
            "the cut-off must be between 0:01 and {MAX_CUTOFF_MINUTES}:00"
        ));
    }
    let build = replay
        .build_of(player.player_id)
        .ok_or_else(|| format!("no build recorded for {}", player.name))?;
    let chrono = if include_chrono {
        chrono_casts(replay, player.player_id)
    } else {
        Vec::new()
    };
    let evidence = start_evidence(replay, player.player_id);
    let supply = supply_count(&replay.units, player.player_id, &evidence);
    let items = started_items(build, &evidence, &supply);
    Ok(draft_build(&items, &chrono, cutoff_seconds))
}

fn notes(replay: &Replay, player: &Player) -> String {
    let opponents = opponent_names(replay, player).join(", ");
    format!(
        "From {} vs {opponents} on {}. {ESTIMATE_NOTE}",
        player.name, replay.map
    )
}

fn draft_player_view(player: &Player) -> DraftPlayerView {
    DraftPlayerView {
        player_id: player.player_id,
        name: player.name.clone(),
        race: player.race.name(),
        can_draft: can_draft(player),
    }
}

fn draft_step_view(step: &DraftStep) -> DraftStepView {
    DraftStepView {
        at_seconds: step.at_seconds,
        text: step.text(),
        is_estimated: step.is_estimated,
        supply: step.supply,
    }
}

/// Only the key steps are spoken: a drafted opening lists every unit, too many cues to play by.
fn new_build_steps(steps: &[DraftStep]) -> Vec<NewBuildStep> {
    let names: Vec<String> = steps.iter().map(step_name).collect();
    steps
        .iter()
        .zip(key_steps(&names))
        .map(|(step, speak)| new_build_step(step, speak))
        .collect()
}

/// What the key-step rule looks at: the unit, else the text ("Chrono Boost: Nexus").
fn step_name(step: &DraftStep) -> String {
    match step.item {
        DraftItem::Unit(unit) => unit.to_owned(),
        DraftItem::Chrono(_) => step.text(),
    }
}

fn new_build_step(step: &DraftStep, speak: bool) -> NewBuildStep {
    NewBuildStep {
        at_seconds: step.at_seconds,
        text: step.text(),
        say: None,
        // Chrono steps have no unit, so planned-vs-actual leaves them unchecked.
        unit: match step.item {
            DraftItem::Unit(unit) => Some(unit.to_owned()),
            DraftItem::Chrono(_) => None,
        },
        // A count of one is the default; leaving it out keeps the file short.
        count: match step.item {
            DraftItem::Unit(_) => (step.count > 1).then_some(step.count),
            DraftItem::Chrono(_) => None,
        },
        supply: step.supply,
        speak,
    }
}
