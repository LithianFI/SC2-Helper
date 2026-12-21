//! Fits the win model to replay files: reads them on several threads (as imports do), turns
//! each 1v1 into labelled moments, holds out one game in five, and scores the new weights
//! against the previous model and the lead-alone baseline on the held-out games.

use crate::import::reader_count;
use sc2_analysis::win_model::{
    Evaluation, FeatureSpec, Sample, WinModel, evaluate, game_features, is_held_out, won,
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
        .map(|(_, point)| Sample {
            point,
            races: features.races,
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

/// Fits `spec` and scores it on the held-out games against `previous` and the lead alone;
/// `None` with fewer than [`MIN_TRAINING_GAMES`] games to fit or none to test on.
pub fn train(
    data: &TrainingData,
    previous: &WinModel,
    spec: FeatureSpec,
) -> Option<TrainingReport> {
    let split = Split::of(data)?;
    let model = WinModel::fit(&split.training_samples(), spec);
    let lead_only = WinModel::fit(&split.training_samples(), FeatureSpec::LEAD_ONLY);
    let compare = |games: &[&TrainingGame]| {
        let held_out = samples(games);
        Comparison {
            fitted: evaluate(&model, &held_out),
            previous: evaluate(previous, &held_out),
            lead_only: evaluate(&lead_only, &held_out),
        }
    };
    let own = split.own_test();
    Some(TrainingReport {
        training_games: split.training.len(),
        test_games: split.test.len(),
        test: compare(&split.test),
        own_test: (!own.is_empty()).then(|| compare(&own)),
        own_test_games: own.len(),
        model,
    })
}

/// One input variant's scores on the held-out games.
#[derive(Debug, Clone)]
pub struct VariantScores {
    pub spec: FeatureSpec,
    pub test: Evaluation,
    /// On the owners' held-out games; `None` without any.
    pub own_test: Option<Evaluation>,
}

/// Fits each variant on the same games and scores them on the same held-out games; `None` with
/// too few games, as for [`train`].
pub fn compare_variants(data: &TrainingData, specs: &[FeatureSpec]) -> Option<Vec<VariantScores>> {
    let split = Split::of(data)?;
    let training = split.training_samples();
    let test = samples(&split.test);
    let own = samples(&split.own_test());
    Some(
        specs
            .iter()
            .map(|&spec| {
                let model = WinModel::fit(&training, spec);
                VariantScores {
                    spec,
                    test: evaluate(&model, &test),
                    own_test: (!own.is_empty()).then(|| evaluate(&model, &own)),
                }
            })
            .collect(),
    )
}

/// Games to fit on and games held out to score on.
struct Split<'a> {
    training: Vec<&'a TrainingGame>,
    test: Vec<&'a TrainingGame>,
}

impl<'a> Split<'a> {
    /// `None` with fewer than [`MIN_TRAINING_GAMES`] games to fit or none to test on.
    fn of(data: &'a TrainingData) -> Option<Self> {
        let (test, training): (Vec<_>, Vec<_>) =
            data.games.iter().partition(|game| is_held_out(&game.key));
        (training.len() >= MIN_TRAINING_GAMES && !test.is_empty())
            .then_some(Self { training, test })
    }

    fn training_samples(&self) -> Vec<Sample> {
        samples(&self.training)
    }

    fn own_test(&self) -> Vec<&'a TrainingGame> {
        self.test
            .iter()
            .copied()
            .filter(|game| game.is_owner_game)
            .collect()
    }
}

fn samples(games: &[&TrainingGame]) -> Vec<Sample> {
    games
        .iter()
        .flat_map(|game| game.samples.iter().cloned())
        .collect()
}
