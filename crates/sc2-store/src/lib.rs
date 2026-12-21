//! SQLite storage for imported games and their metrics. Holds summaries only;
//! timelines are re-read from the replay file when needed (~10 ms).

mod minutes;
mod opening_builds;
mod opponents;
mod planned_builds;
mod schema;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use sc2_analysis::{Checkpoint, KeyTimings, MinuteStats, OpeningTag, PlayerAnalysis};
use sc2_model::{GameLoop, GameResult, Race, Replay, ToonHandle};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub use opening_builds::{OpeningGame, OpeningQuery};
pub use opponents::{GameModes, OpponentGame, OpponentSummary};
pub use planned_builds::{LiveBuild, PlannedBuild};
pub use rusqlite::Error as StoreError;

/// How long a write waits for another connection's write to finish.
const BUSY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
pub type StoreResult<T> = Result<T, StoreError>;

/// Shorter games are left out of lists: someone left or restarted, and the metrics mean nothing.
pub const MIN_GAME_DURATION: GameLoop = GameLoop(1344); // 60 s

/// How the replay owner took part in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameKind {
    Played,
    /// The owner spectated; they are not among the players.
    Observed,
    /// Every player was on the owner's team (e.g. a game with no opponent loaded).
    NoOpponent,
    /// The opponents include the game's AI; such games don't say much about the owner's play.
    VersusAi,
}

impl GameKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Played => "played",
            Self::Observed => "observed",
            Self::NoOpponent => "no_opponent",
            Self::VersusAi => "vs_ai",
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "observed" => Self::Observed,
            "no_opponent" => Self::NoOpponent,
            "vs_ai" => Self::VersusAi,
            _ => Self::Played,
        }
    }
}

/// Where a game comes from: a profile's own replay folder, or a reference folder such as
/// a pro replay pack. Reference games have no owner and stay out of the owners' lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameSource {
    Own(ToonHandle),
    Reference,
}

const OWN_SOURCE: &str = "own";
const REFERENCE_SOURCE: &str = "reference";

impl GameSource {
    fn as_str(self) -> &'static str {
        match self {
            Self::Own(_) => OWN_SOURCE,
            Self::Reference => REFERENCE_SOURCE,
        }
    }

    /// Stored in `games.owner_toon`; empty for reference games.
    fn owner_text(self) -> String {
        match self {
            Self::Own(owner) => owner.to_string(),
            Self::Reference => String::new(),
        }
    }
}

/// Identifies a version of a file on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStamp {
    pub path: PathBuf,
    pub size: u64,
    pub modified_unix: i64,
}

pub struct NewGame<'a> {
    pub file: &'a FileStamp,
    pub source: GameSource,
    pub kind: GameKind,
    pub replay: &'a Replay,
    pub analyses: &'a [PlayerAnalysis],
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayerMetrics {
    pub timings: KeyTimings,
    /// Workers and income at fixed game times, in time order.
    pub checkpoints: Vec<Checkpoint>,
    /// Time-based figures by game minute, in order; a time range's values sum these.
    pub minutes: Vec<MinuteStats>,
}

/// One game in the owner's list, with the owner's own result and metrics when they played.
/// For reference games, one per player, from that player's view.
#[derive(Debug, Clone, PartialEq)]
pub struct GameSummary {
    pub id: i64,
    pub kind: GameKind,
    pub map: String,
    pub ended_at_unix: i64,
    pub duration: GameLoop,
    pub game_build: u32,
    pub owner_race: Option<Race>,
    pub owner_result: Option<GameResult>,
    pub matchup: Option<String>,
    pub owner_metrics: Option<PlayerMetrics>,
    /// Opening tags of the player the summary is for and of their opponents, by time.
    pub tags: Vec<SummaryTag>,
    /// Names of the players on other teams, by player id; empty in reference summaries and
    /// games the owner only watched.
    pub opponent_names: Vec<String>,
    /// The owner's matchmaking rating going into the game, in 1v1s only (team games carry no
    /// team rating); `None` in reference summaries, where a pro's ladder rating isn't a benchmark.
    pub owner_mmr: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SummaryTag {
    /// The summary's own player's tag, rather than an opponent's.
    pub is_own: bool,
    pub tag: OpeningTag,
}

/// Where a stored game came from, for re-reading its timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameFile {
    pub path: PathBuf,
    pub source: GameSource,
}

/// A game from a reference folder, with every player since none of them is the owner.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceGame {
    pub id: i64,
    pub map: String,
    pub ended_at_unix: i64,
    pub duration: GameLoop,
    pub game_build: u32,
    /// In player id order.
    pub players: Vec<ReferencePlayer>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReferencePlayer {
    pub player_id: u8,
    pub name: String,
    pub clan_tag: Option<String>,
    pub race: Race,
    pub result: GameResult,
    pub team: u8,
    /// From this player's point of view, e.g. PvZ.
    pub matchup: String,
    /// Their opening tags, by time.
    pub tags: Vec<OpeningTag>,
}

pub struct Store {
    connection: Connection,
}

impl Store {
    pub fn open(path: &Path) -> StoreResult<Self> {
        Self::with_connection(Connection::open(path)?)
    }

    pub fn open_in_memory() -> StoreResult<Self> {
        Self::with_connection(Connection::open_in_memory()?)
    }

    fn with_connection(connection: Connection) -> StoreResult<Self> {
        // WAL lets the app read while a background import writes through another connection.
        connection.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))?;
        connection.busy_timeout(BUSY_TIMEOUT)?;
        schema::migrate(&connection)?;
        Ok(Self { connection })
    }

    /// True if the file is new, changed, or was imported by an older analysis version.
    pub fn needs_import(&self, file: &FileStamp, analysis_version: u32) -> StoreResult<bool> {
        let known: Option<(i64, i64, u32)> = self
            .connection
            .query_row(
                "SELECT size, modified_unix, analysis_version FROM files WHERE path = ?1",
                [path_text(&file.path)],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        Ok(known.is_none_or(|(size, modified, version)| {
            size != file.size as i64 || modified != file.modified_unix || version < analysis_version
        }))
    }

    /// Stores the game (replacing an earlier import of the same game) and records the file.
    pub fn save_game(&mut self, game: &NewGame<'_>, analysis_version: u32) -> StoreResult<i64> {
        let transaction = self.connection.transaction()?;
        let key = game_key(game.replay, game.source);
        transaction.execute("DELETE FROM games WHERE game_key = ?1", [&key])?;
        let game_id = insert_game(&transaction, &key, game, analysis_version)?;
        for player in &game.replay.players {
            transaction.execute(
                "INSERT INTO players (game_id, player_id, name, clan_tag, race, result, team, toon, is_human, matchup,
                                      mmr)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    game_id,
                    player.player_id,
                    player.name,
                    player.clan_tag,
                    player.race.name(),
                    player.result.name(),
                    player.team,
                    player.toon.to_string(),
                    player.is_human,
                    game.replay.matchup_for(player),
                    player.mmr,
                ],
            )?;
        }
        for analysis in game.analyses {
            insert_analysis(&transaction, game_id, analysis)?;
        }
        upsert_file(
            &transaction,
            game.file,
            Some(game_id),
            None,
            analysis_version,
        )?;
        transaction.commit()?;
        Ok(game_id)
    }

    /// Remembers a file that could not be imported, so it is not retried until it changes.
    pub fn save_failure(
        &mut self,
        file: &FileStamp,
        error: &str,
        analysis_version: u32,
    ) -> StoreResult<()> {
        let transaction = self.connection.transaction()?;
        upsert_file(&transaction, file, None, Some(error), analysis_version)?;
        transaction.commit()
    }

    /// The owner's games of at least [`MIN_GAME_DURATION`], newest first.
    pub fn games(&self, owner: ToonHandle) -> StoreResult<Vec<GameSummary>> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT {GAME_SUMMARY_COLUMNS}
             FROM games g
             LEFT JOIN players p ON p.game_id = g.id AND p.toon = g.owner_toon
             LEFT JOIN player_metrics m ON m.game_id = p.game_id AND m.player_id = p.player_id
             WHERE g.owner_toon = ?1 AND g.duration_loops >= ?2
             ORDER BY g.ended_at_unix DESC"
        ))?;
        let rows = statement.query_map(
            params![owner.to_string(), MIN_GAME_DURATION.0],
            game_summary_from_row,
        )?;
        let mut games: Vec<GameSummary> = rows.collect::<StoreResult<_>>()?;
        let mut checkpoints = self.owner_checkpoints(owner)?;
        let mut minutes = minutes::owner_minutes(&self.connection, owner)?;
        let mut tags = self.owner_tags(owner)?;
        let mut opponent_names = self.owner_opponent_names(owner)?;
        for game in &mut games {
            game.opponent_names = opponent_names.remove(&game.id).unwrap_or_default();
            if let Some(metrics) = &mut game.owner_metrics {
                metrics.checkpoints = checkpoints.remove(&game.id).unwrap_or_default();
                metrics.minutes = minutes.remove(&game.id).unwrap_or_default();
            }
            game.tags = tags.remove(&game.id).unwrap_or_default();
        }
        Ok(games)
    }

    /// Every player of every reference game, each as a summary from that player's view, so
    /// pro games compare directly with the owner's. Newest first.
    pub fn reference_player_games(&self) -> StoreResult<Vec<GameSummary>> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT {GAME_SUMMARY_COLUMNS}, p.player_id, p.team
             FROM games g
             JOIN players p ON p.game_id = g.id
             LEFT JOIN player_metrics m ON m.game_id = p.game_id AND m.player_id = p.player_id
             WHERE g.source = ?1 AND g.duration_loops >= ?2
             ORDER BY g.ended_at_unix DESC, p.player_id"
        ))?;
        let rows = statement.query_map(params![REFERENCE_SOURCE, MIN_GAME_DURATION.0], |row| {
            let player_id: u8 = row.get(GAME_SUMMARY_COLUMN_COUNT)?;
            let team: u8 = row.get(GAME_SUMMARY_COLUMN_COUNT + 1)?;
            let mut summary = game_summary_from_row(row)?;
            // Each player played the game they are shown in.
            summary.kind = GameKind::Played;
            summary.owner_mmr = None;
            Ok((player_id, team, summary))
        })?;
        let mut checkpoints = self.reference_checkpoints()?;
        let mut minutes = minutes::reference_minutes(&self.connection)?;
        let tags = self.reference_tags()?;
        rows.map(|row| {
            let (player_id, team, mut summary) = row?;
            if let Some(metrics) = &mut summary.owner_metrics {
                metrics.checkpoints = checkpoints
                    .remove(&(summary.id, player_id))
                    .unwrap_or_default();
                metrics.minutes = minutes.remove(&(summary.id, player_id)).unwrap_or_default();
            }
            summary.tags = tags
                .get(&summary.id)
                .map(|game_tags| tags_seen_by(game_tags, player_id, team))
                .unwrap_or_default();
            Ok(summary)
        })
        .collect()
    }

    /// Checkpoints of every player in reference games, by game and player id.
    fn reference_checkpoints(&self) -> StoreResult<HashMap<(i64, u8), Vec<Checkpoint>>> {
        let mut statement = self.connection.prepare(
            "SELECT c.game_id, c.player_id, c.at_loop, c.workers, c.income
             FROM player_checkpoints c JOIN games g ON g.id = c.game_id
             WHERE g.source = ?1
             ORDER BY c.game_id, c.player_id, c.at_loop",
        )?;
        let rows = statement.query_map([REFERENCE_SOURCE], |row| {
            Ok((
                (row.get::<_, i64>(0)?, row.get::<_, u8>(1)?),
                Checkpoint {
                    at: GameLoop(row.get(2)?),
                    workers: row.get(3)?,
                    income: row.get(4)?,
                },
            ))
        })?;
        let mut by_player: HashMap<(i64, u8), Vec<Checkpoint>> = HashMap::new();
        for row in rows {
            let (key, checkpoint) = row?;
            by_player.entry(key).or_default().push(checkpoint);
        }
        Ok(by_player)
    }

    /// Tags of the owner and their opponents in every game the owner played, by game id.
    /// Names of the players against the owner, by game id.
    fn owner_opponent_names(&self, owner: ToonHandle) -> StoreResult<HashMap<i64, Vec<String>>> {
        let mut statement = self.connection.prepare(
            "SELECT p.game_id, p.name
             FROM players p
             JOIN players o ON o.game_id = p.game_id AND o.toon = ?1
             WHERE p.team <> o.team
             ORDER BY p.game_id, p.player_id",
        )?;
        let rows = statement.query_map([owner.to_string()], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut by_game: HashMap<i64, Vec<String>> = HashMap::new();
        for row in rows {
            let (game_id, name) = row?;
            by_game.entry(game_id).or_default().push(name);
        }
        Ok(by_game)
    }

    fn owner_tags(&self, owner: ToonHandle) -> StoreResult<HashMap<i64, Vec<SummaryTag>>> {
        let mut statement = self.connection.prepare(
            "SELECT t.game_id, t.tag, t.at_loop, t.detail, p.player_id = o.player_id
             FROM player_tags t
             JOIN players p ON p.game_id = t.game_id AND p.player_id = t.player_id
             JOIN players o ON o.game_id = t.game_id AND o.toon = ?1
             WHERE p.player_id = o.player_id OR p.team <> o.team
             ORDER BY t.game_id, t.at_loop",
        )?;
        let rows = statement.query_map([owner.to_string()], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                SummaryTag {
                    is_own: row.get(4)?,
                    tag: tag_from_row(row, 1)?,
                },
            ))
        })?;
        let mut by_game: HashMap<i64, Vec<SummaryTag>> = HashMap::new();
        for row in rows {
            let (game_id, tag) = row?;
            by_game.entry(game_id).or_default().push(tag);
        }
        Ok(by_game)
    }

    /// Every tag in reference games, with its player's id and team, by game id.
    fn reference_tags(&self) -> StoreResult<HashMap<i64, Vec<PlayerTag>>> {
        let mut statement = self.connection.prepare(
            "SELECT t.game_id, t.player_id, p.team, t.tag, t.at_loop, t.detail
             FROM player_tags t
             JOIN players p ON p.game_id = t.game_id AND p.player_id = t.player_id
             JOIN games g ON g.id = t.game_id
             WHERE g.source = ?1
             ORDER BY t.game_id, t.at_loop",
        )?;
        let rows = statement.query_map([REFERENCE_SOURCE], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                (row.get(1)?, row.get(2)?, tag_from_row(row, 3)?),
            ))
        })?;
        let mut by_game: HashMap<i64, Vec<PlayerTag>> = HashMap::new();
        for row in rows {
            let (game_id, tag) = row?;
            by_game.entry(game_id).or_default().push(tag);
        }
        Ok(by_game)
    }

    /// The owner's checkpoints in every game they played, by game id.
    fn owner_checkpoints(&self, owner: ToonHandle) -> StoreResult<HashMap<i64, Vec<Checkpoint>>> {
        let mut statement = self.connection.prepare(
            "SELECT c.game_id, c.at_loop, c.workers, c.income
             FROM player_checkpoints c
             JOIN players p ON p.game_id = c.game_id AND p.player_id = c.player_id
             WHERE p.toon = ?1
             ORDER BY c.game_id, c.at_loop",
        )?;
        let rows = statement.query_map([owner.to_string()], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                Checkpoint {
                    at: GameLoop(row.get(1)?),
                    workers: row.get(2)?,
                    income: row.get(3)?,
                },
            ))
        })?;
        let mut by_game: HashMap<i64, Vec<Checkpoint>> = HashMap::new();
        for row in rows {
            let (game_id, checkpoint) = row?;
            by_game.entry(game_id).or_default().push(checkpoint);
        }
        Ok(by_game)
    }

    /// The replay file of a stored game (any one, if copies exist); `None` if the id is unknown.
    pub fn game_file(&self, game_id: i64) -> StoreResult<Option<GameFile>> {
        self.connection
            .query_row(
                "SELECT f.path, g.owner_toon, g.source FROM games g JOIN files f ON f.game_id = g.id
                 WHERE g.id = ?1 ORDER BY f.path LIMIT 1",
                [game_id],
                |row| {
                    let source = if row.get::<_, String>(2)? == REFERENCE_SOURCE {
                        GameSource::Reference
                    } else {
                        GameSource::Own(toon_from_row(row, 1)?)
                    };
                    Ok(GameFile {
                        path: PathBuf::from(row.get::<_, String>(0)?),
                        source,
                    })
                },
            )
            .optional()
    }

    /// Reference games of at least [`MIN_GAME_DURATION`], newest first.
    pub fn reference_games(&self) -> StoreResult<Vec<ReferenceGame>> {
        let mut statement = self.connection.prepare(
            "SELECT id, map, ended_at_unix, duration_loops, game_build FROM games
             WHERE source = ?1 AND duration_loops >= ?2
             ORDER BY ended_at_unix DESC",
        )?;
        let rows = statement.query_map(params![REFERENCE_SOURCE, MIN_GAME_DURATION.0], |row| {
            Ok(ReferenceGame {
                id: row.get(0)?,
                map: row.get(1)?,
                ended_at_unix: row.get(2)?,
                duration: GameLoop(row.get(3)?),
                game_build: row.get(4)?,
                players: Vec::new(),
            })
        })?;
        let mut games: Vec<ReferenceGame> = rows.collect::<StoreResult<_>>()?;
        let mut players = self.reference_players()?;
        let mut tags = self.reference_tags()?;
        for game in &mut games {
            game.players = players.remove(&game.id).unwrap_or_default();
            for (player_id, _, tag) in tags.remove(&game.id).unwrap_or_default() {
                if let Some(player) = game
                    .players
                    .iter_mut()
                    .find(|player| player.player_id == player_id)
                {
                    player.tags.push(tag);
                }
            }
        }
        Ok(games)
    }

    /// The players with an opening and their opening builds, newest game first: the owner in
    /// their own games, or every player of the reference games.
    pub fn opening_games(&self, query: &OpeningQuery<'_>) -> StoreResult<Vec<OpeningGame>> {
        opening_builds::opening_games(&self.connection, query)
    }

    /// Players of every reference game, by game id.
    fn reference_players(&self) -> StoreResult<HashMap<i64, Vec<ReferencePlayer>>> {
        let mut statement = self.connection.prepare(
            "SELECT p.game_id, p.player_id, p.name, p.clan_tag, p.race, p.result, p.team, p.matchup
             FROM players p JOIN games g ON g.id = p.game_id
             WHERE g.source = ?1
             ORDER BY p.game_id, p.player_id",
        )?;
        let rows = statement.query_map([REFERENCE_SOURCE], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                ReferencePlayer {
                    player_id: row.get(1)?,
                    name: row.get(2)?,
                    clan_tag: row.get(3)?,
                    race: Race::from_replay_name(&row.get::<_, String>(4)?),
                    result: GameResult::from_replay_name(&row.get::<_, String>(5)?),
                    team: row.get(6)?,
                    matchup: row.get(7)?,
                    tags: Vec::new(),
                },
            ))
        })?;
        let mut by_game: HashMap<i64, Vec<ReferencePlayer>> = HashMap::new();
        for row in rows {
            let (game_id, player) = row?;
            by_game.entry(game_id).or_default().push(player);
        }
        Ok(by_game)
    }

    /// Forgets the files under `folder`, and the reference games no other file holds.
    /// Returns how many games were removed.
    pub fn remove_reference_folder(&mut self, folder: &Path) -> StoreResult<usize> {
        self.remove_folder(folder, REFERENCE_SOURCE)
    }

    /// Forgets the files under a profile's replay folder, and the own games no other file holds
    /// (a game two owners played together stays while the other's copy is there).
    pub fn remove_own_folder(&mut self, folder: &Path) -> StoreResult<usize> {
        self.remove_folder(folder, OWN_SOURCE)
    }

    fn remove_folder(&mut self, folder: &Path, source: &str) -> StoreResult<usize> {
        let mut prefix = path_text(folder);
        if !prefix.ends_with(std::path::MAIN_SEPARATOR) {
            prefix.push(std::path::MAIN_SEPARATOR);
        }
        let transaction = self.connection.transaction()?;
        // substr instead of LIKE, so `%` and `_` in folder names need no escaping.
        transaction.execute(
            "DELETE FROM files WHERE substr(path, 1, length(?1)) = ?1",
            [&prefix],
        )?;
        let removed = transaction.execute(
            "DELETE FROM games WHERE source = ?1
             AND NOT EXISTS (SELECT 1 FROM files f WHERE f.game_id = games.id)",
            [source],
        )?;
        transaction.commit()?;
        Ok(removed)
    }

    /// Every in-game name the account has played under, so a live game can tell which player it is.
    pub fn player_names(&self, toon: ToonHandle) -> StoreResult<Vec<String>> {
        let mut statement = self
            .connection
            .prepare("SELECT DISTINCT name FROM players WHERE toon = ?1 ORDER BY name")?;
        let rows = statement.query_map([toon.to_string()], |row| row.get(0))?;
        rows.collect()
    }

    pub fn setting(&self, key: &str) -> StoreResult<Option<String>> {
        self.connection
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()
    }

    /// Forgets a setting; nothing happens if it was never set.
    pub fn remove_setting(&self, key: &str) -> StoreResult<()> {
        self.connection
            .execute("DELETE FROM settings WHERE key = ?1", [key])?;
        Ok(())
    }

    pub fn set_setting(&self, key: &str, value: &str) -> StoreResult<()> {
        self.connection.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    pub fn failed_files(&self) -> StoreResult<Vec<(PathBuf, String)>> {
        let mut statement = self
            .connection
            .prepare("SELECT path, error FROM files WHERE error IS NOT NULL ORDER BY path")?;
        let rows = statement.query_map([], |row| {
            Ok((PathBuf::from(row.get::<_, String>(0)?), row.get(1)?))
        })?;
        rows.collect()
    }
}

/// Stable across file names and copies: end time, length and the players' accounts.
/// Reference games get their own keys, so a game that is both one of the owner's and in
/// a reference pack is kept as both.
fn game_key(replay: &Replay, source: GameSource) -> String {
    let mut toons: Vec<String> = replay
        .players
        .iter()
        .map(|player| player.toon.to_string())
        .collect();
    toons.sort();
    let key = format!(
        "{}:{}:{}",
        replay.ended_at_unix,
        replay.duration.0,
        toons.join(",")
    );
    match source {
        GameSource::Own(_) => key,
        GameSource::Reference => format!("{REFERENCE_SOURCE}:{key}"),
    }
}

fn toon_from_row(row: &rusqlite::Row<'_>, column: usize) -> rusqlite::Result<ToonHandle> {
    let text: String = row.get(column)?;
    text.parse::<ToonHandle>().map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            column,
            rusqlite::types::Type::Text,
            Box::new(error),
        )
    })
}

fn insert_game(
    transaction: &Transaction<'_>,
    key: &str,
    game: &NewGame<'_>,
    analysis_version: u32,
) -> StoreResult<i64> {
    transaction.execute(
        "INSERT INTO games (game_key, owner_toon, kind, map, ended_at_unix, duration_loops, game_build,
                            analysis_version, source)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            key,
            game.source.owner_text(),
            game.kind.as_str(),
            game.replay.map,
            game.replay.ended_at_unix,
            game.replay.duration.0,
            game.replay.game_build,
            analysis_version,
            game.source.as_str(),
        ],
    )?;
    Ok(transaction.last_insert_rowid())
}

fn insert_analysis(
    transaction: &Transaction<'_>,
    game_id: i64,
    analysis: &PlayerAnalysis,
) -> StoreResult<()> {
    let timings = &analysis.timings;
    transaction.execute(
        "INSERT INTO player_metrics (game_id, player_id, second_base_loop, third_base_loop, first_gas_loop,
                                     cybernetics_core_loop, first_fight_loop, first_upgrade_loop,
                                     second_level_upgrade_loop)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            game_id,
            analysis.player_id,
            timings.second_base.map(|at| at.0),
            timings.third_base.map(|at| at.0),
            timings.first_gas.map(|at| at.0),
            timings.cybernetics_core.map(|at| at.0),
            timings.first_fight.map(|at| at.0),
            timings.first_upgrade.map(|at| at.0),
            timings.second_level_upgrade.map(|at| at.0),
        ],
    )?;
    minutes::insert(transaction, game_id, analysis.player_id, &analysis.minutes)?;
    opening_builds::insert(
        transaction,
        game_id,
        analysis.player_id,
        &analysis.opening_build,
    )?;
    for tag in &analysis.opening {
        transaction.execute(
            "INSERT INTO player_tags (game_id, player_id, tag, at_loop, detail)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![game_id, analysis.player_id, tag.name, tag.at.0, tag.detail],
        )?;
    }
    for checkpoint in &analysis.checkpoints {
        transaction.execute(
            "INSERT INTO player_checkpoints (game_id, player_id, at_loop, workers, income)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                game_id,
                analysis.player_id,
                checkpoint.at.0,
                checkpoint.workers,
                checkpoint.income
            ],
        )?;
    }
    Ok(())
}

fn upsert_file(
    transaction: &Transaction<'_>,
    file: &FileStamp,
    game_id: Option<i64>,
    error: Option<&str>,
    analysis_version: u32,
) -> StoreResult<()> {
    transaction.execute(
        "INSERT INTO files (path, size, modified_unix, game_id, error, analysis_version)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (path) DO UPDATE SET size = excluded.size, modified_unix = excluded.modified_unix,
             game_id = excluded.game_id, error = excluded.error, analysis_version = excluded.analysis_version",
        params![path_text(&file.path), file.size as i64, file.modified_unix, game_id, error, analysis_version],
    )?;
    Ok(())
}

/// What [`game_summary_from_row`] reads, from `games g`, `players p` and `player_metrics m`.
const GAME_SUMMARY_COLUMNS: &str =
    "g.id, g.kind, g.map, g.ended_at_unix, g.duration_loops, g.game_build,
    p.race, p.result, p.matchup,
    m.game_id IS NOT NULL,
    m.second_base_loop, m.third_base_loop, m.first_gas_loop, m.cybernetics_core_loop,
    m.first_fight_loop, m.first_upgrade_loop, m.second_level_upgrade_loop,
    CASE WHEN (SELECT COUNT(*) FROM players o WHERE o.game_id = g.id) = 2 THEN p.mmr END";
/// Columns selected after these start at this index.
const GAME_SUMMARY_COLUMN_COUNT: usize = 18;

fn game_summary_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<GameSummary> {
    let race: Option<String> = row.get(6)?;
    let result: Option<String> = row.get(7)?;
    let has_metrics: bool = row.get(9)?;
    let owner_metrics = if has_metrics {
        Some(PlayerMetrics {
            timings: KeyTimings {
                second_base: row.get::<_, Option<u32>>(10)?.map(GameLoop),
                third_base: row.get::<_, Option<u32>>(11)?.map(GameLoop),
                first_gas: row.get::<_, Option<u32>>(12)?.map(GameLoop),
                cybernetics_core: row.get::<_, Option<u32>>(13)?.map(GameLoop),
                first_fight: row.get::<_, Option<u32>>(14)?.map(GameLoop),
                first_upgrade: row.get::<_, Option<u32>>(15)?.map(GameLoop),
                second_level_upgrade: row.get::<_, Option<u32>>(16)?.map(GameLoop),
            },
            checkpoints: Vec::new(),
            minutes: Vec::new(),
        })
    } else {
        None
    };
    Ok(GameSummary {
        id: row.get(0)?,
        kind: GameKind::parse(&row.get::<_, String>(1)?),
        map: row.get(2)?,
        ended_at_unix: row.get(3)?,
        duration: GameLoop(row.get(4)?),
        game_build: row.get(5)?,
        owner_race: race.as_deref().map(Race::from_replay_name),
        owner_result: result.as_deref().map(GameResult::from_replay_name),
        matchup: row.get(8)?,
        owner_metrics,
        tags: Vec::new(),
        opponent_names: Vec::new(),
        owner_mmr: row.get(17)?,
    })
}

/// A tag with its player's id and team.
type PlayerTag = (u8, u8, OpeningTag);

/// Reads `tag, at_loop, detail` starting at `first_column`.
fn tag_from_row(row: &rusqlite::Row<'_>, first_column: usize) -> rusqlite::Result<OpeningTag> {
    Ok(OpeningTag {
        name: row.get(first_column)?,
        at: GameLoop(row.get(first_column + 1)?),
        detail: row.get(first_column + 2)?,
    })
}

/// A reference game's tags from one player's view: theirs and their opponents'.
fn tags_seen_by(game_tags: &[PlayerTag], player_id: u8, team: u8) -> Vec<SummaryTag> {
    game_tags
        .iter()
        .filter(|(tag_player, tag_team, _)| *tag_player == player_id || *tag_team != team)
        .map(|(tag_player, _, tag)| SummaryTag {
            is_own: *tag_player == player_id,
            tag: tag.clone(),
        })
        .collect()
}

/// Paths are stored as text; non-UTF-8 parts are replaced, which only matters for display.
fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests;
