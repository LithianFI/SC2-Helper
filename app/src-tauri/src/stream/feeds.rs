//! What the stream pages show besides the card: the session's score (sent by the main window),
//! and the opponent and the build being played (from the live poller). Turned into each page's
//! JSON here, without I/O, so it is easy to test.

use crate::live::LiveView;
use sc2_live::BuildOrder;
use serde::{Deserialize, Serialize};

/// A longer pause between games starts a new session; mirrors `SESSION_GAP_SECONDS` in
/// `session.ts`.
const SESSION_GAP_SECONDS: i64 = 60 * 60;
/// The opponent card shows on the loading screen and this long into the game.
const OPPONENT_SHOWN_SECONDS: f64 = 20.0;
/// Openings named on the opponent card.
const OPPONENT_OPENINGS: usize = 3;
/// Steps after the current one on the build panel.
const UPCOMING_STEPS: usize = 3;
/// The build panel stays this long after the last step, then hides.
const BUILD_DONE_SECONDS: f64 = 30.0;
const SECONDS_PER_MINUTE: u32 = 60;

/// The latest session as the main window sees it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub wins: u32,
    pub losses: u32,
    pub last_ended_unix: i64,
    /// Rating going into the newest 1v1 against the first of the session; needs two.
    pub mmr_change: Option<i32>,
    pub streak: Option<Streak>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Streak {
    pub is_win: bool,
    pub count: u32,
}

/// Which parts of the session page show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionParts {
    pub shows_mmr: bool,
    pub shows_streak: bool,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionJson {
    pub wins: u32,
    pub losses: u32,
    pub mmr_change: Option<i32>,
    pub streak: Option<Streak>,
}

/// 0–0 once the last session is over, ready for the next one.
pub fn session_json(
    summary: Option<&SessionSummary>,
    parts: SessionParts,
    now_unix: i64,
) -> SessionJson {
    let current =
        summary.filter(|summary| now_unix - summary.last_ended_unix < SESSION_GAP_SECONDS);
    let Some(summary) = current else {
        return SessionJson {
            wins: 0,
            losses: 0,
            mmr_change: None,
            streak: None,
        };
    };
    SessionJson {
        wins: summary.wins,
        losses: summary.losses,
        mmr_change: summary.mmr_change.filter(|_| parts.shows_mmr),
        streak: summary.streak.filter(|_| parts.shows_streak),
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpponentJson {
    pub is_shown: bool,
    pub name: String,
    pub race: String,
    /// Earlier games against them; 0 for a first meeting.
    pub games: u32,
    pub wins: u32,
    pub losses: u32,
    pub mmr: Option<u32>,
    /// Their most common openings against you, most common first.
    pub openings: Vec<String>,
}

impl OpponentJson {
    fn hidden() -> Self {
        Self {
            is_shown: false,
            name: String::new(),
            race: String::new(),
            games: 0,
            wins: 0,
            losses: 0,
            mmr: None,
            openings: Vec::new(),
        }
    }
}

/// While a 1v1 loads and early on. Notes and labels are private, so never included.
pub fn opponent_json(view: &LiveView) -> OpponentJson {
    let LiveView::Game {
        phase,
        is_replay: false,
        display_time,
        players,
        me: Some(me),
        known_opponents,
        ..
    } = view
    else {
        return OpponentJson::hidden();
    };
    let is_early =
        *phase == "loading" || (*phase == "playing" && *display_time < OPPONENT_SHOWN_SECONDS);
    let opponent = (players.len() == 2).then(|| &players[1 - me]);
    let Some(opponent) = opponent.filter(|_| is_early) else {
        return OpponentJson::hidden();
    };
    // Several accounts can share a name: the one played most recently is the likeliest.
    let known = known_opponents
        .iter()
        .max_by_key(|known| known.last_played_unix);
    OpponentJson {
        is_shown: true,
        name: opponent.name.clone(),
        race: opponent.race.to_owned(),
        games: known.map_or(0, |known| known.games),
        wins: known.map_or(0, |known| known.wins),
        losses: known.map_or(0, |known| known.losses),
        mmr: known.and_then(|known| known.mmr),
        openings: known.map_or_else(Vec::new, |known| {
            known
                .common_tags
                .iter()
                .take(OPPONENT_OPENINGS)
                .map(|tag| tag.name.clone())
                .collect()
        }),
    }
}

/// The loaded build's steps, kept by the stream module between polls.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamBuild {
    pub id: String,
    pub name: String,
    pub steps: Vec<StreamStep>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StreamStep {
    pub at_seconds: f64,
    pub supply: Option<u32>,
    pub text: String,
}

impl From<&BuildOrder> for StreamBuild {
    fn from(build: &BuildOrder) -> Self {
        Self {
            id: build.id.clone(),
            name: build.name.clone(),
            steps: build
                .steps
                .iter()
                .map(|step| StreamStep {
                    at_seconds: step.at_seconds,
                    supply: step.supply,
                    text: step.text.clone(),
                })
                .collect(),
        }
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildJson {
    pub is_shown: bool,
    pub name: String,
    pub steps: Vec<BuildStepJson>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildStepJson {
    /// "1:30".
    pub time: String,
    pub supply: Option<u32>,
    pub text: String,
    pub is_current: bool,
}

/// The step being done and the next few, while a game (not a replay) is played with a build.
pub fn build_json(view: &LiveView, build: Option<&StreamBuild>) -> BuildJson {
    let hidden = BuildJson {
        is_shown: false,
        name: String::new(),
        steps: Vec::new(),
    };
    let LiveView::Game {
        phase: "playing",
        is_replay: false,
        display_time,
        build_id: Some(build_id),
        ..
    } = view
    else {
        return hidden;
    };
    let Some(build) = build.filter(|build| build.id == *build_id) else {
        return hidden;
    };
    let is_done = build
        .steps
        .last()
        .is_none_or(|last| *display_time > last.at_seconds + BUILD_DONE_SECONDS);
    if is_done {
        return hidden;
    }
    // The last step whose time has come; none before the first.
    let current = build
        .steps
        .iter()
        .rposition(|step| step.at_seconds <= *display_time);
    let first = current.unwrap_or(0);
    let shown = if current.is_some() {
        UPCOMING_STEPS + 1
    } else {
        UPCOMING_STEPS
    };
    let steps = build.steps[first..]
        .iter()
        .take(shown)
        .enumerate()
        .map(|(offset, step)| BuildStepJson {
            time: clock_text(step.at_seconds),
            supply: step.supply,
            text: step.text.clone(),
            is_current: current.is_some() && offset == 0,
        })
        .collect();
    BuildJson {
        is_shown: true,
        name: build.name.clone(),
        steps,
    }
}

fn clock_text(seconds: f64) -> String {
    let whole = seconds.max(0.0).round() as u32;
    format!(
        "{}:{:02}",
        whole / SECONDS_PER_MINUTE,
        whole % SECONDS_PER_MINUTE
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::LivePlayerView;
    use crate::opponents::{OpponentRow, TagCount};

    const PARTS: SessionParts = SessionParts {
        shows_mmr: true,
        shows_streak: true,
    };

    fn game(phase: &'static str, display_time: f64) -> LiveView {
        let player = |name: &str, race| LivePlayerView {
            name: name.to_owned(),
            race,
            is_human: true,
        };
        LiveView::Game {
            phase,
            is_replay: false,
            display_time,
            players: vec![player("Me", "Protoss"), player("Rival", "Zerg")],
            me: Some(0),
            matchup: Some("PvZ".to_owned()),
            known_opponents: Vec::new(),
            build_id: Some("PvZ/blink.toml".to_owned()),
            is_drawn_build: false,
        }
    }

    fn known(toon: &str, games: u32, last_played_unix: i64) -> OpponentRow {
        OpponentRow {
            toon: toon.to_owned(),
            name: "Rival".to_owned(),
            clan_tag: None,
            other_names: Vec::new(),
            races: vec!["Zerg"],
            games,
            wins: games,
            losses: 0,
            last_played_unix,
            mmr: Some(4200),
            common_tags: ["12 Pool", "Roach rush", "Hatch first", "Ling flood"]
                .map(|name| TagCount {
                    name: name.to_owned(),
                    games: 1,
                })
                .to_vec(),
            note: "secret note".to_owned(),
            labels: vec!["cheeser".to_owned()],
        }
    }

    #[test]
    fn a_session_shows_until_the_gap_then_resets() {
        let summary = SessionSummary {
            wins: 3,
            losses: 1,
            last_ended_unix: 10_000,
            mmr_change: Some(42),
            streak: Some(Streak {
                is_win: true,
                count: 2,
            }),
        };
        let now = session_json(Some(&summary), PARTS, 10_100);
        assert_eq!((now.wins, now.losses, now.mmr_change), (3, 1, Some(42)));
        let hidden_parts = SessionParts {
            shows_mmr: false,
            shows_streak: false,
        };
        let trimmed = session_json(Some(&summary), hidden_parts, 10_100);
        assert_eq!((trimmed.mmr_change, trimmed.streak), (None, None));
        let later = session_json(Some(&summary), PARTS, 10_000 + SESSION_GAP_SECONDS);
        assert_eq!((later.wins, later.losses, later.streak), (0, 0, None));
        assert_eq!(session_json(None, PARTS, 0).wins, 0);
    }

    #[test]
    fn the_opponent_shows_early_with_the_latest_account_and_no_private_notes() {
        let mut view = game("loading", 0.0);
        if let LiveView::Game {
            known_opponents, ..
        } = &mut view
        {
            *known_opponents = vec![known("old", 9, 100), known("recent", 4, 900)];
        }
        let card = opponent_json(&view);
        assert!(card.is_shown);
        assert_eq!((card.name.as_str(), card.race.as_str()), ("Rival", "Zerg"));
        assert_eq!((card.games, card.wins, card.mmr), (4, 4, Some(4200)));
        assert_eq!(card.openings, ["12 Pool", "Roach rush", "Hatch first"]);
        let json = serde_json::to_string(&card).unwrap();
        assert!(
            !json.contains("secret") && !json.contains("cheeser"),
            "{json}"
        );

        assert!(opponent_json(&game("playing", 5.0)).is_shown);
        assert!(!opponent_json(&game("playing", 25.0)).is_shown);
        assert_eq!(opponent_json(&game("playing", 5.0)).games, 0);
        assert!(!opponent_json(&LiveView::Menus).is_shown);
    }

    fn blink() -> StreamBuild {
        let step = |at_seconds, text: &str| StreamStep {
            at_seconds,
            supply: Some(14),
            text: text.to_owned(),
        };
        StreamBuild {
            id: "PvZ/blink.toml".to_owned(),
            name: "Blink".to_owned(),
            steps: vec![
                step(18.0, "Pylon"),
                step(40.0, "Gateway"),
                step(50.0, "Assimilator"),
                step(90.0, "Nexus"),
                step(100.0, "Cybernetics Core"),
            ],
        }
    }

    #[test]
    fn the_build_panel_shows_the_current_step_and_the_next_few() {
        let build = blink();
        let before = build_json(&game("playing", 5.0), Some(&build));
        assert!(before.is_shown);
        assert_eq!(before.steps.len(), UPCOMING_STEPS);
        assert!(!before.steps[0].is_current);
        assert_eq!(before.steps[0].time, "0:18");

        let during = build_json(&game("playing", 45.0), Some(&build));
        let texts: Vec<_> = during.steps.iter().map(|step| step.text.as_str()).collect();
        assert_eq!(
            texts,
            ["Gateway", "Assimilator", "Nexus", "Cybernetics Core"]
        );
        assert!(during.steps[0].is_current);
        assert_eq!(during.steps[2].time, "1:30");

        assert!(build_json(&game("playing", 120.0), Some(&build)).is_shown);
        assert!(!build_json(&game("playing", 131.0), Some(&build)).is_shown);
        assert!(!build_json(&game("loading", 0.0), Some(&build)).is_shown);
        assert!(!build_json(&game("playing", 45.0), None).is_shown);
        let other = StreamBuild {
            id: "PvZ/other.toml".to_owned(),
            ..blink()
        };
        assert!(!build_json(&game("playing", 45.0), Some(&other)).is_shown);
    }
}
