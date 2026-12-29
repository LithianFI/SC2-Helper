//! Which OBS scene the game's state asks for, and when to switch. It switches only when that
//! changes, so a scene the streamer picks by hand stays until the game's state next moves.

use sc2_live::{GamePhase, LiveError, LiveState};
use std::time::{Duration, Instant};

/// The game's state, as far as scenes go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// SC2 closed, in the menus or on the score screen.
    OutOfGame,
    Loading,
    Playing,
    /// The result is in, the game still on screen.
    Ended,
    /// A failed poll, or a replay while replays don't switch: keep the scene.
    Unknown,
}

impl Moment {
    pub fn of(state: &Result<LiveState, LiveError>, switches_for_replays: bool) -> Self {
        match state {
            Ok(LiveState::Offline | LiveState::Menus) => Self::OutOfGame,
            Ok(LiveState::Game(game)) if game.is_replay && !switches_for_replays => Self::Unknown,
            Ok(LiveState::Game(game)) => match game.phase {
                GamePhase::Loading => Self::Loading,
                GamePhase::Playing => Self::Playing,
                GamePhase::Ended => Self::Ended,
            },
            Err(_) => Self::Unknown,
        }
    }

    pub fn is_in_game(self) -> bool {
        matches!(self, Self::Loading | Self::Playing)
    }
}

/// The scene names picked in Settings; an empty name means "don't switch for this".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SceneChoice {
    pub out_of_game: String,
    pub in_game: String,
    /// Empty: the in-game scene.
    pub loading: String,
    /// How long the game stays on stream after it ends.
    pub hold: Duration,
}

impl SceneChoice {
    fn scene_for(&self, moment: Moment) -> Option<&str> {
        let name = match moment {
            Moment::OutOfGame | Moment::Ended => &self.out_of_game,
            Moment::Loading if !self.loading.is_empty() => &self.loading,
            Moment::Loading | Moment::Playing => &self.in_game,
            Moment::Unknown => return None,
        };
        (!name.is_empty()).then_some(name.as_str())
    }
}

/// Keeps a game that just ended on stream (and recording) for a while: the result shows.
#[derive(Debug, Default)]
pub struct GameHold {
    was_in_game: bool,
    /// When the last game left the screen, while its hold runs.
    game_left_at: Option<Instant>,
}

impl GameHold {
    /// Fed every known moment; true while a game that just ended is held.
    pub fn is_holding(&mut self, moment: Moment, hold: Duration, now: Instant) -> bool {
        let is_in_game = moment.is_in_game();
        if is_in_game {
            self.game_left_at = None;
        } else if self.was_in_game {
            self.game_left_at = Some(now);
        }
        self.was_in_game = is_in_game;
        self.game_left_at
            .is_some_and(|left| now.duration_since(left) < hold)
    }
}

#[derive(Debug, Default)]
pub struct SceneSwitcher {
    /// The scene last asked for; `None` inside until the first state is seen.
    last: Option<Option<String>>,
    hold: GameHold,
}

impl SceneSwitcher {
    /// The scene to switch to now, if any. The first state seen only sets where things stand, so
    /// starting the app (or turning switching on) never changes the scene by itself.
    pub fn observe(
        &mut self,
        moment: Moment,
        scenes: &SceneChoice,
        now: Instant,
    ) -> Option<String> {
        if moment == Moment::Unknown || self.hold.is_holding(moment, scenes.hold, now) {
            return None;
        }
        let wanted = scenes.scene_for(moment).map(str::to_owned);
        // `None`: the first state seen.
        let last = self.last.replace(wanted.clone())?;
        // A moment without a scene still counts as a change, so the next game switches in again.
        wanted.filter(|scene| last.as_deref() != Some(scene.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOLD: Duration = Duration::from_secs(3);

    fn scenes(loading: &str) -> SceneChoice {
        SceneChoice {
            out_of_game: "Menus".to_owned(),
            in_game: "Game".to_owned(),
            loading: loading.to_owned(),
            hold: HOLD,
        }
    }

    /// Feeds moments one second apart and returns what each switched to.
    fn run(choice: &SceneChoice, moments: &[Moment]) -> Vec<Option<String>> {
        let start = Instant::now();
        let mut switcher = SceneSwitcher::default();
        moments
            .iter()
            .enumerate()
            .map(|(second, moment)| {
                switcher.observe(*moment, choice, start + Duration::from_secs(second as u64))
            })
            .collect()
    }

    fn scene(name: &str) -> Option<String> {
        Some(name.to_owned())
    }

    #[test]
    fn the_first_state_never_switches() {
        assert_eq!(run(&scenes(""), &[Moment::Playing]), [None]);
        assert_eq!(run(&scenes(""), &[Moment::OutOfGame]), [None]);
    }

    #[test]
    fn a_game_switches_in_and_out_after_the_hold() {
        use Moment::*;
        let switched = run(
            &scenes(""),
            &[
                OutOfGame, Loading, Playing, Playing, Ended, Ended, OutOfGame, OutOfGame, OutOfGame,
            ],
        );
        assert_eq!(
            switched,
            [
                None,
                scene("Game"),
                None,
                None,
                None,
                None,
                None,
                scene("Menus"),
                None
            ]
        );
    }

    #[test]
    fn a_loading_scene_covers_the_loading_screen() {
        use Moment::*;
        let switched = run(&scenes("Hidden"), &[OutOfGame, Loading, Loading, Playing]);
        assert_eq!(switched, [None, scene("Hidden"), None, scene("Game")]);
    }

    #[test]
    fn a_new_game_during_the_hold_stays_in_game() {
        use Moment::*;
        let switched = run(
            &scenes(""),
            &[OutOfGame, Playing, OutOfGame, Loading, Playing],
        );
        assert_eq!(switched, [None, scene("Game"), None, None, None]);
    }

    #[test]
    fn unknown_moments_and_missing_scenes_keep_the_scene() {
        use Moment::*;
        let switched = run(
            &scenes(""),
            &[OutOfGame, Unknown, Playing, Unknown, Playing],
        );
        assert_eq!(switched, [None, None, scene("Game"), None, None]);
        let in_game_only = SceneChoice {
            out_of_game: String::new(),
            ..scenes("")
        };
        let switched = run(
            &in_game_only,
            &[
                OutOfGame, Playing, OutOfGame, OutOfGame, OutOfGame, OutOfGame, Playing,
            ],
        );
        assert_eq!(
            switched,
            [None, scene("Game"), None, None, None, None, scene("Game")]
        );
    }

    #[test]
    fn replays_switch_only_when_asked() {
        let replay = sc2_live::LiveGame {
            phase: GamePhase::Playing,
            is_replay: true,
            display_time: 0.0,
            players: Vec::new(),
            me: None,
        };
        let state = Ok(LiveState::Game(replay));
        assert_eq!(Moment::of(&state, false), Moment::Unknown);
        assert_eq!(Moment::of(&state, true), Moment::Playing);
        assert_eq!(
            Moment::of(&Ok(LiveState::Offline), false),
            Moment::OutOfGame
        );
    }
}
