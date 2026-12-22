//! Everyone the owners have played against, with their history and the owners' notes.
//! Notes and labels are keyed by account, not game, so re-importing games keeps them.

use crate::summaries::tag_from_row;
use crate::{MIN_GAME_DURATION, OWN_SOURCE, Store, StoreResult, toon_from_row};
use rusqlite::params;
use sc2_analysis::OpeningTag;
use sc2_model::{GameLoop, GameResult, Race, ToonHandle};
use std::collections::HashMap;

/// How many of an opponent's most frequent opening tags a summary keeps.
const COMMON_TAG_COUNT: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub struct OpponentSummary {
    pub toon: ToonHandle,
    /// The name and clan tag in their latest game.
    pub name: String,
    pub clan_tag: Option<String>,
    /// Earlier names, newest first.
    pub other_names: Vec<String>,
    /// Races they played, most recent first.
    pub races: Vec<Race>,
    pub games: u32,
    /// The owners' wins and losses against them.
    pub wins: u32,
    pub losses: u32,
    pub last_played_unix: i64,
    /// Their matchmaking rating going into the latest 1v1 against an owner that recorded one.
    pub mmr: Option<u32>,
    /// Their most frequent opening tags with how many games had each, most frequent first.
    pub common_tags: Vec<(String, u32)>,
    /// Empty when there is no note.
    pub note: String,
    pub labels: Vec<String>,
}

/// One game against an opponent, from the owner's side.
#[derive(Debug, Clone, PartialEq)]
pub struct OpponentGame {
    pub game_id: i64,
    pub ended_at_unix: i64,
    pub map: String,
    pub duration: GameLoop,
    /// The opponent's name and race in that game.
    pub name: String,
    pub race: Race,
    pub owner_result: GameResult,
    /// The owner's matchup, e.g. PvZ.
    pub matchup: String,
    /// The opponent's opening tags, by time.
    pub tags: Vec<OpeningTag>,
}

/// Which games count towards opponents, following the app's game-mode setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameModes {
    OneVsOneOnly,
    WithTeamGames,
}

/// From the owners' played games (`o` the owner, `g` the game): every human on the other
/// team as `p`. Shared by the queries below, which bind ?1 = own source, ?2 = minimum length,
/// ?3 = whether team games count. A 1v1 matchup is one race letter a side, e.g. "PvZ".
const OPPONENT_JOINS: &str = "
    FROM games g
    JOIN players o ON o.game_id = g.id AND o.toon = g.owner_toon
    JOIN players p ON p.game_id = g.id AND p.team <> o.team AND p.is_human = 1";
const OPPONENT_FILTER: &str = "WHERE g.source = ?1 AND g.kind = 'played' AND g.duration_loops >= ?2
       AND (?3 OR o.matchup LIKE '_v_')";

impl GameModes {
    fn includes_team_games(self) -> bool {
        self == Self::WithTeamGames
    }
}

impl Store {
    /// Everyone the owners played against, most recently played first.
    pub fn opponents(&self, modes: GameModes) -> StoreResult<Vec<OpponentSummary>> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT p.toon, p.name, p.clan_tag, p.race, o.result, g.ended_at_unix,
                    CASE WHEN o.matchup LIKE '_v_' THEN p.mmr END
             {OPPONENT_JOINS} {OPPONENT_FILTER}
             ORDER BY g.ended_at_unix DESC"
        ))?;
        let rows = statement.query_map(
            params![OWN_SOURCE, MIN_GAME_DURATION.0, modes.includes_team_games()],
            |row| {
                Ok(GameRow {
                    toon: toon_from_row(row, 0)?,
                    name: row.get(1)?,
                    clan_tag: row.get(2)?,
                    race: Race::from_replay_name(&row.get::<_, String>(3)?),
                    owner_result: GameResult::from_replay_name(&row.get::<_, String>(4)?),
                    ended_at_unix: row.get(5)?,
                    mmr: row.get(6)?,
                })
            },
        )?;
        let mut opponents: Vec<OpponentSummary> = Vec::new();
        let mut index_of: HashMap<ToonHandle, usize> = HashMap::new();
        for row in rows {
            let row = row?;
            match index_of.get(&row.toon) {
                Some(&index) => add_game(&mut opponents[index], &row),
                None => {
                    index_of.insert(row.toon, opponents.len());
                    opponents.push(first_game(row));
                }
            }
        }
        self.add_common_tags(&mut opponents, &index_of, modes)?;
        self.add_notes_and_labels(&mut opponents, &index_of)?;
        Ok(opponents)
    }

    /// Opponents who have used `name` (any case), in the given regions. A clan tag in front,
    /// as `<Clan>Name` or `[Clan] Name`, is ignored. Several players can share a name.
    pub fn opponents_named(
        &self,
        name: &str,
        regions: &[u8],
        modes: GameModes,
    ) -> StoreResult<Vec<OpponentSummary>> {
        let wanted = bare_name(name).to_lowercase();
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let mut opponents = self.opponents(modes)?;
        opponents.retain(|opponent| {
            regions.contains(&opponent.toon.region)
                && std::iter::once(&opponent.name)
                    .chain(&opponent.other_names)
                    .any(|used| used.to_lowercase() == wanted)
        });
        Ok(opponents)
    }

    /// The owners' games against one opponent, newest first.
    pub fn opponent_games(
        &self,
        toon: ToonHandle,
        modes: GameModes,
    ) -> StoreResult<Vec<OpponentGame>> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT g.id, g.ended_at_unix, g.map, g.duration_loops, p.name, p.race, o.result, o.matchup,
                    p.player_id
             {OPPONENT_JOINS} {OPPONENT_FILTER} AND p.toon = ?4
             ORDER BY g.ended_at_unix DESC"
        ))?;
        let rows = statement.query_map(
            params![
                OWN_SOURCE,
                MIN_GAME_DURATION.0,
                modes.includes_team_games(),
                toon.to_string()
            ],
            |row| {
                let game = OpponentGame {
                    game_id: row.get(0)?,
                    ended_at_unix: row.get(1)?,
                    map: row.get(2)?,
                    duration: GameLoop(row.get(3)?),
                    name: row.get(4)?,
                    race: Race::from_replay_name(&row.get::<_, String>(5)?),
                    owner_result: GameResult::from_replay_name(&row.get::<_, String>(6)?),
                    matchup: row.get(7)?,
                    tags: Vec::new(),
                };
                Ok((game, row.get::<_, u8>(8)?))
            },
        )?;
        let mut games = Vec::new();
        for row in rows {
            let (mut game, player_id) = row?;
            game.tags = self.player_tags(game.game_id, player_id)?;
            games.push(game);
        }
        Ok(games)
    }

    /// Replaces the note; an empty (or blank) note removes it.
    pub fn set_opponent_note(
        &self,
        toon: ToonHandle,
        note: &str,
        now_unix: i64,
    ) -> StoreResult<()> {
        let note = note.trim();
        if note.is_empty() {
            self.connection.execute(
                "DELETE FROM opponent_notes WHERE toon = ?1",
                [toon.to_string()],
            )?;
            return Ok(());
        }
        self.connection.execute(
            "INSERT INTO opponent_notes (toon, note, updated_unix) VALUES (?1, ?2, ?3)
             ON CONFLICT (toon) DO UPDATE SET note = excluded.note, updated_unix = excluded.updated_unix",
            params![toon.to_string(), note, now_unix],
        )?;
        Ok(())
    }

    /// Replaces the labels; blank ones and repeats (ignoring case) are dropped.
    pub fn set_opponent_labels(&mut self, toon: ToonHandle, labels: &[String]) -> StoreResult<()> {
        let mut kept: Vec<&str> = Vec::new();
        for label in labels.iter().map(|label| label.trim()) {
            if !label.is_empty() && !kept.iter().any(|seen| seen.eq_ignore_ascii_case(label)) {
                kept.push(label);
            }
        }
        let transaction = self.connection.transaction()?;
        transaction.execute(
            "DELETE FROM opponent_labels WHERE toon = ?1",
            [toon.to_string()],
        )?;
        for label in kept {
            transaction.execute(
                "INSERT INTO opponent_labels (toon, label) VALUES (?1, ?2)",
                params![toon.to_string(), label],
            )?;
        }
        transaction.commit()
    }

    /// Every label given to anyone, for suggestions, alphabetically.
    pub fn opponent_labels_in_use(&self) -> StoreResult<Vec<String>> {
        let mut statement = self
            .connection
            .prepare("SELECT DISTINCT label FROM opponent_labels ORDER BY label COLLATE NOCASE")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        rows.collect()
    }

    fn player_tags(&self, game_id: i64, player_id: u8) -> StoreResult<Vec<OpeningTag>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT tag, at_loop, detail FROM player_tags
             WHERE game_id = ?1 AND player_id = ?2 ORDER BY at_loop",
        )?;
        let rows = statement.query_map(params![game_id, player_id], |row| tag_from_row(row, 0))?;
        rows.collect()
    }

    fn add_common_tags(
        &self,
        opponents: &mut [OpponentSummary],
        index_of: &HashMap<ToonHandle, usize>,
        modes: GameModes,
    ) -> StoreResult<()> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT p.toon, t.tag, count(*)
             {OPPONENT_JOINS}
             JOIN player_tags t ON t.game_id = p.game_id AND t.player_id = p.player_id
             {OPPONENT_FILTER}
             GROUP BY p.toon, t.tag
             ORDER BY count(*) DESC, t.tag"
        ))?;
        let rows = statement.query_map(
            params![OWN_SOURCE, MIN_GAME_DURATION.0, modes.includes_team_games()],
            |row| {
                Ok((
                    toon_from_row(row, 0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, u32>(2)?,
                ))
            },
        )?;
        for row in rows {
            let (toon, tag, count) = row?;
            let Some(&index) = index_of.get(&toon) else {
                continue;
            };
            let tags = &mut opponents[index].common_tags;
            if tags.len() < COMMON_TAG_COUNT {
                tags.push((tag, count));
            }
        }
        Ok(())
    }

    fn add_notes_and_labels(
        &self,
        opponents: &mut [OpponentSummary],
        index_of: &HashMap<ToonHandle, usize>,
    ) -> StoreResult<()> {
        let mut notes = self
            .connection
            .prepare("SELECT toon, note FROM opponent_notes")?;
        for row in notes.query_map([], |row| {
            Ok((toon_from_row(row, 0)?, row.get::<_, String>(1)?))
        })? {
            let (toon, note) = row?;
            if let Some(&index) = index_of.get(&toon) {
                opponents[index].note = note;
            }
        }
        let mut labels = self
            .connection
            .prepare("SELECT toon, label FROM opponent_labels ORDER BY label COLLATE NOCASE")?;
        for row in labels.query_map([], |row| {
            Ok((toon_from_row(row, 0)?, row.get::<_, String>(1)?))
        })? {
            let (toon, label) = row?;
            if let Some(&index) = index_of.get(&toon) {
                opponents[index].labels.push(label);
            }
        }
        Ok(())
    }
}

struct GameRow {
    toon: ToonHandle,
    name: String,
    clan_tag: Option<String>,
    race: Race,
    owner_result: GameResult,
    ended_at_unix: i64,
    /// Only in 1v1s: team games carry no team rating.
    mmr: Option<u32>,
}

/// Rows come newest first, so the first one holds the latest name and clan tag.
fn first_game(row: GameRow) -> OpponentSummary {
    let mut opponent = OpponentSummary {
        toon: row.toon,
        name: row.name.clone(),
        clan_tag: row.clan_tag.clone(),
        other_names: Vec::new(),
        races: Vec::new(),
        games: 0,
        wins: 0,
        losses: 0,
        last_played_unix: row.ended_at_unix,
        mmr: None,
        common_tags: Vec::new(),
        note: String::new(),
        labels: Vec::new(),
    };
    add_game(&mut opponent, &row);
    opponent
}

fn add_game(opponent: &mut OpponentSummary, row: &GameRow) {
    opponent.games += 1;
    match row.owner_result {
        GameResult::Win => opponent.wins += 1,
        GameResult::Loss => opponent.losses += 1,
        _ => {}
    }
    if row.name != opponent.name && !opponent.other_names.contains(&row.name) {
        opponent.other_names.push(row.name.clone());
    }
    if !opponent.races.contains(&row.race) {
        opponent.races.push(row.race);
    }
    // Rows come newest first, so the first rating found is the latest.
    opponent.mmr = opponent.mmr.or(row.mmr);
}

/// The name without a leading clan tag in `<Clan>` or `[Clan]` form.
fn bare_name(name: &str) -> &str {
    let name = name.trim();
    for (open, close) in [('<', '>'), ('[', ']')] {
        if let Some(rest) = name.strip_prefix(open)
            && let Some((_, after)) = rest.split_once(close)
        {
            return after.trim();
        }
    }
    name
}
