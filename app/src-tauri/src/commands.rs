//! Commands the frontend calls, and the shapes it receives.

use crate::detail::GameDetail;
use crate::library::{Library, LibraryStatus};
use crate::live::{LiveView, SharedLiveView};
use sc2_analysis::MinuteStats;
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
    /// Time-based figures by game minute; empty when the player has no metrics. The app works
    /// out the chosen time range's values from these.
    pub minutes: Vec<MinuteRow>,
    pub second_base_seconds: Option<f64>,
    pub third_base_seconds: Option<f64>,
    pub first_gas_seconds: Option<f64>,
    pub cybernetics_core_seconds: Option<f64>,
    pub first_fight_seconds: Option<f64>,
    /// Starts of the first level 1 and level 2 combat upgrades.
    pub first_upgrade_seconds: Option<f64>,
    pub second_level_upgrade_seconds: Option<f64>,
    /// Workers and income at fixed game times (only those the game lasted to).
    pub checkpoints: Vec<CheckpointRow>,
    /// Opening tags of the row's player and their opponents, by time.
    pub tags: Vec<TagRow>,
    /// Players on other teams; empty for reference rows and watched games.
    pub opponent_names: Vec<String>,
    /// The owner's matchmaking rating going into the game; 1v1s only, never for reference rows.
    pub mmr: Option<u32>,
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

/// One game minute's figures; see `sc2_analysis::MinuteStats`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MinuteRow {
    pub supply_blocked_seconds: f64,
    pub supply_blocks: u32,
    pub workers: i32,
    pub snapshots: u32,
    pub unspent_total: f64,
    pub income_total: f64,
    pub chrono: Option<ChronoMinuteRow>,
    pub probes: Option<IdleRow>,
    pub inject: Option<InjectMinuteRow>,
    pub larvae: Option<IdleRow>,
    pub actions: u32,
    pub army_lost: i32,
    pub army_killed: i32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChronoMinuteRow {
    pub casts: u32,
    pub available: f64,
    pub wasted: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdleRow {
    pub idle_seconds: f64,
    pub possible_seconds: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InjectMinuteRow {
    pub injects: u32,
    pub injected_seconds: f64,
    pub possible_seconds: f64,
}

pub fn minute_row(minute: &MinuteStats) -> MinuteRow {
    let idle = |usage: &sc2_analysis::IdleMinute| IdleRow {
        idle_seconds: usage.idle_seconds,
        possible_seconds: usage.possible_seconds,
    };
    MinuteRow {
        supply_blocked_seconds: minute.supply_blocked_seconds,
        supply_blocks: minute.supply_blocks,
        workers: minute.workers,
        snapshots: minute.snapshots,
        unspent_total: minute.unspent_total,
        income_total: minute.income_total,
        chrono: minute.chrono.map(|usage| ChronoMinuteRow {
            casts: usage.casts,
            available: usage.available,
            wasted: usage.wasted,
        }),
        probes: minute.probes.as_ref().map(idle),
        inject: minute.inject.map(|usage| InjectMinuteRow {
            injects: usage.injects,
            injected_seconds: usage.injected_seconds,
            possible_seconds: usage.possible_seconds,
        }),
        larvae: minute.larvae.as_ref().map(idle),
        actions: minute.actions,
        army_lost: minute.army_lost,
        army_killed: minute.army_killed,
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckpointRow {
    pub minute: u32,
    pub workers: i32,
    pub income: i32,
}

pub fn to_row(owner: &str, game: GameSummary) -> GameRow {
    let metrics = game.owner_metrics.as_ref();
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
        minutes: metrics.map_or_else(Vec::new, |metrics| {
            metrics.minutes.iter().map(minute_row).collect()
        }),
        second_base_seconds: seconds_of(timings.and_then(|timings| timings.second_base)),
        third_base_seconds: seconds_of(timings.and_then(|timings| timings.third_base)),
        first_gas_seconds: seconds_of(timings.and_then(|timings| timings.first_gas)),
        cybernetics_core_seconds: seconds_of(timings.and_then(|timings| timings.cybernetics_core)),
        first_fight_seconds: seconds_of(timings.and_then(|timings| timings.first_fight)),
        first_upgrade_seconds: seconds_of(timings.and_then(|timings| timings.first_upgrade)),
        second_level_upgrade_seconds: seconds_of(
            timings.and_then(|timings| timings.second_level_upgrade),
        ),
        checkpoints: metrics.map_or_else(Vec::new, |metrics| {
            metrics.checkpoints.iter().map(checkpoint_row).collect()
        }),
        tags: game
            .tags
            .iter()
            .map(|SummaryTag { is_own, tag }| tag_row(tag, *is_own))
            .collect(),
        opponent_names: game.opponent_names,
        mmr: game.owner_mmr,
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
