//! The game page's win chance: the shown player's chance to win at each snapshot of a 1v1, and
//! the swings where it moved most, with the fight that moved it when there was one.

use sc2_analysis::Fight;
use sc2_analysis::win_model::{Swing, WinModel, swings};
use sc2_model::{Player, Replay};
use serde::Serialize;

/// A fight that ended this soon before a swing started can still be what moved it: the
/// snapshots are ~7 s apart.
const FIGHT_SLACK_SECONDS: f64 = 10.0;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WinChanceView {
    pub seconds: Vec<f64>,
    /// 0–1, the shown player's.
    pub chance: Vec<f64>,
    pub swings: Vec<SwingRow>,
    /// Refitted to the owner's library rather than the built-in model.
    pub is_custom_model: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwingRow {
    pub from_seconds: f64,
    pub to_seconds: f64,
    /// The change in the shown player's chance, e.g. −0.3.
    pub change: f64,
    /// Into the game page's fights, when one overlaps the swing.
    pub fight_index: Option<usize>,
}

/// `None` outside 1v1s.
pub fn win_chance_view(
    replay: &Replay,
    player: &Player,
    fights: &[Fight],
    model: &WinModel,
    is_custom_model: bool,
) -> Option<WinChanceView> {
    let chances = model.win_chances(replay, player.player_id);
    if chances.is_empty() {
        return None;
    }
    Some(WinChanceView {
        swings: swings(&chances)
            .iter()
            .map(|swing| swing_row(swing, fights))
            .collect(),
        seconds: chances.iter().map(|(at, _)| at.as_seconds()).collect(),
        chance: chances.iter().map(|(_, chance)| *chance).collect(),
        is_custom_model,
    })
}

fn swing_row(swing: &Swing, fights: &[Fight]) -> SwingRow {
    let from = swing.from.as_seconds() - FIGHT_SLACK_SECONDS;
    let to = swing.to.as_seconds();
    SwingRow {
        from_seconds: swing.from.as_seconds(),
        to_seconds: to,
        change: swing.change,
        fight_index: fights
            .iter()
            .position(|fight| fight.end.as_seconds() >= from && fight.start.as_seconds() <= to),
    }
}
