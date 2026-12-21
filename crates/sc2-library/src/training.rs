//! Fits the win model to replay files: reads them on several threads (as imports do), turns
//! each 1v1 into labelled moments, holds out one game in five, and scores the new weights
//! against the previous model and the lead-alone baseline on the held-out games.

use crate::import::reader_count;
use sc2_analysis::win_model::{
    ALL_FEATURES, Evaluation, LEAD_ONLY, Sample, WinModel, evaluate, fit, game_features,
    is_held_out, won,
};
use sc2_model::{Replay, ToonHandle};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

/// Fewer games fit noise; the report says so instead of replacing a model.
pub const MIN_TRAINING_GAMES: usize = 100;

/// One 1v1 with a winner, as labelled moments from one player's view.
#[derive(Debug, Clone)]
pub struct TrainingGame {
    /// Identifies the game across files, so copies count once.
    pub key: String,
    /// One of the owners played it.
    pub is_owner_game: bool,
    pub samples: Vec<Sample>,
}

#[derive(Debug, Clone, Default)]
pub struct TrainingData {
    pub games: Vec<TrainingGame>,
    /// Files that could not be read as replays.
    pub unreadable: usize,
    /// Replays that are no 1v1 between humans with a winner, and copies of games already read.
    pub skipped: usize,
}

#[derive(Debug, Clone)]
pub struct TrainingReport {
    pub model: WinModel,
    pub training_games: usize,
    pub test_games: usize,
    /// On every held-out game.
    pub test: Comparison,
    /// On the owners' held-out games only; `None` without any.
    pub own_test: Option<Comparison>,
    pub own_test_games: usize,
}

/// The new weights, the model they would replace and the lead alone, on the same games.
#[derive(Debug, Clone)]
pub struct Comparison {
    pub fitted: Evaluation,
    pub previous: Evaluation,
    pub lead_only: Evaluation,
}

/// Reads the files; `on_progress(done, total)` is called on this thread after each.
pub fn read_training_games(
    files: &[PathBuf],
    owners: &[ToonHandle],
    mut on_progress: impl FnMut(usize, usize),
) -> TrainingData {
    let readers = reader_count(files.len());
    let next = AtomicUsize::new(0);
    let (sender, read_games) = mpsc::sync_channel(readers * 2);
    std::thread::scope(|scope| {
        for _ in 0..readers {
            let sender = sender.clone();
            let next = &next;
            scope.spawn(move || {
                while let Some(path) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let read = std::panic::catch_unwind(|| {
                        crate::parse_replay(path)
                            .ok()
                            .map(|replay| training_game(&replay, owners))
                    })
                    .ok()
                    .flatten();
                    if sender.send(read).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        collect(read_games, files.len(), &mut on_progress)
    })
}

fn collect(
    read_games: mpsc::Receiver<Option<Option<TrainingGame>>>,
    total: usize,
    on_progress: &mut impl FnMut(usize, usize),
) -> TrainingData {
    let mut data = TrainingData::default();
    let mut keys = HashSet::new();
    for (done, read) in read_games.into_iter().enumerate() {
        match read {
            None => data.unreadable += 1,
            Some(Some(game)) if keys.insert(game.key.clone()) => data.games.push(game),
            Some(_) => data.skipped += 1,
        }
        on_progress(done + 1, total);
    }
    // Reading order varies with the threads; the fit should not.
    data.games.sort_by(|a, b| a.key.cmp(&b.key));
    data
}

/// From an owner's view when one played, else the first player's; the model is symmetric, so
/// the view only matters for the owners' own report.
fn training_game(replay: &Replay, owners: &[ToonHandle]) -> Option<TrainingGame> {
    if !replay.players.iter().all(|player| player.is_human) {
        return None;
    }
    let owner = replay
        .players
        .iter()
        .find(|player| owners.contains(&player.toon));
    let view = owner.or(replay.players.first())?;
    let is_win = won(replay, view.player_id)?;
    let features = game_features(replay, view.player_id)?;
    let samples = features
        .points
        .into_iter()
        .map(|(at, features)| Sample {
            seconds: at.as_seconds(),
            features,
            won: is_win,
        })
        .collect();
    Some(TrainingGame {
        key: game_key(replay),
        is_owner_game: owner.is_some(),
        samples,
    })
}

/// As the store's key: end time, length and players, whichever file the game came from.
fn game_key(replay: &Replay) -> String {
    let mut toons: Vec<String> = replay
        .players
        .iter()
        .map(|player| player.toon.to_string())
        .collect();
    toons.sort();
    format!(
        "{}:{}:{}",
        replay.ended_at_unix,
        replay.duration.0,
        toons.join(",")
    )
}

/// `None` with fewer than [`MIN_TRAINING_GAMES`] games to fit or none to test on.
pub fn train(data: &TrainingData, previous: &WinModel) -> Option<TrainingReport> {
    let (test, training): (Vec<&TrainingGame>, Vec<&TrainingGame>) =
        data.games.iter().partition(|game| is_held_out(&game.key));
    if training.len() < MIN_TRAINING_GAMES || test.is_empty() {
        return None;
    }
    let samples = |games: &[&TrainingGame]| -> Vec<Sample> {
        games
            .iter()
            .flat_map(|game| game.samples.iter().cloned())
            .collect()
    };
    let training_samples = samples(&training);
    let model = WinModel {
        weights: fit(&training_samples, &ALL_FEATURES),
    };
    let lead_only = fit(&training_samples, &LEAD_ONLY);
    let compare = |games: &[&TrainingGame]| {
        let held_out = samples(games);
        Comparison {
            fitted: evaluate(&model.weights, &held_out),
            previous: evaluate(&previous.weights, &held_out),
            lead_only: evaluate(&lead_only, &held_out),
        }
    };
    let own: Vec<&TrainingGame> = test
        .iter()
        .copied()
        .filter(|game| game.is_owner_game)
        .collect();
    Some(TrainingReport {
        training_games: training.len(),
        test_games: test.len(),
        test: compare(&test),
        own_test: (!own.is_empty()).then(|| compare(&own)),
        own_test_games: own.len(),
        model,
    })
}
