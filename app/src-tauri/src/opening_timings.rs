//! Benchmarks' Openings view: one opening's steps timed over the pro games against the owner's,
//! and the pro game that opened most like the rest.

use crate::library::Library;
use sc2_analysis::{
    ItemKind, MIN_GAMES, StartedItem, StepSpread, StepTiming, most_typical, opening_timings,
    readable_name,
};
use sc2_store::{GameSource, OpeningGame, OpeningQuery};
use serde::Serialize;
use tauri::State;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningTimingsView {
    pub reference_games: usize,
    pub own_games: usize,
    /// Below this many games a side has no timings.
    pub min_games: usize,
    pub steps: Vec<StepRow>,
    pub typical: Option<TypicalGame>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepRow {
    pub name: String,
    pub nth: usize,
    pub kind: &'static str,
    pub reference: SpreadRow,
    pub own: Option<SpreadRow>,
    pub is_late: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpreadRow {
    pub median_seconds: f64,
    pub low_seconds: f64,
    pub high_seconds: f64,
    pub median_supply: u32,
    pub games: usize,
}

/// The pro game whose opening is closest to the others: a real build, not an average.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypicalGame {
    pub game_id: i64,
    pub player_id: u8,
    pub name: String,
    pub opponent: Option<String>,
    pub map: String,
    pub ended_at_unix: i64,
    pub result: &'static str,
}

#[tauri::command]
pub fn opening_timings_view(
    library: State<'_, Library>,
    matchup: String,
    opening: String,
    map: Option<String>,
) -> Result<OpeningTimingsView, String> {
    let owners: Vec<_> = library
        .folders
        .lock()
        .map_err(|error| error.to_string())?
        .iter()
        .map(|folder| folder.toon)
        .collect();
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let games_of = |source| {
        let query = OpeningQuery {
            source,
            matchup: &matchup,
            tag: &opening,
            map: map.as_deref(),
        };
        store.opening_games(&query)
    };
    let reference = games_of(GameSource::Reference).map_err(|error| error.to_string())?;
    let mut own = Vec::new();
    for owner in owners {
        own.extend(games_of(GameSource::Own(owner)).map_err(|error| error.to_string())?);
    }
    Ok(view(&reference, &own))
}

fn view(reference: &[OpeningGame], own: &[OpeningGame]) -> OpeningTimingsView {
    let reference_items: Vec<Vec<StartedItem>> =
        reference.iter().map(|game| game.items.clone()).collect();
    let own_items: Vec<Vec<StartedItem>> = own.iter().map(|game| game.items.clone()).collect();
    OpeningTimingsView {
        reference_games: reference.len(),
        own_games: own.len(),
        min_games: MIN_GAMES,
        steps: opening_timings(&own_items, &reference_items)
            .iter()
            .map(step_row)
            .collect(),
        typical: most_typical(&reference_items).map(|index| typical_game(&reference[index])),
    }
}

fn step_row(timing: &StepTiming) -> StepRow {
    StepRow {
        name: readable_name(timing.name),
        nth: timing.nth,
        kind: match timing.kind {
            ItemKind::Structure => "structure",
            ItemKind::Research => "research",
            ItemKind::Unit => "unit",
        },
        reference: spread_row(&timing.reference),
        own: timing.own.as_ref().map(spread_row),
        is_late: timing.is_late,
    }
}

fn spread_row(spread: &StepSpread) -> SpreadRow {
    SpreadRow {
        median_seconds: spread.median_seconds,
        low_seconds: spread.low_seconds,
        high_seconds: spread.high_seconds,
        median_supply: spread.median_supply,
        games: spread.games,
    }
}

fn typical_game(game: &OpeningGame) -> TypicalGame {
    TypicalGame {
        game_id: game.game_id,
        player_id: game.player_id,
        name: game.name.clone(),
        opponent: game.opponent.clone(),
        map: game.map.clone(),
        ended_at_unix: game.ended_at_unix,
        result: game.result.name(),
    }
}
