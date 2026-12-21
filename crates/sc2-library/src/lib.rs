//! The replay library: finds replay folders, imports their games into the store,
//! and watches for new games.

mod discovery;
mod import;
mod training;
mod watch;

pub use discovery::{
    ReplayFolder, default_starcraft_dirs, is_starcraft_dir, map_cache_dirs, profile_name,
    replay_folders,
};
pub use import::{
    ImportOutcome, LibraryFolder, classify, import_file, import_files, is_replay_file, replay_files,
};
/// For detail views, which re-read the replay instead of storing timelines.
pub use sc2_parse::{ParseError, parse_replay, read_map_image};
pub use training::{
    Comparison, MIN_TRAINING_GAMES, TrainingData, TrainingGame, TrainingReport, VariantScores,
    compare_variants, read_training_games, train,
};
pub use watch::{NewReplay, ReplayWatcher};
