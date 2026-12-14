//! The replay library: finds replay folders, imports their games into the store,
//! and watches for new games.

mod discovery;
mod import;
mod watch;

pub use discovery::{
    ReplayFolder, default_starcraft_dirs, is_starcraft_dir, profile_name, replay_folders,
};
pub use import::{
    ImportOutcome, ImportSummary, LibraryFolder, classify, import_file, import_folder,
    is_replay_file,
};
/// For detail views, which re-read the replay instead of storing timelines.
pub use sc2_parse::{ParseError, parse_replay};
pub use watch::{NewReplay, ReplayWatcher};
