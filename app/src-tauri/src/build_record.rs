//! A build's record: the games played with it, and how its steps usually went in them,
//! from the same planned-vs-actual check the game page uses.

use crate::builds::BuildsFolder;
use crate::commands::{GameRef, load_game};
use crate::detail::shown_player;
use crate::library::Library;
use crate::planned::check_steps;
use sc2_analysis::StepCheck;
use sc2_live::{BuildOrder, BuildOrderStep, load_builds};
use sc2_model::GameResult;
use sc2_store::BuildGame;
use serde::Serialize;
use std::collections::HashMap;
use tauri::State;

/// Steps are checked in this many of the newest games: enough for a habit, and each replay
/// takes a moment to re-read.
const CHECKED_GAMES: usize = 20;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildRecordView {
    /// Newest first; all of them, not only the checked ones.
    pub games: Vec<BuildGameView>,
    pub wins: u32,
    pub losses: u32,
    /// Games whose replays were read for `steps`.
    pub checked_games: u32,
    /// Of the newest games, those whose replay couldn't be read (moved or deleted).
    pub unreadable_games: u32,
    /// In the build's order.
    pub steps: Vec<StepRecordView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildGameView {
    pub game_id: i64,
    pub ended_at_unix: i64,
    pub map: String,
    pub duration_seconds: f64,
    pub matchup: String,
    pub result: &'static str,
    pub opponent: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepRecordView {
    pub planned_seconds: f64,
    pub text: String,
    /// The replay check knows what the step makes.
    pub is_checked: bool,
    /// Checked games in which it was made at all.
    pub made: u32,
    /// Checked games in which none were made.
    pub missed: u32,
    /// Median of (started − planned) where made; positive is late.
    pub median_delay_seconds: Option<f64>,
}

#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct WinsLosses {
    pub wins: u32,
    pub losses: u32,
}

/// Async so re-reading the replays runs off the UI thread.
#[tauri::command]
pub async fn build_record(
    folder: State<'_, BuildsFolder>,
    library: State<'_, Library>,
    build_id: String,
) -> Result<BuildRecordView, String> {
    let (builds, _) = load_builds(&folder.0);
    let build = builds
        .into_iter()
        .find(|build| build.id == build_id)
        .ok_or_else(|| format!("build {build_id} not found"))?;
    let games = library
        .store()?
        .build_games(&build_id)
        .map_err(|error| error.to_string())?;
    let mut checks = Vec::new();
    let mut unreadable_games = 0;
    for game in games.iter().take(CHECKED_GAMES) {
        match game_checks(&library, &build, game.game_id) {
            Ok(game_checks) => checks.push(game_checks),
            Err(error) => {
                eprintln!("build record: game {}: {error}", game.game_id);
                unreadable_games += 1;
            }
        }
    }
    let tally = tally(&games);
    Ok(BuildRecordView {
        wins: tally.wins,
        losses: tally.losses,
        checked_games: checks.len() as u32,
        unreadable_games,
        steps: step_records(&build.steps, &checks),
        games: games.into_iter().map(game_view).collect(),
    })
}

/// Wins and losses per build id, for the build list.
#[tauri::command]
pub async fn build_results(
    folder: State<'_, BuildsFolder>,
    library: State<'_, Library>,
) -> Result<HashMap<String, WinsLosses>, String> {
    let (builds, _) = load_builds(&folder.0);
    let store = library.store()?;
    let mut results = HashMap::new();
    for build in builds {
        let games = store
            .build_games(&build.id)
            .map_err(|error| error.to_string())?;
        if !games.is_empty() {
            results.insert(build.id, tally(&games));
        }
    }
    Ok(results)
}

fn game_checks(
    library: &Library,
    build: &BuildOrder,
    game_id: i64,
) -> Result<Vec<StepCheck>, String> {
    let (replay, owner) = load_game(library, &GameRef::Stored(game_id))?;
    let player = shown_player(&replay, owner, None).ok_or("the replay has no players")?;
    Ok(check_steps(build, &replay, player.player_id))
}

fn tally(games: &[BuildGame]) -> WinsLosses {
    let mut tally = WinsLosses::default();
    for game in games {
        match game.owner_result {
            GameResult::Win => tally.wins += 1,
            GameResult::Loss => tally.losses += 1,
            _ => {}
        }
    }
    tally
}

fn game_view(game: BuildGame) -> BuildGameView {
    BuildGameView {
        game_id: game.game_id,
        ended_at_unix: game.ended_at_unix,
        map: game.map,
        duration_seconds: game.duration.as_seconds(),
        matchup: game.matchup,
        result: game.owner_result.name(),
        opponent: game.opponent,
    }
}

/// How each step went across the games' checks (one list per game, in the build's order).
fn step_records(steps: &[BuildOrderStep], games: &[Vec<StepCheck>]) -> Vec<StepRecordView> {
    steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let mut delays = Vec::new();
            let mut missed = 0;
            let mut is_checked = false;
            for check in games.iter().filter_map(|checks| checks.get(index)) {
                if let StepCheck::Checked {
                    actual_start_seconds,
                    ..
                } = check
                {
                    is_checked = true;
                    match actual_start_seconds {
                        Some(start) => delays.push(start - step.at_seconds),
                        None => missed += 1,
                    }
                }
            }
            StepRecordView {
                planned_seconds: step.at_seconds,
                text: step.text.clone(),
                is_checked,
                made: delays.len() as u32,
                missed,
                median_delay_seconds: median(delays),
            }
        })
        .collect()
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    Some(if values.len().is_multiple_of(2) {
        (values[middle - 1] + values[middle]) / 2.0
    } else {
        values[middle]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(at_seconds: f64, text: &str) -> BuildOrderStep {
        BuildOrderStep {
            at_seconds,
            text: text.to_owned(),
            say: None,
            unit: text.to_owned(),
            count: 1,
            supply: None,
            speak: true,
        }
    }

    fn started(seconds: Option<f64>) -> StepCheck {
        StepCheck::Checked {
            actual_start_seconds: seconds,
            found: u32::from(seconds.is_some()),
            is_estimated: false,
            actual_supply: None,
        }
    }

    #[test]
    fn steps_get_their_median_delay_and_misses() {
        let steps = [step(87.0, "Nexus"), step(100.0, "Scout")];
        let games = [
            vec![started(Some(97.0)), StepCheck::NotChecked],
            vec![started(Some(90.0)), StepCheck::NotChecked],
            vec![started(None), StepCheck::NotChecked],
            vec![started(Some(107.0)), StepCheck::NotChecked],
        ];
        let records = step_records(&steps, &games);
        assert_eq!(
            (
                records[0].made,
                records[0].missed,
                records[0].median_delay_seconds
            ),
            (3, 1, Some(10.0))
        );
        assert!(!records[1].is_checked);
        assert_eq!(records[1].median_delay_seconds, None);
    }

    #[test]
    fn median_of_an_even_count_is_the_middle_pair_average() {
        assert_eq!(median(vec![4.0, -2.0, 10.0, 0.0]), Some(2.0));
        assert_eq!(median(Vec::new()), None);
    }
}
