//! Commands for the opponent database: who was played, their games, and the owner's notes.

use crate::commands::{TagRow, tag_row};
use crate::library::Library;
use crate::settings::game_modes;
use sc2_model::ToonHandle;
use sc2_store::{OpponentGame, OpponentSummary, Store};
use serde::Serialize;
use tauri::State;

/// Limits on what the user types, so a stray paste cannot bloat the database.
const MAX_NOTE_CHARS: usize = 4000;
const MAX_LABEL_CHARS: usize = 40;
const MAX_LABELS: usize = 20;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpponentRow {
    pub toon: String,
    pub name: String,
    pub clan_tag: Option<String>,
    pub other_names: Vec<String>,
    pub races: Vec<&'static str>,
    pub games: u32,
    pub wins: u32,
    pub losses: u32,
    pub last_played_unix: i64,
    /// Their rating going into the latest 1v1 that recorded one.
    pub mmr: Option<u32>,
    pub common_tags: Vec<TagCount>,
    pub note: String,
    pub labels: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagCount {
    pub name: String,
    pub games: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpponentGameRow {
    pub game_id: i64,
    pub ended_at_unix: i64,
    pub map: String,
    pub duration_seconds: f64,
    pub name: String,
    pub race: &'static str,
    /// The owner's result.
    pub result: &'static str,
    pub matchup: String,
    pub tags: Vec<TagRow>,
}

pub fn opponent_row(opponent: OpponentSummary) -> OpponentRow {
    OpponentRow {
        toon: opponent.toon.to_string(),
        name: opponent.name,
        clan_tag: opponent.clan_tag,
        other_names: opponent.other_names,
        races: opponent.races.iter().map(|race| race.name()).collect(),
        games: opponent.games,
        wins: opponent.wins,
        losses: opponent.losses,
        last_played_unix: opponent.last_played_unix,
        mmr: opponent.mmr,
        common_tags: opponent
            .common_tags
            .into_iter()
            .map(|(name, games)| TagCount { name, games })
            .collect(),
        note: opponent.note,
        labels: opponent.labels,
    }
}

fn opponent_game_row(game: OpponentGame) -> OpponentGameRow {
    OpponentGameRow {
        game_id: game.game_id,
        ended_at_unix: game.ended_at_unix,
        map: game.map,
        duration_seconds: game.duration.as_seconds(),
        name: game.name,
        race: game.race.name(),
        result: game.owner_result.name(),
        matchup: game.matchup,
        tags: game.tags.iter().map(|tag| tag_row(tag, false)).collect(),
    }
}

fn parse_toon(toon: &str) -> Result<ToonHandle, String> {
    toon.parse().map_err(|error| format!("{error}"))
}

fn with_store<T>(
    library: &Library,
    action: impl FnOnce(&mut Store) -> sc2_store::StoreResult<T>,
) -> Result<T, String> {
    let mut store = library.store.lock().map_err(|error| error.to_string())?;
    action(&mut store).map_err(|error| error.to_string())
}

/// Everyone the owners played against, most recently played first.
#[tauri::command]
pub fn list_opponents(library: State<'_, Library>) -> Result<Vec<OpponentRow>, String> {
    let opponents = with_store(&library, |store| store.opponents(game_modes(store)?))?;
    Ok(opponents.into_iter().map(opponent_row).collect())
}

#[tauri::command]
pub fn opponent_games(
    library: State<'_, Library>,
    toon: String,
) -> Result<Vec<OpponentGameRow>, String> {
    let toon = parse_toon(&toon)?;
    let games = with_store(&library, |store| {
        store.opponent_games(toon, game_modes(store)?)
    })?;
    Ok(games.into_iter().map(opponent_game_row).collect())
}

#[tauri::command]
pub fn set_opponent_note(
    library: State<'_, Library>,
    toon: String,
    note: String,
) -> Result<(), String> {
    let toon = parse_toon(&toon)?;
    if note.chars().count() > MAX_NOTE_CHARS {
        return Err(format!("notes are limited to {MAX_NOTE_CHARS} characters"));
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_secs() as i64;
    with_store(&library, |store| store.set_opponent_note(toon, &note, now))
}

#[tauri::command]
pub fn set_opponent_labels(
    library: State<'_, Library>,
    toon: String,
    labels: Vec<String>,
) -> Result<(), String> {
    let toon = parse_toon(&toon)?;
    if labels.len() > MAX_LABELS {
        return Err(format!("at most {MAX_LABELS} labels"));
    }
    if let Some(long) = labels
        .iter()
        .find(|label| label.trim().chars().count() > MAX_LABEL_CHARS)
    {
        return Err(format!(
            "labels are limited to {MAX_LABEL_CHARS} characters: {long:?}"
        ));
    }
    with_store(&library, |store| store.set_opponent_labels(toon, &labels))
}

#[tauri::command]
pub fn opponent_labels_in_use(library: State<'_, Library>) -> Result<Vec<String>, String> {
    with_store(&library, |store| store.opponent_labels_in_use())
}
