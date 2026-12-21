//! Each player's opening build (`player_build_items`): what they started in the first minutes,
//! so one opening's games can be timed against each other without re-reading every replay.

use crate::{GameSource, MIN_GAME_DURATION, StoreResult};
use rusqlite::{Connection, Transaction, params};
use sc2_analysis::{StartedItem, known_name};
use sc2_model::{GameLoop, GameResult};
use std::collections::HashMap;

/// One player's game with the opening asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct OpeningGame {
    pub game_id: i64,
    pub player_id: u8,
    pub name: String,
    /// The first player on another team.
    pub opponent: Option<String>,
    pub map: String,
    pub ended_at_unix: i64,
    pub result: GameResult,
    /// By start time.
    pub items: Vec<StartedItem>,
}

/// Which games of an opening to list.
#[derive(Debug, Clone, Copy)]
pub struct OpeningQuery<'a> {
    /// The owner's own games (their player only), or every player of the reference games.
    pub source: GameSource,
    /// From the player's view, e.g. PvZ.
    pub matchup: &'a str,
    /// An opening tag the player has.
    pub tag: &'a str,
    pub map: Option<&'a str>,
    /// An opening tag a player on another team has.
    pub opponent_tag: Option<&'a str>,
    /// Games at least this long; never below [`MIN_GAME_DURATION`].
    pub min_duration: Option<GameLoop>,
    /// The player's name, without clan tag.
    pub player_name: Option<&'a str>,
    /// Games that ended at or after this time.
    pub since_unix: Option<i64>,
    pub requires_win: bool,
}

pub(crate) fn insert(
    transaction: &Transaction<'_>,
    game_id: i64,
    player_id: u8,
    items: &[StartedItem],
) -> StoreResult<()> {
    let mut statement = transaction.prepare(
        "INSERT INTO player_build_items (game_id, player_id, position, name, start_seconds, is_estimated,
                                         is_research, supply)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?;
    for (position, item) in items.iter().enumerate() {
        statement.execute(params![
            game_id,
            player_id,
            position as u32,
            item.name,
            item.start_seconds,
            item.is_estimated,
            item.is_research,
            item.supply,
        ])?;
    }
    Ok(())
}

/// The players with the opening and the query's other conditions, newest game first. Games against
/// the AI and games shorter than [`MIN_GAME_DURATION`] are left out, as in the lists.
pub(crate) fn opening_games(
    connection: &Connection,
    query: &OpeningQuery<'_>,
) -> StoreResult<Vec<OpeningGame>> {
    // Reference games have an empty owner, which also lets every player of them through.
    let mut statement = connection.prepare(
        "SELECT p.game_id, p.player_id, p.name,
                (SELECT o.name FROM players o
                 WHERE o.game_id = p.game_id AND o.team <> p.team ORDER BY o.player_id LIMIT 1),
                g.map, g.ended_at_unix, p.result,
                i.name, i.start_seconds, i.is_estimated, i.is_research, i.supply
         FROM players p
         JOIN games g ON g.id = p.game_id
         LEFT JOIN player_build_items i ON i.game_id = p.game_id AND i.player_id = p.player_id
         WHERE g.source = ?1 AND g.owner_toon = ?2 AND (?2 = '' OR p.toon = ?2)
           AND g.kind <> 'vs_ai' AND g.duration_loops >= ?3 AND p.is_human
           AND p.matchup = ?4 AND (?5 IS NULL OR g.map = ?5)
           AND EXISTS (SELECT 1 FROM player_tags t
                       WHERE t.game_id = p.game_id AND t.player_id = p.player_id AND t.tag = ?6)
           AND (?7 IS NULL OR EXISTS (SELECT 1 FROM players o
                                      JOIN player_tags t ON t.game_id = o.game_id AND t.player_id = o.player_id
                                      WHERE o.game_id = p.game_id AND o.team <> p.team AND t.tag = ?7))
           AND (?8 IS NULL OR p.name = ?8) AND (?9 IS NULL OR g.ended_at_unix >= ?9)
           AND (?10 IS NULL OR p.result = ?10)
         ORDER BY g.ended_at_unix DESC, p.game_id, p.player_id, i.position",
    )?;
    let min_duration = query.min_duration.map_or(MIN_GAME_DURATION, |duration| {
        duration.max(MIN_GAME_DURATION)
    });
    let mut rows = statement.query(params![
        query.source.as_str(),
        query.source.owner_text(),
        min_duration.0,
        query.matchup,
        query.map,
        query.tag,
        query.opponent_tag,
        query.player_name,
        query.since_unix,
        query.requires_win.then(|| GameResult::Win.name()),
    ])?;
    let mut games: Vec<OpeningGame> = Vec::new();
    // Tens of thousands of rows carry a few dozen names, and matching a name is a scan.
    let mut known_names: HashMap<String, Option<&'static str>> = HashMap::new();
    while let Some(row) = rows.next()? {
        let game_id: i64 = row.get(0)?;
        let player_id: u8 = row.get(1)?;
        let is_same_player = games
            .last()
            .is_some_and(|game| game.game_id == game_id && game.player_id == player_id);
        if !is_same_player {
            games.push(OpeningGame {
                game_id,
                player_id,
                name: row.get(2)?,
                opponent: row.get(3)?,
                map: row.get(4)?,
                ended_at_unix: row.get(5)?,
                result: GameResult::from_replay_name(&row.get::<_, String>(6)?),
                items: Vec::new(),
            });
        }
        if let Some(item) = item_from_row(row, &mut known_names)? {
            games.last_mut().expect("pushed above").items.push(item);
        }
    }
    Ok(games)
}

/// `None` without an item (the player started nothing stored) or for a name this version no
/// longer knows.
fn item_from_row(
    row: &rusqlite::Row<'_>,
    known_names: &mut HashMap<String, Option<&'static str>>,
) -> StoreResult<Option<StartedItem>> {
    let Some(name) = row.get::<_, Option<String>>(7)? else {
        return Ok(None);
    };
    let known = *known_names
        .entry(name)
        .or_insert_with_key(|name| known_name(name));
    let Some(name) = known else {
        return Ok(None);
    };
    Ok(Some(StartedItem {
        name,
        start_seconds: row.get(8)?,
        is_estimated: row.get(9)?,
        is_research: row.get(10)?,
        supply: row.get(11)?,
    }))
}
