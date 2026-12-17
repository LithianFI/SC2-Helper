//! Domain types shared by the parser, analysis, storage and app.
//! Deliberately free of replay-format details so the parser can be swapped.

mod player;
mod replay;
mod time;
mod timeline;

pub use player::{GameResult, Player, Race, ToonHandle, ToonHandleParseError};
pub use replay::{BuildStep, BuildStepKind, PlayerBuild, Replay};
pub use time::{GAME_LOOPS_PER_SECOND, GameLoop};
pub use timeline::{Command, MapPoint, PlayerAction, StatsSnapshot, UnitLife, UnitTag};
