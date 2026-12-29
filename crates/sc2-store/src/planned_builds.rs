//! Which build a game was played with: the one picked for it on its page, else the one
//! that ran in live mode, matched to the replay by matchup, length and end time.

use crate::{MIN_GAME_DURATION, OWN_SOURCE, Store, StoreResult};
use rusqlite::{OptionalExtension, params};
use sc2_model::{GameLoop, GameResult};

/// The replay is saved some time after live mode sees the result (score screen, leaving).
pub(crate) const MAX_END_GAP_SECONDS: i64 = 600;
/// Live mode polls once a second and sees the clock when the result is in; a replay ends
/// within a few seconds of that.
pub(crate) const MAX_LENGTH_GAP_SECONDS: f64 = 5.0;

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

/// One of the owner's games played with a build, from the owner's side.
#[derive(Debug, Clone, PartialEq)]
pub struct BuildGame {
    pub game_id: i64,
    pub ended_at_unix: i64,
    pub map: String,
    pub duration: GameLoop,
    /// The owner's matchup, e.g. PvZ.
    pub matchup: String,
    pub owner_result: GameResult,
    /// The first human on another team, if any.
    pub opponent: Option<String>,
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

    /// The owner's games played with the build, newest first: picked for it on their page, or
    /// recorded live with it and not picked otherwise. The same rule as [`Store::planned_build`].
    pub fn build_games(&self, build_id: &str) -> StoreResult<Vec<BuildGame>> {
        // Candidates: picked for the build, or ended near a live record of it.
        let mut statement = self.connection.prepare(
            "SELECT g.id, g.ended_at_unix, g.map, g.duration_loops, p.matchup, p.result,
                    (SELECT o.name FROM players o
                     WHERE o.game_id = g.id AND o.team != p.team AND o.is_human = 1
                     ORDER BY o.player_id LIMIT 1)
             FROM games g
             JOIN players p ON p.game_id = g.id AND p.toon = g.owner_toon
             WHERE g.source = ?2 AND g.duration_loops >= ?3
               AND (g.game_key IN (SELECT game_key FROM game_builds WHERE build_id = ?1)
                    OR EXISTS (SELECT 1 FROM live_builds l
                               WHERE l.build_id = ?1
                                 AND l.ended_at_unix BETWEEN g.ended_at_unix - ?4
                                                         AND g.ended_at_unix + ?4))
             ORDER BY g.ended_at_unix DESC",
        )?;
        let rows = statement.query_map(
            params![
                build_id,
                OWN_SOURCE,
                MIN_GAME_DURATION.0,
                MAX_END_GAP_SECONDS
            ],
            |row| {
                Ok(BuildGame {
                    game_id: row.get(0)?,
                    ended_at_unix: row.get(1)?,
                    map: row.get(2)?,
                    duration: GameLoop(row.get(3)?),
                    matchup: row.get(4)?,
                    owner_result: GameResult::from_replay_name(&row.get::<_, String>(5)?),
                    opponent: row.get(6)?,
                })
            },
        )?;
        let mut games = Vec::new();
        for game in rows {
            let game = game?;
            let planned = self.planned_build(game.game_id, &game.matchup)?;
            if matches!(planned, PlannedBuild::Picked(id) | PlannedBuild::Live(id) if id == build_id)
            {
                games.push(game);
            }
        }
        Ok(games)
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
