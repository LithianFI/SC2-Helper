//! The single-game page's data, built from a re-read replay and its analysis.

use crate::army::{ArmyView, army_view};
use crate::commands::{GameRow, MinuteRow, TagRow, minute_row, tag_row, to_row};
use crate::game_state::{PlayerStateView, game_state};
use crate::minimap::{MapView, map_view};
use crate::turn::{TurningPointView, turning_point_view};
use crate::win_chance::{WinChanceView, win_chance_view};
use sc2_analysis::win_model::WinModel;
use sc2_analysis::{
    AnalysisSettings, Period, PlayerAnalysis, StartEvidence, SupplyCount, analyse_player,
    chrono_casts, chrono_text, fights, opening_tags, readable_name, start_evidence, step_start,
    supply_count,
};
use sc2_model::{BuildStepKind, GameLoop, Player, Replay, StatsSnapshot, ToonHandle};
use sc2_store::{GameSummary, PlayerMetrics, SummaryTag};
use serde::Serialize;

/// The usable supply cap; providers beyond it add nothing.
const MAX_SUPPLY: i32 = 200;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameDetail {
    pub map: String,
    pub ended_at_unix: i64,
    pub duration_seconds: f64,
    /// Whose view the page shows; see [`shown_player`].
    pub player_id: u8,
    pub player_name: String,
    /// Everyone in the game, for switching whose view is shown where the owner did not play.
    pub players: Vec<GamePlayerView>,
    pub is_owner: bool,
    pub race: &'static str,
    pub result: &'static str,
    pub matchup: String,
    pub opponents: Vec<String>,
    /// Accounts of the human opponents, for their opponent-database entries.
    pub opponent_toons: Vec<String>,
    pub build: Vec<BuildStepRow>,
    pub workers_built: u32,
    /// Builds of the players on other teams, in player id order.
    pub opponent_builds: Vec<OpponentBuild>,
    pub series: StatsSeries,
    /// Army value of both sides and the fights, from the shown player's side.
    pub army: ArmyView,
    /// When the game turned for good, from the shown player's side; 1v1s only.
    pub turning_point: Option<TurningPointView>,
    /// The shown player's chance to win over the game; 1v1s only.
    pub win_chance: Option<WinChanceView>,
    pub supply_blocks: Vec<TimeRange>,
    /// When Nexuses or Command Centers weren't making workers.
    pub probe_gaps: Vec<TimeRange>,
    /// When at least half of the army production that could work didn't, while the player
    /// could spend; empty for Zerg.
    pub production_idle: Vec<TimeRange>,
    /// Time-based figures by game minute, as in the games list.
    pub minutes: Vec<MinuteRow>,
    pub second_base_seconds: Option<f64>,
    pub third_base_seconds: Option<f64>,
    pub fourth_base_seconds: Option<f64>,
    /// Opening tags of the shown player and their opponents, by time.
    pub tags: Vec<TagRow>,
    /// What each player had at any moment, the shown player's team first.
    pub game_state: Vec<PlayerStateView>,
    /// Where things stood and moved, for the game state's minimap.
    pub minimap: MapView,
    /// The shown player's figures as the lists have them, worked out from the replay, so any
    /// game and player (opened files, opponents) compares like a stored game. `id` is 0.
    pub record: GameRow,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GamePlayerView {
    pub player_id: u8,
    pub name: String,
    pub race: &'static str,
    /// Matchmaking rating going into the game, when the replay has one.
    pub mmr: Option<u32>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpponentBuild {
    pub player_id: u8,
    pub name: String,
    pub race: &'static str,
    pub build: Vec<BuildStepRow>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildStepRow {
    /// When it started (or the Chrono Boost was cast).
    pub seconds: f64,
    /// Worked out from the finish time rather than seen in the replay.
    pub is_estimated: bool,
    /// When it finished, for trained units, morphs and research; the replay's own time for them.
    pub finished_seconds: Option<f64>,
    /// "started", "produced", "researched" or "chrono" (a Chrono Boost cast).
    pub kind: &'static str,
    /// As the game shows it: "Metabolic Boost", "Cybernetics Core".
    pub name: String,
    /// Supply used when it started ("14 Pylon"); null for Chrono Boosts.
    pub supply: Option<u32>,
}

/// Columns of equal length, one entry per stats snapshot, as charts take them.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsSeries {
    pub seconds: Vec<f64>,
    pub workers: Vec<i32>,
    pub supply_used: Vec<i32>,
    pub supply_cap: Vec<i32>,
    pub minerals: Vec<i32>,
    pub vespene: Vec<i32>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeRange {
    pub start_seconds: f64,
    pub end_seconds: f64,
}

/// Whose view a game's pages show: the `requested` player if given (e.g. the one a reference
/// list's filters matched), else the owner, else the first player (games the owner observed,
/// reference games).
pub fn shown_player(
    replay: &Replay,
    owner: Option<ToonHandle>,
    requested: Option<u8>,
) -> Option<&Player> {
    requested
        .and_then(|id| replay.players.iter().find(|player| player.player_id == id))
        .or_else(|| owner.and_then(|owner| replay.player_by_toon(owner)))
        .or_else(|| replay.players.first())
}

/// `None` if the replay has no players. `model` and `is_custom_model`: the win model in use.
pub fn game_detail(
    replay: &Replay,
    owner: Option<ToonHandle>,
    requested: Option<u8>,
    (model, is_custom_model): (&WinModel, bool),
) -> Option<GameDetail> {
    let owner_player = owner.and_then(|owner| replay.player_by_toon(owner));
    let player = shown_player(replay, owner, requested)?;
    let analysis = analyse_player(replay, player.player_id, &AnalysisSettings::default());
    let build = replay.build_of(player.player_id);
    let timings = analysis.as_ref().map(|analysis| &analysis.timings);
    let game_fights = fights(replay);
    Some(GameDetail {
        map: replay.map.clone(),
        ended_at_unix: replay.ended_at_unix,
        duration_seconds: replay.duration.as_seconds(),
        player_id: player.player_id,
        player_name: player.name.clone(),
        players: replay
            .players
            .iter()
            .map(|player| GamePlayerView {
                player_id: player.player_id,
                name: player.name.clone(),
                race: player.race.name(),
                mmr: player.mmr,
            })
            .collect(),
        is_owner: owner_player.is_some(),
        race: player.race.name(),
        result: player.result.name(),
        matchup: replay.matchup_for(player),
        opponents: opponent_names(replay, player),
        opponent_toons: replay
            .players
            .iter()
            .filter(|other| other.team != player.team && other.is_human)
            .map(|other| other.toon.to_string())
            .collect(),
        build: build_rows(replay, player.player_id),
        workers_built: build.map_or(0, |build| build.workers_built),
        opponent_builds: opponent_builds(replay, player),
        series: stats_series(&replay.stats, player.player_id),
        army: army_view(replay, player, &game_fights),
        turning_point: turning_point_view(replay, player, &game_fights),
        win_chance: win_chance_view(replay, player, &game_fights, model, is_custom_model),
        supply_blocks: ranges(
            analysis
                .as_ref()
                .map(|analysis| &analysis.supply_blocks[..]),
        ),
        probe_gaps: ranges(
            analysis
                .as_ref()
                .and_then(|analysis| analysis.worker_production.as_ref())
                .map(|production| &production.idle[..]),
        ),
        production_idle: ranges(
            analysis
                .as_ref()
                .and_then(|analysis| analysis.production.as_ref())
                .map(|production| production.mostly_idle())
                .as_deref(),
        ),
        minutes: analysis.as_ref().map_or_else(Vec::new, |analysis| {
            analysis.minutes.iter().map(minute_row).collect()
        }),
        second_base_seconds: timings
            .and_then(|timings| timings.second_base)
            .map(GameLoop::as_seconds),
        third_base_seconds: timings
            .and_then(|timings| timings.third_base)
            .map(GameLoop::as_seconds),
        fourth_base_seconds: timings
            .and_then(|timings| timings.fourth_base)
            .map(GameLoop::as_seconds),
        tags: tags_seen_by(replay, player, analysis.as_ref())
            .iter()
            .map(|SummaryTag { is_own, tag }| tag_row(tag, *is_own))
            .collect(),
        game_state: game_state(replay, player),
        minimap: map_view(replay),
        record: record(replay, player, analysis.as_ref()),
    })
}

fn record(replay: &Replay, player: &Player, analysis: Option<&PlayerAnalysis>) -> GameRow {
    let summary = GameSummary {
        id: 0,
        kind: sc2_library::classify(replay, player.toon),
        map: replay.map.clone(),
        ended_at_unix: replay.ended_at_unix,
        duration: replay.duration,
        game_build: replay.game_build,
        owner_race: Some(player.race),
        owner_result: Some(player.result),
        matchup: Some(replay.matchup_for(player)),
        owner_metrics: analysis.map(|analysis| PlayerMetrics {
            timings: analysis.timings.clone(),
            checkpoints: analysis.checkpoints.clone(),
            minutes: analysis.minutes.clone(),
        }),
        tags: tags_seen_by(replay, player, analysis),
        opponent_names: opponent_names(replay, player),
        // As stored: a rating in 1v1s only.
        owner_mmr: player.mmr.filter(|_| replay.players.len() == 2),
    };
    to_row(&player.toon.to_string(), summary)
}

/// The player's own tags (already in their analysis) and their opponents', by time.
fn tags_seen_by(
    replay: &Replay,
    player: &Player,
    analysis: Option<&PlayerAnalysis>,
) -> Vec<SummaryTag> {
    let own = analysis
        .into_iter()
        .flat_map(|analysis| analysis.opening.iter().cloned())
        .map(|tag| SummaryTag { is_own: true, tag });
    let opponents = replay
        .players
        .iter()
        .filter(|other| other.team != player.team)
        .flat_map(|other| opening_tags(replay, other.player_id))
        .map(|tag| SummaryTag { is_own: false, tag });
    let mut tags: Vec<SummaryTag> = own.chain(opponents).collect();
    tags.sort_by_key(|tag| tag.tag.at);
    tags
}

pub fn opponent_names(replay: &Replay, player: &Player) -> Vec<String> {
    replay
        .players
        .iter()
        .filter(|other| other.team != player.team)
        .map(|other| other.name.clone())
        .collect()
}

fn opponent_builds(replay: &Replay, player: &Player) -> Vec<OpponentBuild> {
    replay
        .players
        .iter()
        .filter(|other| other.team != player.team)
        .map(|other| OpponentBuild {
            player_id: other.player_id,
            name: other.name.clone(),
            race: other.race.name(),
            build: build_rows(replay, other.player_id),
        })
        .collect()
}

/// The build's steps by start time, with the player's Chrono Boost casts among them.
fn build_rows(replay: &Replay, player_id: u8) -> Vec<BuildStepRow> {
    let evidence = start_evidence(replay, player_id);
    let supply = supply_count(&replay.units, player_id, &evidence);
    let steps = replay
        .build_of(player_id)
        .map_or(&[][..], |build| &build.steps[..])
        .iter()
        .map(|step| build_step_row(step, &evidence, &supply));
    let casts = chrono_casts(replay, player_id)
        .into_iter()
        .map(|cast| BuildStepRow {
            seconds: cast.at.as_seconds(),
            is_estimated: false,
            finished_seconds: None,
            kind: "chrono",
            name: chrono_text(cast.target.as_deref()),
            supply: None,
        });
    let mut rows: Vec<BuildStepRow> = steps.chain(casts).collect();
    // Stable, so a cast stays after a step at the same moment.
    rows.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    rows
}

fn build_step_row(
    step: &sc2_model::BuildStep,
    evidence: &StartEvidence,
    supply: &SupplyCount,
) -> BuildStepRow {
    let start = step_start(step, evidence);
    let is_finish_recorded = step.kind != BuildStepKind::Started;
    BuildStepRow {
        seconds: start.seconds,
        is_estimated: start.is_estimated,
        finished_seconds: is_finish_recorded.then(|| step.at.as_seconds()),
        kind: match step.kind {
            BuildStepKind::Started => "started",
            BuildStepKind::Produced => "produced",
            BuildStepKind::Researched => "researched",
        },
        name: readable_name(&step.name),
        supply: Some(supply.before_seconds(start.seconds)),
    }
}

/// The player's snapshots for charts. The game appends extra, possibly duplicate snapshots at
/// its end; charts need strictly increasing times, so a later snapshot at the same loop
/// replaces the earlier one.
pub fn chart_snapshots(stats: &[StatsSnapshot], player_id: u8) -> Vec<&StatsSnapshot> {
    let mut snapshots: Vec<&StatsSnapshot> = Vec::new();
    for snapshot in stats.iter().filter(|stats| stats.player_id == player_id) {
        match snapshots.last_mut() {
            Some(last) if last.at == snapshot.at => *last = snapshot,
            Some(last) if last.at > snapshot.at => {}
            _ => snapshots.push(snapshot),
        }
    }
    snapshots
}

fn stats_series(stats: &[StatsSnapshot], player_id: u8) -> StatsSeries {
    let mut series = StatsSeries::default();
    for snapshot in chart_snapshots(stats, player_id) {
        series.seconds.push(snapshot.at.as_seconds());
        series.workers.push(snapshot.workers_active);
        series.supply_used.push(snapshot.supply_used);
        series.supply_cap.push(snapshot.supply_cap.min(MAX_SUPPLY));
        series.minerals.push(snapshot.minerals);
        series.vespene.push(snapshot.vespene);
    }
    series
}

fn ranges(periods: Option<&[Period]>) -> Vec<TimeRange> {
    periods
        .unwrap_or_default()
        .iter()
        .map(|period| TimeRange {
            start_seconds: period.start.as_seconds(),
            end_seconds: period.end.as_seconds(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(at: u32, workers: i32) -> StatsSnapshot {
        StatsSnapshot {
            at: GameLoop(at),
            player_id: 1,
            minerals: 0,
            vespene: 0,
            minerals_per_minute: 0,
            vespene_per_minute: 0,
            workers_active: workers,
            supply_used: workers,
            supply_cap: 215,
            army_value: 0,
            resources_lost: 0,
            resources_killed: 0,
            army_lost: 0,
            army_killed: 0,
        }
    }

    #[test]
    fn series_drops_duplicate_end_snapshots_and_caps_supply() {
        let mut other_player = snapshot(161, 99);
        other_player.player_id = 2;
        let stats = [
            snapshot(1, 12),
            other_player,
            snapshot(161, 13),
            snapshot(200, 14),
            snapshot(200, 15),
            snapshot(190, 16),
        ];
        let series = stats_series(&stats, 1);
        assert_eq!(series.workers, vec![12, 13, 15]);
        assert_eq!(series.supply_cap, vec![MAX_SUPPLY; 3]);
    }
}
