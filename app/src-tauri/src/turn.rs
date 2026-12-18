//! The game page's and latest game card's "Decided": when a 1v1 turned for good, why, and both
//! sides' macro around it, from the shown player's side.

use sc2_analysis::{
    ArmySide, Fight, FightContext, MacroSide, TurnCause, readable_name, turning_point,
};
use sc2_model::{GameResult, Player, Replay};
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurningPointView {
    /// The last moment the lead was on the losing side.
    pub at_seconds: f64,
    /// Before the opening was over: the winner led from early on.
    pub is_early: bool,
    pub decided_seconds: f64,
    /// The shown player's lead in resources invested when it was decided; negative behind.
    pub lead: i32,
    /// Index into `army.fights`, when a fight decided it.
    pub fight_index: Option<usize>,
    /// The armies that met in that fight.
    pub fight: Option<FightContextView>,
    /// When no fight decided it: income and banks around it.
    pub economy: Option<TurnEconomy>,
    /// Each side's macro from a minute before the turn until it was decided.
    pub own: MacroSideView,
    pub enemy: MacroSideView,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnEconomy {
    /// Per minute, averaged over the turn.
    pub own_income: i32,
    pub enemy_income: i32,
    /// When it was decided.
    pub own_banked: i32,
    pub enemy_banked: i32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MacroSideView {
    pub race: &'static str,
    pub supply_blocked_seconds: f64,
    /// Share (0–1) of town hall time: Nexus or Command Center time not making workers; Zerg
    /// Hatchery time at three or more larvae.
    pub production_idle_share: Option<f64>,
    /// Share (0–1) of army production time (Gateways to Starports) idle while the player could
    /// spend; `None` for Zerg.
    pub army_production_idle_share: Option<f64>,
    /// At the turn.
    pub workers: i32,
    pub bases: u32,
    /// When it was decided.
    pub is_maxed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FightContextView {
    pub own: ArmySideView,
    pub enemy: ArmySideView,
    /// As the game shows it, e.g. "Lurker".
    pub own_top_killer: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArmySideView {
    pub army_supply: i32,
    pub weapons: u8,
    pub armor: u8,
}

/// `None` for ties, undecided games, team games and games whose lead never got decisive.
pub fn turning_point_view(
    replay: &Replay,
    player: &Player,
    fights: &[Fight],
) -> Option<TurningPointView> {
    let is_win = match player.result {
        GameResult::Win => true,
        GameResult::Loss => false,
        GameResult::Tie | GameResult::Undecided => return None,
    };
    let turn = turning_point(replay, player.team, is_win, fights)?;
    let enemy_race = replay
        .players
        .iter()
        .find(|other| other.team != player.team)
        .map_or("", |other| other.race.name());
    let (fight_index, fight, economy) = match turn.cause {
        TurnCause::Fight { index, context } => (Some(index), Some(fight_view(context)), None),
        TurnCause::Economy {
            own_income,
            enemy_income,
            own_banked,
            enemy_banked,
        } => (
            None,
            None,
            Some(TurnEconomy {
                own_income,
                enemy_income,
                own_banked,
                enemy_banked,
            }),
        ),
    };
    Some(TurningPointView {
        at_seconds: turn.at.as_seconds(),
        is_early: turn.is_early,
        decided_seconds: turn.decided_at.as_seconds(),
        lead: turn.lead,
        fight_index,
        fight,
        economy,
        own: macro_view(&turn.context.own, player.race.name()),
        enemy: macro_view(&turn.context.enemy, enemy_race),
    })
}

fn macro_view(side: &MacroSide, race: &'static str) -> MacroSideView {
    MacroSideView {
        race,
        supply_blocked_seconds: side.supply_blocked_seconds,
        production_idle_share: side.production_idle_share,
        army_production_idle_share: side.army_production_idle_share,
        workers: side.workers,
        bases: side.bases,
        is_maxed: side.is_maxed,
    }
}

fn fight_view(context: FightContext) -> FightContextView {
    let army = |side: &ArmySide| ArmySideView {
        army_supply: side.army_supply,
        weapons: side.weapons,
        armor: side.armor,
    };
    FightContextView {
        own: army(&context.own),
        enemy: army(&context.enemy),
        own_top_killer: context.own_top_killer.as_deref().map(readable_name),
    }
}
