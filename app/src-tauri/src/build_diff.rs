//! Build differences between the two games of the compare page (`sc2_analysis::build_diff`).

use crate::commands::{GameRef, load_game};
use crate::library::Library;
use sc2_analysis::{
    BuildDiff, BuildSide, FellBehind, ItemKind, PaceSide, Side, StartedItem, build_diff,
    pace_context, readable_name, start_evidence, started_items, supply_count,
};
use sc2_model::Replay;
use serde::Serialize;
use tauri::State;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildDiffView {
    pub rows: Vec<DiffRowView>,
    pub split: Option<SplitView>,
    pub fell_behind: Option<FellBehindView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffRowView {
    /// As the game shows it.
    pub name: String,
    /// "structure", "research" or "unit".
    pub kind: &'static str,
    /// Start times; null where that side made fewer.
    pub a: Option<StartView>,
    pub b: Option<StartView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartView {
    pub seconds: f64,
    pub is_estimated: bool,
    /// Supply used when it started.
    pub supply: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitView {
    pub at_seconds: f64,
    /// What each side made that the other never did; the earliest such item.
    pub a_only: Option<NamedStart>,
    pub b_only: Option<NamedStart>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedStart {
    pub name: String,
    pub seconds: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FellBehindView {
    /// "A" or "B".
    pub side: &'static str,
    pub lost_seconds: f64,
    /// Null for the game's start.
    pub from: Option<String>,
    pub to: String,
    pub a_window: (f64, f64),
    pub b_window: (f64, f64),
    pub a: PaceSideView,
    pub b: PaceSideView,
}

/// One side's macro within its own window.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaceSideView {
    pub supply_blocked_seconds: f64,
    /// Share (0–1): Nexus or Command Center time not making workers; Zerg Hatchery time at
    /// three or more larvae. Null when no town hall could produce.
    pub production_idle_share: Option<f64>,
    pub average_bank: Option<i32>,
    /// At the window's start.
    pub workers: i32,
}

/// Compares A's build with B's, each from the given player's view.
#[tauri::command]
pub fn compare_builds(
    library: State<'_, Library>,
    a: GameRef,
    a_player_id: u8,
    b: GameRef,
    b_player_id: u8,
) -> Result<BuildDiffView, String> {
    let (a_replay, _) = load_game(&library, &a)?;
    let (b_replay, _) = load_game(&library, &b)?;
    let a_items = items_of(&a_replay, a_player_id);
    let b_items = items_of(&b_replay, b_player_id);
    let diff = build_diff(side(&a_replay, &a_items), side(&b_replay, &b_items));
    let pace = |behind: &FellBehind| {
        pace_context((&a_replay, a_player_id), (&b_replay, b_player_id), behind)
    };
    Ok(diff_view(&diff, pace))
}

fn items_of(replay: &Replay, player_id: u8) -> Vec<StartedItem> {
    replay.build_of(player_id).map_or_else(Vec::new, |build| {
        let evidence = start_evidence(replay, player_id);
        let supply = supply_count(&replay.units, player_id, &evidence);
        started_items(build, &evidence, &supply)
    })
}

fn side<'a>(replay: &Replay, items: &'a [StartedItem]) -> BuildSide<'a> {
    BuildSide {
        items,
        game_seconds: replay.duration.as_seconds(),
    }
}

fn diff_view(
    diff: &BuildDiff,
    pace: impl Fn(&FellBehind) -> sc2_analysis::PaceContext,
) -> BuildDiffView {
    BuildDiffView {
        rows: diff
            .rows
            .iter()
            .map(|row| DiffRowView {
                name: readable_name(row.name),
                kind: match row.kind {
                    ItemKind::Structure => "structure",
                    ItemKind::Research => "research",
                    ItemKind::Unit => "unit",
                },
                a: row.a.as_ref().map(start_view),
                b: row.b.as_ref().map(start_view),
            })
            .collect(),
        split: diff.split.as_ref().map(|split| SplitView {
            at_seconds: split.at_seconds,
            a_only: split.a_only.as_ref().map(named_start),
            b_only: split.b_only.as_ref().map(named_start),
        }),
        fell_behind: diff.fell_behind.as_ref().map(|behind| {
            let context = pace(behind);
            FellBehindView {
                side: match behind.side {
                    Side::A => "A",
                    Side::B => "B",
                },
                lost_seconds: behind.lost_seconds,
                from: behind.from.map(readable_name),
                to: readable_name(behind.to),
                a_window: behind.a_window,
                b_window: behind.b_window,
                a: pace_side_view(&context.a),
                b: pace_side_view(&context.b),
            }
        }),
    }
}

fn start_view(item: &StartedItem) -> StartView {
    StartView {
        seconds: item.start_seconds,
        is_estimated: item.is_estimated,
        supply: item.supply,
    }
}

fn named_start(item: &StartedItem) -> NamedStart {
    NamedStart {
        name: readable_name(item.name),
        seconds: item.start_seconds,
    }
}

fn pace_side_view(side: &PaceSide) -> PaceSideView {
    PaceSideView {
        supply_blocked_seconds: side.macro_side.supply_blocked_seconds,
        production_idle_share: side.macro_side.production_idle_share,
        average_bank: side.average_bank,
        workers: side.macro_side.workers,
    }
}
