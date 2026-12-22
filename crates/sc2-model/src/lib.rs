//! Domain types shared by the parser, analysis, storage and app.
//! Deliberately free of replay-format details so the parser can be swapped.

mod map;
mod player;
mod replay;
mod time;
mod timeline;

pub use map::{MapImage, MapRecord, PlayableArea, Sighting};
pub use player::{GameResult, Player, Race, ToonHandle, ToonHandleParseError};
pub use replay::{BuildStep, BuildStepKind, PlayerBuild, Replay};
pub use time::{GAME_LOOPS_PER_SECOND, GameLoop, SECONDS_PER_MINUTE};
pub use timeline::{Command, MapPoint, PlayerAction, StatsSnapshot, UnitLife, UnitTag};
