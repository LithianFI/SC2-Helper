//! Commands the frontend calls, and the shapes it receives.

use crate::detail::GameDetail;
use crate::library::{Library, LibraryStatus};
use crate::live::{LiveView, SharedLiveView};
use sc2_model::{GameLoop, Replay, ToonHandle};
use sc2_store::{GameKind, GameSource, GameSummary, SummaryTag};
use serde::Serialize;
use tauri::State;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRow {
    pub id: i64,
    pub owner: String,
    /// "played", "observed", "noOpponent" or "versusAi".
    pub kind: &'static str,
    pub map: String,
    pub ended_at_unix: i64,
    pub duration_seconds: f64,
    pub matchup: Option<String>,
    pub race: Option<&'static str>,
    pub result: Option<&'static str>,
    pub supply_blocked_seconds: Option<f64>,
    pub chrono_used_percent: Option<f64>,
    /// Zerg: share of Hatchery time under inject in the first minutes.
    pub inject_uptime_percent: Option<f64>,
    pub probe_idle_percent: Option<f64>,
    pub spending_quotient: Option<f64>,
    pub average_unspent: Option<f64>,
    pub average_income: Option<f64>,
    pub second_base_seconds: Option<f64>,
    pub third_base_seconds: Option<f64>,
    pub first_gas_seconds: Option<f64>,
    pub cybernetics_core_seconds: Option<f64>,
    /// Workers and income at fixed game times (only those the game lasted to).
    pub checkpoints: Vec<CheckpointRow>,
    /// Opening tags of the row's player and their opponents, by time.
    pub tags: Vec<TagRow>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagRow {
    pub name: String,
    pub seconds: f64,
    pub detail: String,
    /// The row's (or page's) own player's tag, rather than an opponent's.
    pub is_own: bool,
}

pub fn tag_row(tag: &sc2_analysis::OpeningTag, is_own: bool) -> TagRow {
    TagRow {
        name: tag.name.clone(),
        seconds: tag.at.as_seconds(),
        detail: tag.detail.clone(),
        is_own,
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckpointRow {
    pub minute: u32,
    pub workers: i32,
    pub income: i32,
}

const PERCENT: f64 = 100.0;

pub fn to_row(owner: &str, game: GameSummary) -> GameRow {
    let metrics = game.owner_metrics.as_ref();
    let economy = metrics.and_then(|metrics| metrics.economy.as_ref());
    let timings = metrics.map(|metrics| &metrics.timings);
    GameRow {
        id: game.id,
        owner: owner.to_owned(),
        kind: match game.kind {
            GameKind::Played => "played",
            GameKind::Observed => "observed",
            GameKind::NoOpponent => "noOpponent",
            GameKind::VersusAi => "versusAi",
        },
        map: game.map,
        ended_at_unix: game.ended_at_unix,
        duration_seconds: game.duration.as_seconds(),
        matchup: game.matchup,
        race: game.owner_race.map(|race| race.name()),
        result: game.owner_result.map(|result| result.name()),
        supply_blocked_seconds: metrics.map(|metrics| metrics.supply_blocked_seconds),
        chrono_used_percent: metrics.and_then(|metrics| {
            ratio_percent(f64::from(metrics.chrono_casts?), metrics.chrono_available?)
        }),
        inject_uptime_percent: metrics.and_then(|metrics| {
            let inject = metrics.inject.as_ref()?;
            ratio_percent(inject.injected_seconds, inject.possible_seconds)
        }),
        probe_idle_percent: metrics.and_then(|metrics| {
            ratio_percent(metrics.probe_idle_seconds?, metrics.probe_nexus_seconds?)
        }),
        spending_quotient: economy.map(|economy| economy.spending_quotient),
        average_unspent: economy.map(|economy| economy.average_unspent),
        average_income: economy.map(|economy| economy.average_income),
        second_base_seconds: seconds_of(timings.and_then(|timings| timings.second_base)),
        third_base_seconds: seconds_of(timings.and_then(|timings| timings.third_base)),
        first_gas_seconds: seconds_of(timings.and_then(|timings| timings.first_gas)),
        cybernetics_core_seconds: seconds_of(timings.and_then(|timings| timings.cybernetics_core)),
        checkpoints: metrics.map_or_else(Vec::new, |metrics| {
            metrics.checkpoints.iter().map(checkpoint_row).collect()
        }),
        tags: game
            .tags
            .iter()
            .map(|SummaryTag { is_own, tag }| tag_row(tag, *is_own))
            .collect(),
    }
}

fn seconds_of(at: Option<GameLoop>) -> Option<f64> {
    at.map(GameLoop::as_seconds)
}

const SECONDS_PER_MINUTE: f64 = 60.0;

fn checkpoint_row(checkpoint: &sc2_analysis::Checkpoint) -> CheckpointRow {
    CheckpointRow {
        minute: (checkpoint.at.as_seconds() / SECONDS_PER_MINUTE).round() as u32,
        workers: checkpoint.workers,
        income: checkpoint.income,
    }
}

pub fn ratio_percent(part: f64, whole: f64) -> Option<f64> {
    (whole > 0.0).then(|| part / whole * PERCENT)
}

/// All games of every included profile, newest first.
#[tauri::command]
pub fn list_games(library: State<'_, Library>) -> Result<Vec<GameRow>, String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let mut rows = Vec::new();
    let folders = library
        .folders
        .lock()
        .map_err(|error| error.to_string())?
        .clone();
    for folder in &folders {
        let owner = folder.toon.to_string();
        let games = store
            .games(folder.toon)
            .map_err(|error| error.to_string())?;
        rows.extend(games.into_iter().map(|game| to_row(&owner, game)));
    }
    rows.sort_by_key(|row| std::cmp::Reverse(row.ended_at_unix));
    Ok(rows)
}

#[tauri::command]
pub fn library_status(library: State<'_, Library>) -> Result<LibraryStatus, String> {
    library
        .status
        .lock()
        .map(|status| status.clone())
        .map_err(|error| error.to_string())
}

/// Re-reads a stored game's replay (~10 ms); also returns whose game it is, if anyone's.
pub fn load_game(library: &Library, id: i64) -> Result<(Replay, Option<ToonHandle>), String> {
    let file = {
        let store = library.store.lock().map_err(|error| error.to_string())?;
        store.game_file(id).map_err(|error| error.to_string())?
    }
    .ok_or_else(|| format!("game {id} is not in the library"))?;
    let replay = sc2_library::parse_replay(&file.path).map_err(|error| error.to_string())?;
    let owner = match file.source {
        GameSource::Own(owner) => Some(owner),
        GameSource::Reference => None,
    };
    Ok((replay, owner))
}

/// Re-reads the game's replay for the single-game page, from `player_id`'s view if given.
#[tauri::command]
pub fn game_detail(
    library: State<'_, Library>,
    id: i64,
    player_id: Option<u8>,
) -> Result<GameDetail, String> {
    let (replay, owner) = load_game(&library, id)?;
    crate::detail::game_detail(&replay, owner, player_id)
        .ok_or_else(|| format!("game {id}: the replay has no players"))
}

#[tauri::command]
pub fn live_state(live: State<'_, SharedLiveView>) -> Result<LiveView, String> {
    live.lock()
        .map(|view| view.clone())
        .map_err(|error| error.to_string())
}
