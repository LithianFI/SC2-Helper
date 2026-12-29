//! Saving an imported game: its rows, its players' analyses and the file it came from.

use crate::{
    FileStamp, GameSource, NewGame, REFERENCE_SOURCE, Store, StoreResult, minutes, opening_builds,
    path_text,
};
use rusqlite::{OptionalExtension, Transaction, params};
use sc2_analysis::PlayerAnalysis;
use sc2_model::Replay;

impl Store {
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
        "INSERT INTO player_metrics (game_id, player_id, second_base_loop, third_base_loop, fourth_base_loop,
                                     first_gas_loop, cybernetics_core_loop, first_fight_loop,
                                     first_upgrade_loop, second_level_upgrade_loop)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            game_id,
            analysis.player_id,
            timings.second_base.map(|at| at.0),
            timings.third_base.map(|at| at.0),
            timings.fourth_base.map(|at| at.0),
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
