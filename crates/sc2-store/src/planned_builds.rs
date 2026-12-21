//! Which build a game was played with: the one picked for it on its page, else the one
//! that ran in live mode, matched to the replay by matchup, length and end time.

use crate::{Store, StoreResult};
use rusqlite::{OptionalExtension, params};
use sc2_model::GameLoop;

/// The replay is saved some time after live mode sees the result (score screen, leaving).
const MAX_END_GAP_SECONDS: i64 = 600;
/// Live mode polls once a second and sees the clock when the result is in; a replay ends
/// within a few seconds of that.
const MAX_LENGTH_GAP_SECONDS: f64 = 5.0;

/// A live game that ran with a build loaded.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveBuild {
    /// Wall-clock time live mode saw the game end.
    pub ended_at_unix: i64,
    /// The game clock then.
    pub duration_seconds: f64,
    pub matchup: String,
    /// The build's id, its path under the builds folder.
    pub build_id: String,
}

/// Where a game's planned build comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannedBuild {
    /// Picked on the game's page.
    Picked(String),
    /// "None" picked on the game's page: checked against no build.
    NoPlan,
    /// Ran in live mode during the game.
    Live(String),
    /// Neither is known.
    Unknown,
}

impl Store {
    pub fn record_live_build(&self, build: &LiveBuild) -> StoreResult<()> {
        self.connection.execute(
            "INSERT INTO live_builds (ended_at_unix, duration_seconds, matchup, build_id)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                build.ended_at_unix,
                build.duration_seconds,
                build.matchup,
                build.build_id
            ],
        )?;
        Ok(())
    }

    /// Remembers the build picked for a game, `None` for no plan; fails if the game is unknown.
    pub fn pick_game_build(&self, game_id: i64, build_id: Option<&str>) -> StoreResult<()> {
        let changed = self.connection.execute(
            "INSERT INTO game_builds (game_key, build_id)
             SELECT game_key, ?2 FROM games WHERE id = ?1
             ON CONFLICT (game_key) DO UPDATE SET build_id = excluded.build_id",
            params![game_id, build_id],
        )?;
        if changed == 0 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok(())
    }

    /// `matchup` is the game's from the shown player's side, e.g. "PvZ".
    pub fn planned_build(&self, game_id: i64, matchup: &str) -> StoreResult<PlannedBuild> {
        let game: Option<(String, i64, u32)> = self
            .connection
            .query_row(
                "SELECT game_key, ended_at_unix, duration_loops FROM games WHERE id = ?1",
                [game_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        let Some((game_key, ended_at_unix, duration_loops)) = game else {
            return Ok(PlannedBuild::Unknown);
        };
        if let Some(picked) = self.picked_build(&game_key)? {
            return Ok(picked.map_or(PlannedBuild::NoPlan, PlannedBuild::Picked));
        }
        let duration_seconds = GameLoop(duration_loops).as_seconds();
        Ok(self
            .live_build_near(matchup, ended_at_unix, duration_seconds)?
            .map_or(PlannedBuild::Unknown, PlannedBuild::Live))
    }

    /// `Some(None)` when "None" was picked.
    fn picked_build(&self, game_key: &str) -> StoreResult<Option<Option<String>>> {
        self.connection
            .query_row(
                "SELECT build_id FROM game_builds WHERE game_key = ?1",
                [game_key],
                |row| row.get(0),
            )
            .optional()
    }

    /// The live record closest in time to the game's end with the same matchup and length.
    /// A record against a Random opponent ("PvR") matches whatever race they turned out to
    /// be: the Client API never reveals it.
    fn live_build_near(
        &self,
        matchup: &str,
        ended_at_unix: i64,
        duration_seconds: f64,
    ) -> StoreResult<Option<String>> {
        self.connection
            .query_row(
                "SELECT build_id FROM live_builds
                 WHERE matchup IN (?1, ?6)
                   AND ended_at_unix BETWEEN ?2 - ?4 AND ?2 + ?4
                   AND abs(duration_seconds - ?3) <= ?5
                 ORDER BY abs(ended_at_unix - ?2)
                 LIMIT 1",
                params![
                    matchup,
                    ended_at_unix,
                    duration_seconds,
                    MAX_END_GAP_SECONDS,
                    MAX_LENGTH_GAP_SECONDS,
                    versus_random(matchup)
                ],
                |row| row.get(0),
            )
            .optional()
    }
}

/// "PvZ" → "PvR": the same player's side against a Random opponent.
fn versus_random(matchup: &str) -> String {
    let own = matchup.split_once('v').map_or(matchup, |(own, _)| own);
    format!("{own}vR")
}
