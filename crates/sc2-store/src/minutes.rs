//! Per-minute figures of each player (`player_minutes`), from which the app works out any
//! time range's values.

use crate::{REFERENCE_SOURCE, StoreResult};
use rusqlite::{Connection, Transaction, params};
use sc2_analysis::{ChronoMinute, IdleMinute, InjectMinute, MinuteStats};
use sc2_model::ToonHandle;
use std::collections::HashMap;

const MINUTE_COLUMNS: &str = "m.supply_blocked_seconds, m.supply_blocks, m.workers, m.snapshots,
    m.unspent_total, m.income_total, m.chrono_casts, m.chrono_available, m.chrono_wasted,
    m.probe_idle_seconds, m.probe_possible_seconds, m.injects, m.inject_seconds,
    m.inject_possible_seconds, m.larva_idle_seconds, m.larva_possible_seconds, m.actions, m.army_lost,
    m.army_killed";

pub(crate) fn insert(
    transaction: &Transaction<'_>,
    game_id: i64,
    player_id: u8,
    minutes: &[MinuteStats],
) -> StoreResult<()> {
    let mut statement = transaction.prepare(
        "INSERT INTO player_minutes (game_id, player_id, minute, supply_blocked_seconds, supply_blocks,
             workers, snapshots, unspent_total, income_total, chrono_casts, chrono_available, chrono_wasted,
             probe_idle_seconds, probe_possible_seconds, injects, inject_seconds, inject_possible_seconds,
             larva_idle_seconds, larva_possible_seconds, actions, army_lost, army_killed)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19,
                 ?20, ?21, ?22)",
    )?;
    for (index, minute) in minutes.iter().enumerate() {
        let chrono = minute.chrono.as_ref();
        let probes = minute.probes.as_ref();
        let inject = minute.inject.as_ref();
        let larvae = minute.larvae.as_ref();
        statement.execute(params![
            game_id,
            player_id,
            index as u32,
            minute.supply_blocked_seconds,
            minute.supply_blocks,
            minute.workers,
            minute.snapshots,
            minute.unspent_total,
            minute.income_total,
            chrono.map(|usage| usage.casts),
            chrono.map(|usage| usage.available),
            chrono.map(|usage| usage.wasted),
            probes.map(|usage| usage.idle_seconds),
            probes.map(|usage| usage.possible_seconds),
            inject.map(|usage| usage.injects),
            inject.map(|usage| usage.injected_seconds),
            inject.map(|usage| usage.possible_seconds),
            larvae.map(|usage| usage.idle_seconds),
            larvae.map(|usage| usage.possible_seconds),
            minute.actions,
            minute.army_lost,
            minute.army_killed,
        ])?;
    }
    Ok(())
}

/// The owner's minutes in every game they played, by game id.
pub(crate) fn owner_minutes(
    connection: &Connection,
    owner: ToonHandle,
) -> StoreResult<HashMap<i64, Vec<MinuteStats>>> {
    let mut statement = connection.prepare(&format!(
        "SELECT m.game_id, {MINUTE_COLUMNS}
         FROM player_minutes m
         JOIN players p ON p.game_id = m.game_id AND p.player_id = m.player_id
         WHERE p.toon = ?1
         ORDER BY m.game_id, m.minute"
    ))?;
    let rows = statement.query_map([owner.to_string()], |row| {
        Ok((row.get::<_, i64>(0)?, minute_from_row(row, 1)?))
    })?;
    let mut by_game: HashMap<i64, Vec<MinuteStats>> = HashMap::new();
    for row in rows {
        let (game_id, minute) = row?;
        by_game.entry(game_id).or_default().push(minute);
    }
    Ok(by_game)
}

/// Every reference game player's minutes, by game and player id.
pub(crate) fn reference_minutes(
    connection: &Connection,
) -> StoreResult<HashMap<(i64, u8), Vec<MinuteStats>>> {
    let mut statement = connection.prepare(&format!(
        "SELECT m.game_id, m.player_id, {MINUTE_COLUMNS}
         FROM player_minutes m JOIN games g ON g.id = m.game_id
         WHERE g.source = ?1
         ORDER BY m.game_id, m.player_id, m.minute"
    ))?;
    let rows = statement.query_map([REFERENCE_SOURCE], |row| {
        Ok((
            (row.get::<_, i64>(0)?, row.get::<_, u8>(1)?),
            minute_from_row(row, 2)?,
        ))
    })?;
    let mut by_player: HashMap<(i64, u8), Vec<MinuteStats>> = HashMap::new();
    for row in rows {
        let (key, minute) = row?;
        by_player.entry(key).or_default().push(minute);
    }
    Ok(by_player)
}

/// Reads `MINUTE_COLUMNS` starting at `first`.
fn minute_from_row(row: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<MinuteStats> {
    let column = |offset: usize| first + offset;
    let chrono = match (
        row.get(column(6))?,
        row.get(column(7))?,
        row.get(column(8))?,
    ) {
        (Some(casts), Some(available), Some(wasted)) => Some(ChronoMinute {
            casts,
            available,
            wasted,
        }),
        _ => None,
    };
    let inject = match (
        row.get(column(11))?,
        row.get(column(12))?,
        row.get(column(13))?,
    ) {
        (Some(injects), Some(injected_seconds), Some(possible_seconds)) => Some(InjectMinute {
            injects,
            injected_seconds,
            possible_seconds,
        }),
        _ => None,
    };
    Ok(MinuteStats {
        supply_blocked_seconds: row.get(column(0))?,
        supply_blocks: row.get(column(1))?,
        workers: row.get(column(2))?,
        snapshots: row.get(column(3))?,
        unspent_total: row.get(column(4))?,
        income_total: row.get(column(5))?,
        chrono,
        probes: idle_from_row(row, column(9))?,
        inject,
        larvae: idle_from_row(row, column(14))?,
        actions: row.get(column(16))?,
        army_lost: row.get(column(17))?,
        army_killed: row.get(column(18))?,
    })
}

fn idle_from_row(row: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<Option<IdleMinute>> {
    Ok(match (row.get(first)?, row.get(first + 1)?) {
        (Some(idle_seconds), Some(possible_seconds)) => Some(IdleMinute {
            idle_seconds,
            possible_seconds,
        }),
        _ => None,
    })
}
