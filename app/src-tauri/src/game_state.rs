//! The game page's game state: what each player had at any moment, read off in the page as the
//! user scrubs (`sc2_analysis::state_entries`).

use crate::detail::chart_snapshots;
use sc2_analysis::{
    StateEntry, StateKind, cap_steps, readable_name, start_evidence, state_entries, supply_count,
};
use sc2_model::{GameLoop, Player, Replay};
use serde::Serialize;

/// The usable supply cap; providers beyond it add nothing.
const MAX_SUPPLY: i32 = 200;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerStateView {
    pub player_id: u8,
    pub name: String,
    pub race: &'static str,
    /// On the shown player's team (the shown player included).
    pub is_shown_team: bool,
    pub entries: Vec<StateEntryView>,
    /// Supply used from each time on, as `[seconds, supply]` steps in time order.
    pub supply: Vec<(f64, u32)>,
    /// The supply cap from each time on, as `[seconds, cap]` steps in time order.
    pub cap: Vec<(f64, i32)>,
    /// Unspent resources at each stats snapshot (~7 s apart).
    pub bank: Vec<BankView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateEntryView {
    /// As the game shows it: "Siege Tank", "Warp Gate", "Charge".
    pub name: String,
    /// "worker", "unit", "structure" or "upgrade".
    pub kind: &'static str,
    pub started_seconds: f64,
    /// Null if it never finished.
    pub finished_seconds: Option<f64>,
    /// Null if it lasted to the end.
    pub ended_seconds: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BankView {
    pub seconds: f64,
    pub minerals: i32,
    pub vespene: i32,
}

/// Every player's state, the shown player's team first, then the others by team.
pub fn game_state(replay: &Replay, shown: &Player) -> Vec<PlayerStateView> {
    let mut players: Vec<&Player> = replay.players.iter().collect();
    players.sort_by_key(|player| (player.team != shown.team, player.team, player.player_id));
    players
        .into_iter()
        .map(|player| player_state(replay, player, player.team == shown.team))
        .collect()
}

fn player_state(replay: &Replay, player: &Player, is_shown_team: bool) -> PlayerStateView {
    let evidence = start_evidence(replay, player.player_id);
    let entries = state_entries(
        &replay.units,
        replay.build_of(player.player_id),
        player.player_id,
        &evidence,
    );
    PlayerStateView {
        player_id: player.player_id,
        name: player.name.clone(),
        race: player.race.name(),
        is_shown_team,
        entries: entries.iter().map(entry_view).collect(),
        supply: supply_count(&replay.units, player.player_id, &evidence)
            .steps()
            .map(|(at, used)| (at.as_seconds(), used))
            .collect(),
        cap: cap_steps(&replay.units, player.player_id)
            .into_iter()
            .map(|(at, cap)| (at.as_seconds(), cap.min(MAX_SUPPLY)))
            .collect(),
        bank: chart_snapshots(&replay.stats, player.player_id)
            .into_iter()
            .map(|snapshot| BankView {
                seconds: snapshot.at.as_seconds(),
                minerals: snapshot.minerals,
                vespene: snapshot.vespene,
            })
            .collect(),
    }
}

fn entry_view(entry: &StateEntry) -> StateEntryView {
    StateEntryView {
        name: readable_name(&entry.name),
        kind: match entry.kind {
            StateKind::Worker => "worker",
            StateKind::Unit => "unit",
            StateKind::Structure => "structure",
            StateKind::Upgrade => "upgrade",
        },
        started_seconds: entry.started.as_seconds(),
        finished_seconds: entry.finished.map(GameLoop::as_seconds),
        ended_seconds: entry.ended.map(GameLoop::as_seconds),
    }
}
