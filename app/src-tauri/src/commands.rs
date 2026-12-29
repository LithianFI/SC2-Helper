//! Commands the frontend calls, and the shapes it receives.

use crate::detail::GameDetail;
use crate::library::{Library, LibraryStatus};
use crate::live::{LiveView, SharedLiveView};
use sc2_analysis::MinuteStats;
use sc2_model::SECONDS_PER_MINUTE;
use sc2_model::{GameLoop, Replay, ToonHandle};
use sc2_store::{GameKind, GameSource, GameSummary, SummaryTag};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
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
    pub fourth_base_seconds: Option<f64>,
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
        fourth_base_seconds: seconds_of(timings.and_then(|timings| timings.fourth_base)),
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
    let store = library.store()?;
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

/// A game the pages can show: one in the library, or a replay file opened without importing it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GameRef {
    Stored(i64),
    File(PathBuf),
}

impl std::fmt::Display for GameRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stored(id) => write!(f, "game {id}"),
            Self::File(path) => write!(f, "{}", path.display()),
        }
    }
}

/// Re-reads the game's replay (~10 ms); also returns whose game it is, if anyone's. An opened
/// file belongs to whichever of the owner's accounts played in it.
pub fn load_game(
    library: &Library,
    game: &GameRef,
) -> Result<(Replay, Option<ToonHandle>), String> {
    match game {
        GameRef::Stored(id) => load_stored_game(library, *id),
        GameRef::File(path) => {
            let replay = load_replay_file(path)?;
            let own_toons: Vec<ToonHandle> = {
                let folders = library.folders.lock().map_err(|error| error.to_string())?;
                folders.iter().map(|folder| folder.toon).collect()
            };
            let owner = replay
                .players
                .iter()
                .map(|player| player.toon)
                .find(|toon| own_toons.contains(toon));
            Ok((replay, owner))
        }
    }
}

fn load_stored_game(library: &Library, id: i64) -> Result<(Replay, Option<ToonHandle>), String> {
    let file = {
        let store = library.store()?;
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

/// The path comes from the frontend (file dialog or a drop), so it is checked before reading.
fn load_replay_file(path: &std::path::Path) -> Result<Replay, String> {
    if !sc2_library::is_replay_file(path) || !path.is_file() {
        return Err(format!("{} is not a replay file", path.display()));
    }
    sc2_library::parse_replay(path).map_err(|error| error.to_string())
}

/// Whose view to show when none was asked for: for an opened file the owner didn't play in,
/// the winner's; otherwise `None`, leaving it to [`crate::detail::shown_player`].
pub fn default_player(game: &GameRef, replay: &Replay, owner: Option<ToonHandle>) -> Option<u8> {
    if !matches!(game, GameRef::File(_)) || owner.is_some() {
        return None;
    }
    replay
        .players
        .iter()
        .find(|player| player.result == sc2_model::GameResult::Win)
        .map(|player| player.player_id)
}

#[tauri::command]
pub fn game_detail(
    library: State<'_, Library>,
    game: GameRef,
    player_id: Option<u8>,
) -> Result<GameDetail, String> {
    let (replay, owner) = load_game(&library, &game)?;
    let player_id = player_id.or_else(|| default_player(&game, &replay, owner));
    let (model, is_custom_model) = {
        let store = library.store()?;
        crate::win_model::active_model(&store).map_err(|error| error.to_string())?
    };
    crate::detail::game_detail(&replay, owner, player_id, (&model, is_custom_model))
        .ok_or_else(|| format!("{game}: the replay has no players"))
}

#[tauri::command]
pub fn live_state(live: State<'_, SharedLiveView>) -> Result<LiveView, String> {
    live.lock()
        .map(|view| view.clone())
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_model::{GameResult, Player, Race};

    const OWN_TOON: ToonHandle = ToonHandle {
        region: 2,
        realm: 1,
        id: 1,
    };

    fn player(player_id: u8, result: GameResult) -> Player {
        Player {
            player_id,
            user_id: None,
            name: format!("p{player_id}"),
            clan_tag: None,
            race: Race::Protoss,
            result,
            team: player_id,
            toon: ToonHandle {
                id: u64::from(player_id),
                ..OWN_TOON
            },
            is_human: true,
            mmr: None,
        }
    }

    fn replay() -> Replay {
        Replay {
            map: "Test LE".into(),
            ended_at_unix: 0,
            game_build: 98745,
            duration: GameLoop(13440),
            players: vec![player(1, GameResult::Loss), player(2, GameResult::Win)],
            builds: vec![],
            stats: vec![],
            units: vec![],
            commands: vec![],
            actions: vec![],
            map_record: Default::default(),
        }
    }

    #[test]
    fn opened_files_show_the_winner_unless_the_owner_played() {
        let file = GameRef::File("game.SC2Replay".into());
        assert_eq!(default_player(&file, &replay(), None), Some(2));
        assert_eq!(default_player(&file, &replay(), Some(OWN_TOON)), None);
        assert_eq!(default_player(&GameRef::Stored(1), &replay(), None), None);
    }

    #[test]
    fn only_replay_files_are_read() {
        let error = load_replay_file(std::path::Path::new("/etc/passwd")).unwrap_err();
        assert!(error.contains("not a replay file"), "{error}");
        let missing =
            load_replay_file(std::path::Path::new("/nowhere/game.SC2Replay")).unwrap_err();
        assert!(missing.contains("not a replay file"), "{missing}");
    }
}
