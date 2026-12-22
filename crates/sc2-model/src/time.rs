use std::fmt;

/// Game loops per in-game second at "Faster" speed, which all ladder games use.
pub const GAME_LOOPS_PER_SECOND: f64 = 22.4;

pub const SECONDS_PER_MINUTE: f64 = 60.0;
/// For `m:ss`, in whole seconds.
const WHOLE_SECONDS_PER_MINUTE: u32 = 60;

/// A point in game time, measured in game loops since the game started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct GameLoop(pub u32);

impl GameLoop {
    /// In-game seconds, matching the clock shown in the game UI.
    pub fn as_seconds(self) -> f64 {
        f64::from(self.0) / GAME_LOOPS_PER_SECOND
    }

    /// The first loop at which the game clock reads `seconds` (rounds up, since
    /// whole seconds usually fall between loops).
    pub fn from_seconds(seconds: f64) -> Self {
        Self((seconds * GAME_LOOPS_PER_SECOND).ceil() as u32)
    }
}

/// Formats as `m:ss`, the way the in-game clock shows it.
impl fmt::Display for GameLoop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let total = self.as_seconds() as u32;
        write!(
            f,
            "{}:{:02}",
            total / WHOLE_SECONDS_PER_MINUTE,
            total % WHOLE_SECONDS_PER_MINUTE
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_like_the_game_clock() {
        assert_eq!(GameLoop(0).to_string(), "0:00");
        assert_eq!(GameLoop::from_seconds(18.0).to_string(), "0:18");
        assert_eq!(GameLoop::from_seconds(803.0).to_string(), "13:23");
    }

    #[test]
    fn seconds_round_trip() {
        let game_loop = GameLoop::from_seconds(90.0);
        assert_eq!(game_loop, GameLoop(2016));
        assert!((game_loop.as_seconds() - 90.0).abs() < 1e-9);
    }
}
