//! Remembers which build ran in a live game, so its replay's "planned vs actual" can
//! default to it. The record is matched to the replay later, when the game page opens.

use sc2_live::{GamePhase, LiveGame};
use sc2_store::LiveBuild;

/// Follows one live game at a time; fed every poll.
#[derive(Debug, Default)]
pub struct BuildRecorder {
    /// The game being played and the build loaded for it, with the clock last seen.
    running: Option<LiveBuild>,
}

impl BuildRecorder {
    /// `game`: what is on screen, if a game is; `build_id`: the build loaded for it.
    /// Returns the record to save once the game is over: the result is in, or it is gone.
    pub fn observe(
        &mut self,
        game: Option<&LiveGame>,
        build_id: Option<&str>,
        now_unix: i64,
    ) -> Option<LiveBuild> {
        let game = game.filter(|game| !game.is_replay);
        match game {
            Some(game) if game.phase == GamePhase::Playing => {
                self.track(game, build_id);
                None
            }
            Some(game) if game.phase == GamePhase::Ended => {
                self.finish(Some(game.display_time), now_unix)
            }
            _ => self.finish(None, now_unix),
        }
    }

    /// The build loaded last counts: a mid-game switch means the player changed plans.
    fn track(&mut self, game: &LiveGame, build_id: Option<&str>) {
        self.running = match (game.matchup(), build_id) {
            (Some(matchup), Some(build_id)) => Some(LiveBuild {
                ended_at_unix: 0,
                duration_seconds: game.display_time,
                matchup,
                build_id: build_id.to_owned(),
            }),
            _ => None,
        };
    }

    /// `final_clock`: the game clock when the result came in, if seen.
    fn finish(&mut self, final_clock: Option<f64>, now_unix: i64) -> Option<LiveBuild> {
        let mut record = self.running.take()?;
        record.ended_at_unix = now_unix;
        if let Some(clock) = final_clock {
            record.duration_seconds = clock;
        }
        Some(record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_live::{LivePlayer, LiveRace};
    use sc2_model::Race;

    fn game(phase: GamePhase, display_time: f64) -> LiveGame {
        let player = |name: &str, race| LivePlayer {
            name: name.into(),
            race: LiveRace::Known(race),
            is_human: true,
            is_decided: false,
        };
        LiveGame {
            phase,
            is_replay: false,
            display_time,
            players: vec![player("me", Race::Protoss), player("them", Race::Zerg)],
            me: Some(0),
        }
    }

    #[test]
    fn records_once_when_the_result_is_in() {
        let mut recorder = BuildRecorder::default();
        let build = Some("PvZ/blink.toml");
        assert_eq!(
            recorder.observe(Some(&game(GamePhase::Playing, 100.0)), build, 0),
            None
        );
        let record = recorder.observe(Some(&game(GamePhase::Ended, 101.5)), build, 500);
        assert_eq!(
            record,
            Some(LiveBuild {
                ended_at_unix: 500,
                duration_seconds: 101.5,
                matchup: "PvZ".into(),
                build_id: "PvZ/blink.toml".into(),
            })
        );
        assert_eq!(
            recorder.observe(Some(&game(GamePhase::Ended, 101.5)), build, 501),
            None
        );
        assert_eq!(recorder.observe(None, None, 502), None);
    }

    #[test]
    fn a_game_that_vanishes_keeps_its_last_clock() {
        let mut recorder = BuildRecorder::default();
        recorder.observe(Some(&game(GamePhase::Playing, 80.0)), Some("PvZ/a.toml"), 0);
        let record = recorder.observe(None, None, 90).unwrap();
        assert_eq!((record.ended_at_unix, record.duration_seconds), (90, 80.0));
    }

    #[test]
    fn nothing_without_a_build_or_in_replays() {
        let mut recorder = BuildRecorder::default();
        recorder.observe(Some(&game(GamePhase::Playing, 80.0)), None, 0);
        assert_eq!(recorder.observe(None, None, 90), None);

        let mut replay = game(GamePhase::Playing, 80.0);
        replay.is_replay = true;
        recorder.observe(Some(&replay), Some("PvZ/a.toml"), 0);
        assert_eq!(recorder.observe(None, None, 90), None);
    }
}
