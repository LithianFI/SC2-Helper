//! SQLite storage for imported games and their metrics. Holds summaries only;
//! timelines are re-read from the replay file when needed (~10 ms).

mod minutes;
mod opening_builds;
mod opponents;
mod planned_builds;
mod recordings;
mod save;
mod schema;
mod summaries;

use rusqlite::{Connection, OptionalExtension};
use sc2_analysis::{Checkpoint, KeyTimings, MinuteStats, OpeningTag, PlayerAnalysis};
use sc2_model::{GameLoop, GameResult, Race, Replay, ToonHandle};
use std::path::{Path, PathBuf};

pub use opening_builds::{OpeningGame, OpeningQuery};
pub use opponents::{GameModes, OpponentGame, OpponentSummary};
pub use planned_builds::{BuildGame, LiveBuild, PlannedBuild};
pub use recordings::Recording;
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

pub(crate) const OWN_SOURCE: &str = "own";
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

    /// The players with an opening and their opening builds, newest game first: the owner in
    /// their own games, or every player of the reference games.
    pub fn opening_games(&self, query: &OpeningQuery<'_>) -> StoreResult<Vec<OpeningGame>> {
        opening_builds::opening_games(&self.connection, query)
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

/// Paths are stored as text; non-UTF-8 parts are replaced, which only matters for display.
fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests;
