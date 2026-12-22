//! Planned vs actual: a build file's steps checked against a game's replay, and which build a game
//! is compared with.

use crate::builds::BuildsFolder;
use crate::commands::{GameRef, default_player, load_game};
use crate::detail::shown_player;
use crate::library::Library;
use sc2_analysis::{
    PlannedStep, StepCheck, check_build, start_evidence, started_items, supply_count,
};
use sc2_live::{BuildOrder, load_builds};
use sc2_model::Replay;
use sc2_store::PlannedBuild;
use serde::Serialize;
use tauri::State;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepCheckView {
    pub planned_seconds: f64,
    /// The build's supply for the step, if it gives one.
    pub planned_supply: Option<u32>,
    pub text: String,
    pub count: u32,
    pub is_checked: bool,
    /// When the first one started; `None` if not checked or none were made.
    pub actual_seconds: Option<f64>,
    pub found: u32,
    pub is_estimated: bool,
    /// Supply used when the first one started.
    pub actual_supply: Option<u32>,
}

/// Planned vs actual: each step of the build against the game's replay.
#[tauri::command]
pub fn compare_build(
    folder: State<'_, BuildsFolder>,
    library: State<'_, Library>,
    game: GameRef,
    build_id: String,
    player_id: Option<u8>,
) -> Result<Vec<StepCheckView>, String> {
    let (builds, _) = load_builds(&folder.0);
    let build = builds
        .into_iter()
        .find(|build| build.id == build_id)
        .ok_or_else(|| format!("build {build_id} not found"))?;
    let (replay, owner) = load_game(&library, &game)?;
    let player_id = player_id.or_else(|| default_player(&game, &replay, owner));
    let player = shown_player(&replay, owner, player_id)
        .ok_or_else(|| format!("{game}: the replay has no players"))?;
    let checks = check_steps(&build, &replay, player.player_id);
    Ok(build
        .steps
        .into_iter()
        .zip(checks)
        .map(|(step, check)| step_check_view(step, check))
        .collect())
}

/// Each of the build's steps checked against what the player did in the replay.
pub fn check_steps(build: &BuildOrder, replay: &Replay, player_id: u8) -> Vec<StepCheck> {
    let empty = sc2_model::PlayerBuild {
        player_id,
        steps: Vec::new(),
        workers_built: 0,
    };
    let actual = replay.build_of(player_id).unwrap_or(&empty);
    let planned: Vec<PlannedStep> = build
        .steps
        .iter()
        .map(|step| PlannedStep {
            at_seconds: step.at_seconds,
            unit: Some(step.unit.clone()),
            count: step.count,
        })
        .collect();
    let evidence = start_evidence(replay, player_id);
    let supply = supply_count(&replay.units, player_id, &evidence);
    check_build(&planned, &started_items(actual, &evidence, &supply))
}

/// The build a game was played with, as far as is known.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedBuildView {
    /// Null when neither picked nor recorded live, or when "None" was picked.
    pub build_id: Option<String>,
    /// "picked" (on the game page), "live" (ran in live mode) or "none".
    pub source: &'static str,
}

/// `matchup` is the game's, from the shown player's side.
#[tauri::command]
pub fn planned_build(
    library: State<'_, Library>,
    game_id: i64,
    matchup: String,
) -> Result<PlannedBuildView, String> {
    let store = library.store()?;
    let planned = store
        .planned_build(game_id, &matchup)
        .map_err(|error| error.to_string())?;
    Ok(match planned {
        PlannedBuild::Picked(id) => PlannedBuildView {
            build_id: Some(id),
            source: "picked",
        },
        PlannedBuild::NoPlan => PlannedBuildView {
            build_id: None,
            source: "picked",
        },
        PlannedBuild::Live(id) => PlannedBuildView {
            build_id: Some(id),
            source: "live",
        },
        PlannedBuild::Unknown => PlannedBuildView {
            build_id: None,
            source: "none",
        },
    })
}

/// Remembers which build a game was played with, null for no plan; only builds that exist can
/// be picked.
#[tauri::command]
pub fn pick_game_build(
    folder: State<'_, BuildsFolder>,
    library: State<'_, Library>,
    game_id: i64,
    build_id: Option<String>,
) -> Result<(), String> {
    if let Some(build_id) = &build_id {
        let (builds, _) = load_builds(&folder.0);
        if !builds.iter().any(|build| &build.id == build_id) {
            return Err(format!("build {build_id} not found"));
        }
    }
    let store = library.store()?;
    store
        .pick_game_build(game_id, build_id.as_deref())
        .map_err(|error| format!("game {game_id}: {error}"))
}

fn step_check_view(step: sc2_live::BuildOrderStep, check: StepCheck) -> StepCheckView {
    let (is_checked, actual_seconds, found, is_estimated, actual_supply) = match check {
        StepCheck::NotChecked => (false, None, 0, false, None),
        StepCheck::Checked {
            actual_start_seconds,
            found,
            is_estimated,
            actual_supply,
        } => (
            true,
            actual_start_seconds,
            found,
            is_estimated,
            actual_supply,
        ),
    };
    StepCheckView {
        planned_seconds: step.at_seconds,
        planned_supply: step.supply,
        text: step.text,
        count: step.count,
        is_checked,
        actual_seconds,
        found,
        is_estimated,
        actual_supply,
    }
}
