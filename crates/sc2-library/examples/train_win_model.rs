//! Fits the win model and prints how it scores on held-out games; with `--write`, saves the
//! model as the app's built-in one.
//!
//! cargo run --release -p sc2-library --example train_win_model -- \
//!     [--own-account <number>]... [--folder <path>]... [--write | --compare-variants]
//!
//! `--own-account` reads that Battle.net account's replay folders (found as the app finds them)
//! and reports its games separately; `--folder` adds any other replays. `--compare-variants`
//! fits each input variant on the same games and scores them on the same held-out games.

use sc2_analysis::win_model::{Evaluation, FeatureSpec, WinModel};
use sc2_library::{
    Comparison, TrainingData, compare_variants, default_starcraft_dirs, read_training_games,
    replay_files, replay_folders, train,
};
use std::path::{Path, PathBuf};

const BUILTIN_DIR: &str = "../sc2-analysis/src/win_model";
const BUILTIN_CODE: &str = "builtin.rs";
const BUILTIN_MODEL: &str = "builtin_model.txt";

struct Options {
    own_accounts: Vec<String>,
    folders: Vec<PathBuf>,
    should_write: bool,
    should_compare_variants: bool,
}

fn main() -> Result<(), String> {
    let options = options()?;
    let mut files = Vec::new();
    let mut owners = Vec::new();
    let documents = std::env::var_os("HOME").map(|home| Path::new(&home).join("Documents"));
    for dir in default_starcraft_dirs(documents.as_deref()) {
        for folder in replay_folders(&dir) {
            if options.own_accounts.contains(&folder.account) {
                files.extend(replay_files(&folder.path));
                owners.push(folder.toon);
            }
        }
    }
    for folder in &options.folders {
        files.extend(replay_files(folder));
    }
    eprintln!("Reading {} replay files…", files.len());
    let data = read_training_games(&files, &owners, |_, _| {});
    println!(
        "{} games ({} unreadable files, {} skipped: not a decided 1v1 between humans, or a copy)",
        data.games.len(),
        data.unreadable,
        data.skipped
    );
    if options.should_compare_variants {
        return print_variants(&data);
    }
    let builtin = WinModel::builtin();
    let report = train(&data, &builtin, FeatureSpec::CURRENT).ok_or("too few games to fit")?;
    println!(
        "Fitted on {} games, tested on {} held out.",
        report.training_games, report.test_games
    );
    print_comparison("All held-out games", &report.test);
    if let Some(own) = &report.own_test {
        print_comparison(
            &format!("Your {} held-out games", report.own_test_games),
            own,
        );
    }
    println!("\nWeights:");
    for (name, weight) in report.model.spec.names().iter().zip(&report.model.weights) {
        println!("  {name:<24} {weight:>10.6}");
    }
    if options.should_write {
        write_builtin(&report.model, report.training_games)?;
        println!("\nWrote {BUILTIN_CODE} and {BUILTIN_MODEL} in {BUILTIN_DIR}");
    }
    Ok(())
}

fn options() -> Result<Options, String> {
    let mut options = Options {
        own_accounts: Vec::new(),
        folders: Vec::new(),
        should_write: false,
        should_compare_variants: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--own-account" => options
                .own_accounts
                .push(args.next().ok_or("--own-account needs a number")?),
            "--folder" => options
                .folders
                .push(args.next().ok_or("--folder needs a path")?.into()),
            "--write" => options.should_write = true,
            "--compare-variants" => options.should_compare_variants = true,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(options)
}

/// The variants M1 compares: today's inputs and the matchup additions, alone and together.
/// Time effects and late scaling measured no better than today, so they are left out.
fn variants() -> Vec<(&'static str, FeatureSpec)> {
    let today = FeatureSpec::V1;
    vec![
        ("lead only", FeatureSpec::LEAD_ONLY),
        ("today", today),
        (
            "+ matchup norms",
            FeatureSpec {
                has_matchup_norms: true,
                ..today
            },
        ),
        (
            "+ race balance",
            FeatureSpec {
                has_race_balance: true,
                ..today
            },
        ),
        (
            "+ both",
            FeatureSpec {
                has_matchup_norms: true,
                has_race_balance: true,
                ..today
            },
        ),
    ]
}

fn print_variants(data: &TrainingData) -> Result<(), String> {
    let variants = variants();
    let specs: Vec<FeatureSpec> = variants.iter().map(|(_, spec)| *spec).collect();
    let scores = compare_variants(data, &specs).ok_or("too few games to fit")?;
    println!(
        "\n{:<16} {:>6} | {:>8} {:>7} {:>6} {:>7} {:>7} {:>7} | {:>8} {:>6}",
        "variant",
        "inputs",
        "log loss",
        "Brier",
        "acc",
        "0-5",
        "10-15",
        "15+",
        "own loss",
        "own acc"
    );
    for ((name, spec), score) in variants.iter().zip(&scores) {
        let phase = |index: usize| score.test.phases[index].scores.accuracy * 100.0;
        let overall = &score.test.overall;
        let (own_loss, own_accuracy) =
            score.own_test.as_ref().map_or((f64::NAN, f64::NAN), |own| {
                (own.overall.log_loss, own.overall.accuracy * 100.0)
            });
        println!(
            "{name:<16} {:>6} | {:>8.4} {:>7.4} {:>5.1}% {:>6.1}% {:>6.1}% {:>6.1}% | {own_loss:>8.4} {own_accuracy:>5.1}%",
            spec.len(),
            overall.log_loss,
            overall.brier,
            overall.accuracy * 100.0,
            phase(0),
            phase(2),
            phase(3),
        );
    }
    for ((name, _), score) in variants.iter().zip(&scores) {
        let top = score.test.calibration.last();
        if let Some(bin) = top {
            println!(
                "{name:<16} sure moments ({}%+): predicted {:.1}%, won {:.1}%",
                bin.from_percent,
                bin.predicted * 100.0,
                bin.actual * 100.0
            );
        }
    }
    Ok(())
}

fn print_comparison(title: &str, comparison: &Comparison) {
    println!("\n{title}:");
    println!(
        "  {:<12} {:>9} {:>7} {:>9}",
        "", "log loss", "Brier", "accuracy"
    );
    for (name, evaluation) in [
        ("fitted", &comparison.fitted),
        ("previous", &comparison.previous),
        ("lead only", &comparison.lead_only),
    ] {
        let scores = &evaluation.overall;
        println!(
            "  {name:<12} {:>9.4} {:>7.4} {:>8.1}%",
            scores.log_loss,
            scores.brier,
            scores.accuracy * 100.0
        );
    }
    print_details(&comparison.fitted);
}

fn print_details(evaluation: &Evaluation) {
    let phases: Vec<String> = evaluation
        .phases
        .iter()
        .map(|phase| {
            format!(
                "{}+ min {:.1}% ({})",
                phase.from_minutes,
                phase.scores.accuracy * 100.0,
                phase.scores.samples
            )
        })
        .collect();
    println!("  fitted accuracy by phase: {}", phases.join(", "));
    println!("  calibration (favourite's chance → how often it won):");
    for bin in &evaluation.calibration {
        println!(
            "    {}–{}%: predicted {:.1}%, won {:.1}% ({} moments)",
            bin.from_percent,
            bin.from_percent + 10,
            bin.predicted * 100.0,
            bin.actual * 100.0,
            bin.samples
        );
    }
}

fn write_builtin(model: &WinModel, games: usize) -> Result<(), String> {
    let code = format!(
        "// Generated by `cargo run --release -p sc2-library --example train_win_model`; do not edit.\n\
         // Fitted on {games} games.\n\n\
         pub const BUILTIN_MODEL: &str = include_str!(\"{BUILTIN_MODEL}\");\n"
    );
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(BUILTIN_DIR);
    for (name, text) in [
        (BUILTIN_CODE, code),
        (BUILTIN_MODEL, format!("{}\n", model.to_text())),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}
