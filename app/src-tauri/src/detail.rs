//! The single-game page's data, built from a re-read replay and its analysis.

use crate::commands::{TagRow, ratio_percent, tag_row};
use sc2_analysis::{
    AnalysisSettings, INJECT_WINDOW_MINUTES, Period, PlayerAnalysis, ResearchCommand,
    analyse_player, chrono_casts, chrono_text, opening_tags, readable_name, research_commands,
    step_start,
};
use sc2_model::{BuildStepKind, GameLoop, Player, Replay, StatsSnapshot, ToonHandle};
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
    pub series: StatsSeries,
    pub supply_blocks: Vec<TimeRange>,
    pub probe_gaps: Vec<TimeRange>,
    pub chrono: Option<ChronoSummary>,
    pub inject: Option<InjectSummary>,
    pub spending_quotient: Option<f64>,
    pub average_unspent: Option<f64>,
    pub second_base_seconds: Option<f64>,
    pub third_base_seconds: Option<f64>,
    /// Opening tags of the shown player and their opponents, by time.
    pub tags: Vec<TagRow>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GamePlayerView {
    pub player_id: u8,
    pub name: String,
    pub race: &'static str,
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

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChronoSummary {
    pub casts: u32,
    pub casts_available: f64,
    pub casts_wasted: f64,
    pub targets: Vec<(String, u32)>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InjectSummary {
    pub injects: u32,
    /// `None` when no Hatchery had a Queen in the window.
    pub uptime_percent: Option<f64>,
    pub window_minutes: f64,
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

/// `None` if the replay has no players.
pub fn game_detail(
    replay: &Replay,
    owner: Option<ToonHandle>,
    requested: Option<u8>,
) -> Option<GameDetail> {
    let owner_player = owner.and_then(|owner| replay.player_by_toon(owner));
    let player = shown_player(replay, owner, requested)?;
    let analysis = analyse_player(replay, player.player_id, &AnalysisSettings::default());
    let build = replay.build_of(player.player_id);
    let economy = analysis
        .as_ref()
        .and_then(|analysis| analysis.economy.as_ref());
    let timings = analysis.as_ref().map(|analysis| &analysis.timings);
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
        series: stats_series(&replay.stats, player.player_id),
        supply_blocks: ranges(
            analysis
                .as_ref()
                .map(|analysis| &analysis.supply_blocks[..]),
        ),
        probe_gaps: ranges(
            analysis
                .as_ref()
                .and_then(|analysis| analysis.probe_production.as_ref())
                .map(|production| &production.idle[..]),
        ),
        chrono: analysis.as_ref().and_then(chrono_summary),
        inject: analysis.as_ref().and_then(inject_summary),
        spending_quotient: economy.map(|economy| economy.spending_quotient),
        average_unspent: economy.map(|economy| economy.average_unspent),
        second_base_seconds: timings
            .and_then(|timings| timings.second_base)
            .map(GameLoop::as_seconds),
        third_base_seconds: timings
            .and_then(|timings| timings.third_base)
            .map(GameLoop::as_seconds),
        tags: tags_seen_by(replay, player, analysis.as_ref()),
    })
}

/// The player's own tags (already in their analysis) and their opponents', by time.
fn tags_seen_by(
    replay: &Replay,
    player: &Player,
    analysis: Option<&PlayerAnalysis>,
) -> Vec<TagRow> {
    let own = analysis
        .into_iter()
        .flat_map(|analysis| &analysis.opening)
        .map(|tag| tag_row(tag, true));
    let opponents = replay
        .players
        .iter()
        .filter(|other| other.team != player.team)
        .flat_map(|other| opening_tags(replay, other.player_id))
        .map(|tag| tag_row(&tag, false));
    let mut tags: Vec<TagRow> = own.chain(opponents).collect();
    tags.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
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

/// The build's steps by start time, with the player's Chrono Boost casts among them.
fn build_rows(replay: &Replay, player_id: u8) -> Vec<BuildStepRow> {
    let research = research_commands(replay, player_id);
    let steps = replay
        .build_of(player_id)
        .map_or(&[][..], |build| &build.steps[..])
        .iter()
        .map(|step| build_step_row(step, &research));
    let casts = chrono_casts(replay, player_id)
        .into_iter()
        .map(|cast| BuildStepRow {
            seconds: cast.at.as_seconds(),
            is_estimated: false,
            finished_seconds: None,
            kind: "chrono",
            name: chrono_text(cast.target.as_deref()),
        });
    let mut rows: Vec<BuildStepRow> = steps.chain(casts).collect();
    // Stable, so a cast stays after a step at the same moment.
    rows.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    rows
}

fn build_step_row(step: &sc2_model::BuildStep, research: &[ResearchCommand]) -> BuildStepRow {
    let start = step_start(step, research);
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
    }
}

/// The game appends extra, possibly duplicate snapshots at its end; charts need strictly
/// increasing times, so a later snapshot at the same loop replaces the earlier one.
fn stats_series(stats: &[StatsSnapshot], player_id: u8) -> StatsSeries {
    let mut snapshots: Vec<&StatsSnapshot> = Vec::new();
    for snapshot in stats.iter().filter(|stats| stats.player_id == player_id) {
        match snapshots.last_mut() {
            Some(last) if last.at == snapshot.at => *last = snapshot,
            Some(last) if last.at > snapshot.at => {}
            _ => snapshots.push(snapshot),
        }
    }
    let mut series = StatsSeries::default();
    for snapshot in snapshots {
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

fn chrono_summary(analysis: &PlayerAnalysis) -> Option<ChronoSummary> {
    let chrono = analysis.chrono.as_ref()?;
    Some(ChronoSummary {
        casts: chrono.casts,
        casts_available: chrono.casts_available,
        casts_wasted: chrono.casts_wasted,
        targets: chrono.targets.clone(),
    })
}

fn inject_summary(analysis: &PlayerAnalysis) -> Option<InjectSummary> {
    let inject = analysis.inject.as_ref()?;
    Some(InjectSummary {
        injects: inject.injects,
        uptime_percent: ratio_percent(inject.injected_seconds, inject.possible_seconds),
        window_minutes: INJECT_WINDOW_MINUTES,
    })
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
