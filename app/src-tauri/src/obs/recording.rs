//! When to record: from a game's loading screen until it has ended and been held on screen.
//! Played games only, never replays. Notes when and how long the game ran, so the recording can
//! be matched to its replay later.

use super::scenes::{GameHold, Moment};
use sc2_live::{LiveError, LiveState};
use std::time::{Duration, Instant};

/// When a game ended and how long it was, as live mode saw it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GameEnd {
    pub ended_at_unix: i64,
    pub duration_seconds: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RecordingChange {
    Start,
    /// `None`: the game's end wasn't seen, e.g. recording was turned off mid-game.
    Stop(Option<GameEnd>),
}

#[derive(Debug, Default)]
pub struct RecordingTracker {
    /// Whether a recording is wanted; `None` until the first state is seen.
    is_wanted: Option<bool>,
    hold: GameHold,
    /// The game clock last seen during the game.
    clock: Option<f64>,
    game_end: Option<GameEnd>,
}

impl RecordingTracker {
    /// What to tell OBS now, if anything. The first state seen only sets where things stand, so
    /// starting the app mid-game doesn't start a recording.
    pub fn observe(
        &mut self,
        state: &Result<LiveState, LiveError>,
        hold: Duration,
        now: Instant,
        now_unix: i64,
    ) -> Option<RecordingChange> {
        let moment = Moment::of(state, false);
        if moment == Moment::Unknown {
            return None;
        }
        self.follow_clock(state, moment, now_unix);
        let is_holding = self.hold.is_holding(moment, hold, now);
        let is_wanted = moment.is_in_game() || is_holding;
        let was_wanted = self.is_wanted.replace(is_wanted)?;
        match (was_wanted, is_wanted) {
            (false, true) => Some(RecordingChange::Start),
            (true, false) => Some(RecordingChange::Stop(self.game_end.take())),
            _ => None,
        }
    }

    /// Notes the game's end the first time it's seen: the final clock when the result showed,
    /// else the clock last seen (e.g. the player left without the result screen).
    fn follow_clock(
        &mut self,
        state: &Result<LiveState, LiveError>,
        moment: Moment,
        now_unix: i64,
    ) {
        let display_time = match state {
            Ok(LiveState::Game(game)) => Some(game.display_time),
            _ => None,
        };
        if moment.is_in_game() {
            self.clock = display_time;
            self.game_end = None;
            return;
        }
        let Some(clock) = self.clock.take() else {
            return;
        };
        let final_clock = if moment == Moment::Ended {
            display_time.unwrap_or(clock)
        } else {
            clock
        };
        self.game_end = Some(GameEnd {
            ended_at_unix: now_unix,
            duration_seconds: final_clock,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_live::{GamePhase, LiveGame};

    const HOLD: Duration = Duration::from_secs(3);
    const START_UNIX: i64 = 1_000;

    fn game(phase: GamePhase, display_time: f64, is_replay: bool) -> Result<LiveState, LiveError> {
        Ok(LiveState::Game(LiveGame {
            phase,
            is_replay,
            display_time,
            players: Vec::new(),
            me: None,
        }))
    }

    /// Feeds states one second apart and returns what each asked for.
    fn run(states: &[Result<LiveState, LiveError>]) -> Vec<Option<RecordingChange>> {
        let start = Instant::now();
        let mut tracker = RecordingTracker::default();
        (0..)
            .zip(states)
            .map(|(second, state)| {
                let now = start + Duration::from_secs(second);
                tracker.observe(state, HOLD, now, START_UNIX + second as i64)
            })
            .collect()
    }

    #[test]
    fn records_a_game_until_its_hold_ends() {
        use GamePhase::*;
        let menus = || Ok(LiveState::Menus);
        let changes = run(&[
            menus(),
            game(Loading, 0.0, false),
            game(Playing, 300.0, false),
            game(Ended, 301.5, false),
            menus(),
            menus(),
            menus(),
        ]);
        let end = GameEnd {
            ended_at_unix: START_UNIX + 3,
            duration_seconds: 301.5,
        };
        assert_eq!(
            changes[..6],
            [None, Some(RecordingChange::Start), None, None, None, None]
        );
        assert_eq!(changes[6], Some(RecordingChange::Stop(Some(end))));
    }

    #[test]
    fn leaving_without_a_result_uses_the_last_clock() {
        use GamePhase::*;
        let changes = run(&[
            Ok(LiveState::Menus),
            game(Playing, 200.0, false),
            Ok(LiveState::Menus),
            Ok(LiveState::Menus),
            Ok(LiveState::Menus),
            Ok(LiveState::Menus),
        ]);
        let end = GameEnd {
            ended_at_unix: START_UNIX + 2,
            duration_seconds: 200.0,
        };
        assert_eq!(changes[5], Some(RecordingChange::Stop(Some(end))));
    }

    #[test]
    fn replays_and_the_first_state_never_record() {
        use GamePhase::*;
        assert_eq!(run(&[game(Playing, 10.0, false)]), [None]);
        let changes = run(&[
            Ok(LiveState::Menus),
            game(Loading, 0.0, true),
            game(Playing, 50.0, true),
        ]);
        assert_eq!(changes, [None, None, None]);
    }
}
