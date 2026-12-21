//! Benchmarks' Openings view: one opening's steps timed over the pro games against the owner's,
//! and the pro game that opened most like the rest.

use crate::library::Library;
use sc2_analysis::{
    ItemKind, MIN_GAMES, StartedItem, StepSpread, StepTiming, most_typical, opening_timings,
    readable_name,
};
use sc2_model::GameLoop;
use sc2_store::{GameSource, OpeningGame, OpeningQuery};
use serde::{Deserialize, Serialize};
use tauri::State;

/// Which games to time, beyond the matchup and opening. The opponent's opening and the game length
/// hold for both sides, so like is timed against like; the rest are about the pros only.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpeningFilters {
    pub map: Option<String>,
    pub opponent_opening: Option<String>,
    pub min_duration_seconds: Option<f64>,
    pub pro_player: Option<String>,
    pub since_unix: Option<i64>,
    #[serde(default)]
    pub is_wins_only: bool,
}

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

/// Async so the timing runs off the UI thread.
#[tauri::command]
pub async fn opening_timings_view(
    library: State<'_, Library>,
    matchup: String,
    opening: String,
    filters: OpeningFilters,
) -> Result<OpeningTimingsView, String> {
    let owners: Vec<_> = library
        .folders
        .lock()
        .map_err(|error| error.to_string())?
        .iter()
        .map(|folder| folder.toon)
        .collect();
    // The store stays locked only while reading, not while timing.
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let both_sides = OpeningQuery {
        source: GameSource::Reference,
        matchup: &matchup,
        tag: &opening,
        map: filters.map.as_deref(),
        opponent_tag: filters.opponent_opening.as_deref(),
        min_duration: filters.min_duration_seconds.map(GameLoop::from_seconds),
        player_name: None,
        since_unix: None,
        requires_win: false,
    };
    let pros = OpeningQuery {
        player_name: filters.pro_player.as_deref(),
        since_unix: filters.since_unix,
        requires_win: filters.is_wins_only,
        ..both_sides
    };
    let reference = store
        .opening_games(&pros)
        .map_err(|error| error.to_string())?;
    let mut own = Vec::new();
    for owner in owners {
        let query = OpeningQuery {
            source: GameSource::Own(owner),
            ..both_sides
        };
        own.extend(
            store
                .opening_games(&query)
                .map_err(|error| error.to_string())?,
        );
    }
    drop(store);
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
