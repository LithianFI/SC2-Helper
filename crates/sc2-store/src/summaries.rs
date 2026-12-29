//! Game summaries for the lists and trends: own games and reference (pro) games, with their
//! players' tags, checkpoints and opponents.

/// What [`game_summary_from_row`] reads, from `games g`, `players p` and `player_metrics m`.
use crate::{
    GameKind, GameSummary, MIN_GAME_DURATION, PlayerMetrics, REFERENCE_SOURCE, ReferenceGame,
    ReferencePlayer, Store, StoreResult, SummaryTag, minutes,
};
use rusqlite::params;
use sc2_analysis::{Checkpoint, KeyTimings, OpeningTag};
use sc2_model::{GameLoop, GameResult, Race, ToonHandle};
use std::collections::HashMap;

const GAME_SUMMARY_COLUMNS: &str =
    "g.id, g.kind, g.map, g.ended_at_unix, g.duration_loops, g.game_build,
    p.race, p.result, p.matchup,
    m.game_id IS NOT NULL,
    m.second_base_loop, m.third_base_loop, m.first_gas_loop, m.cybernetics_core_loop,
    m.first_fight_loop, m.first_upgrade_loop, m.second_level_upgrade_loop, m.fourth_base_loop,
    CASE WHEN (SELECT COUNT(*) FROM players o WHERE o.game_id = g.id) = 2 THEN p.mmr END";

/// Columns selected after these start at this index.
const GAME_SUMMARY_COLUMN_COUNT: usize = 19;

/// A tag with its player's id and team.
type PlayerTag = (u8, u8, OpeningTag);

impl Store {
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
}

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
                fourth_base: row.get::<_, Option<u32>>(17)?.map(GameLoop),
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
        owner_mmr: row.get(18)?,
    })
}

/// Reads `tag, at_loop, detail` starting at `first_column`.
pub(crate) fn tag_from_row(
    row: &rusqlite::Row<'_>,
    first_column: usize,
) -> rusqlite::Result<OpeningTag> {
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
