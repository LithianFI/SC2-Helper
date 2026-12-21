//! Settings → Win model: which model the game pages use (built-in or refitted to the library),
//! the extra folders read only for training, and recalibrating on a background thread.

use crate::library::Library;
use crate::reference;
use sc2_analysis::win_model::{CalibrationBin, Evaluation, Scores, WinModel};
use sc2_library::{
    Comparison, MIN_TRAINING_GAMES, TrainingReport, read_training_games, replay_files, train,
};
use sc2_store::{Store, StoreResult};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};

const WEIGHTS_SETTING: &str = "win_model.weights";
const REPORT_SETTING: &str = "win_model.report";
const TRAINING_FOLDERS_SETTING: &str = "win_model.training_folders";
/// Paths may hold commas, but not line breaks in practice.
const FOLDER_SEPARATOR: char = '\n';
/// Progress reaches the UI every this many files, not after each.
const PROGRESS_EVERY: usize = 25;

/// The refitted model if there is one for the current features, else the built-in one.
pub fn active_model(store: &Store) -> StoreResult<(WinModel, bool)> {
    Ok(
        match store
            .setting(WEIGHTS_SETTING)?
            .as_deref()
            .and_then(WinModel::from_text)
        {
            Some(model) => (model, true),
            None => (WinModel::builtin(), false),
        },
    )
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WinModelStatus {
    /// Refitted to the library rather than the built-in model.
    pub is_custom: bool,
    /// A refitted model was kept, but for inputs the app no longer uses, so the built-in one
    /// stands in until the next recalibration.
    pub is_outdated: bool,
    /// The last recalibration's scores; `None` before the first, or when its model is outdated.
    pub report: Option<ReportView>,
    pub training_folders: Vec<String>,
    pub min_training_games: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReportView {
    pub trained_at_unix: i64,
    pub training_games: usize,
    pub test_games: usize,
    pub own_test_games: usize,
    pub test: ComparisonView,
    pub own_test: Option<ComparisonView>,
}

/// The new model, the one it replaced and the lead alone, on the same held-out games.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ComparisonView {
    pub fitted: ScoresView,
    pub previous: ScoresView,
    pub lead_only: ScoresView,
    /// The new model's.
    pub calibration: Vec<BinView>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ScoresView {
    pub log_loss: f64,
    pub brier: f64,
    pub accuracy: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BinView {
    pub from_percent: u32,
    pub samples: usize,
    pub predicted: f64,
    pub actual: f64,
}

#[tauri::command]
pub fn win_model_status(library: State<'_, Library>) -> Result<WinModelStatus, String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let (_, is_custom) = active_model(&store).map_err(|error| error.to_string())?;
    let has_saved_model = store
        .setting(WEIGHTS_SETTING)
        .map_err(|error| error.to_string())?
        .is_some();
    let is_outdated = has_saved_model && !is_custom;
    let report = store
        .setting(REPORT_SETTING)
        .map_err(|error| error.to_string())?
        .as_deref()
        .and_then(report_text::read)
        .filter(|_| !is_outdated);
    Ok(WinModelStatus {
        is_custom,
        is_outdated,
        report,
        training_folders: training_folders(&store)
            .map_err(|error| error.to_string())?
            .iter()
            .map(|path| path.display().to_string())
            .collect(),
        min_training_games: MIN_TRAINING_GAMES,
    })
}

#[tauri::command]
pub fn add_training_folder(library: State<'_, Library>, path: String) -> Result<(), String> {
    let folder = Path::new(&path)
        .canonicalize()
        .map_err(|error| format!("{path}: {error}"))?;
    if !folder.is_dir() {
        return Err(format!("{path} is not a folder"));
    }
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let mut folders = training_folders(&store).map_err(|error| error.to_string())?;
    if !folders.contains(&folder) {
        folders.push(folder);
    }
    save_training_folders(&store, &folders).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn remove_training_folder(library: State<'_, Library>, path: String) -> Result<(), String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let mut folders = training_folders(&store).map_err(|error| error.to_string())?;
    folders.retain(|folder| folder != Path::new(&path));
    save_training_folders(&store, &folders).map_err(|error| error.to_string())
}

/// Back to the built-in model; the last report goes too, as it was about the refitted one.
#[tauri::command]
pub fn reset_win_model(library: State<'_, Library>) -> Result<(), String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    store
        .remove_setting(WEIGHTS_SETTING)
        .and_then(|()| store.remove_setting(REPORT_SETTING))
        .map_err(|error| error.to_string())
}

/// Starts refitting on its own thread; progress and the outcome arrive as library status.
#[tauri::command]
pub fn recalibrate_win_model(app: AppHandle, library: State<'_, Library>) -> Result<(), String> {
    let (files, owners) = training_files(&library)?;
    let is_running = library.change_status(&app, |status| {
        let was_training = status.is_training;
        status.is_training = true;
        status.training_done = 0;
        status.training_total = files.len() as u32;
        status.training_error = None;
        was_training
    });
    if is_running {
        return Err("The win model is already being recalibrated.".into());
    }
    std::thread::spawn(move || {
        let library = app.state::<Library>();
        let outcome = recalibrate(&app, &library, &files, &owners);
        library.change_status(&app, |status| {
            status.is_training = false;
            status.training_error = outcome.err();
        });
    });
    Ok(())
}

/// Every replay of the owners' folders, the reference folders and the training folders.
fn training_files(library: &Library) -> Result<(Vec<PathBuf>, Vec<sc2_model::ToonHandle>), String> {
    let own = library
        .folders
        .lock()
        .map_err(|error| error.to_string())?
        .clone();
    let (reference, training) = {
        let store = library.store.lock().map_err(|error| error.to_string())?;
        (
            reference::saved_folders(&store).map_err(|error| error.to_string())?,
            training_folders(&store).map_err(|error| error.to_string())?,
        )
    };
    let folders = own
        .iter()
        .map(|folder| folder.path.clone())
        .chain(reference)
        .chain(training);
    let files = folders.flat_map(|folder| replay_files(&folder)).collect();
    Ok((files, own.iter().map(|folder| folder.toon).collect()))
}

fn recalibrate(
    app: &AppHandle,
    library: &Library,
    files: &[PathBuf],
    owners: &[sc2_model::ToonHandle],
) -> Result<(), String> {
    let data = read_training_games(files, owners, |done, total| {
        if done % PROGRESS_EVERY == 0 || done == total {
            library.change_status(app, |status| status.training_done = done as u32);
        }
    });
    // The UI reads through this store, so it is not held while fitting.
    let (previous, _) = {
        let store = library.store.lock().map_err(|error| error.to_string())?;
        active_model(&store).map_err(|error| error.to_string())?
    };
    let report = train(&data, &previous, WinModel::builtin().spec).ok_or_else(|| {
        format!(
            "Only {} games could be used (1v1s between humans with a winner); recalibrating needs \
             at least {MIN_TRAINING_GAMES} to fit plus a few to test on.",
            data.games.len()
        )
    })?;
    let view = report_view(&report, now_unix());
    let store = library.store.lock().map_err(|error| error.to_string())?;
    store
        .set_setting(WEIGHTS_SETTING, &report.model.to_text())
        .and_then(|()| store.set_setting(REPORT_SETTING, &report_text::write(&view)))
        .map_err(|error| error.to_string())
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

fn training_folders(store: &Store) -> StoreResult<Vec<PathBuf>> {
    Ok(store
        .setting(TRAINING_FOLDERS_SETTING)?
        .map(|value| {
            value
                .split(FOLDER_SEPARATOR)
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default())
}

fn save_training_folders(store: &Store, folders: &[PathBuf]) -> StoreResult<()> {
    let text: Vec<String> = folders
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    store.set_setting(
        TRAINING_FOLDERS_SETTING,
        &text.join(&FOLDER_SEPARATOR.to_string()),
    )
}

fn report_view(report: &TrainingReport, trained_at_unix: i64) -> ReportView {
    ReportView {
        trained_at_unix,
        training_games: report.training_games,
        test_games: report.test_games,
        own_test_games: report.own_test_games,
        test: comparison_view(&report.test),
        own_test: report.own_test.as_ref().map(comparison_view),
    }
}

fn comparison_view(comparison: &Comparison) -> ComparisonView {
    ComparisonView {
        fitted: scores_view(&comparison.fitted),
        previous: scores_view(&comparison.previous),
        lead_only: scores_view(&comparison.lead_only),
        calibration: comparison.fitted.calibration.iter().map(bin_view).collect(),
    }
}

fn scores_view(evaluation: &Evaluation) -> ScoresView {
    let Scores {
        log_loss,
        brier,
        accuracy,
        ..
    } = evaluation.overall;
    ScoresView {
        log_loss,
        brier,
        accuracy,
    }
}

fn bin_view(bin: &CalibrationBin) -> BinView {
    BinView {
        from_percent: bin.from_percent,
        samples: bin.samples,
        predicted: bin.predicted,
        actual: bin.actual,
    }
}

/// The report kept in the settings as numbers separated by spaces, in a fixed order after a
/// format version; the app crate has no JSON or TOML dependency.
mod report_text {
    use super::{BinView, ComparisonView, ReportView, ScoresView};

    const FORMAT: &str = "1";

    pub fn write(report: &ReportView) -> String {
        let mut parts: Vec<String> = vec![
            FORMAT.into(),
            report.trained_at_unix.to_string(),
            report.training_games.to_string(),
            report.test_games.to_string(),
            report.own_test_games.to_string(),
        ];
        write_comparison(&mut parts, &report.test);
        parts.push(u8::from(report.own_test.is_some()).to_string());
        if let Some(own) = &report.own_test {
            write_comparison(&mut parts, own);
        }
        parts.join(" ")
    }

    fn write_comparison(parts: &mut Vec<String>, comparison: &ComparisonView) {
        for scores in [
            &comparison.fitted,
            &comparison.previous,
            &comparison.lead_only,
        ] {
            parts.extend(
                [scores.log_loss, scores.brier, scores.accuracy].map(|value| value.to_string()),
            );
        }
        parts.push(comparison.calibration.len().to_string());
        for bin in &comparison.calibration {
            parts.extend([
                bin.from_percent.to_string(),
                bin.samples.to_string(),
                bin.predicted.to_string(),
                bin.actual.to_string(),
            ]);
        }
    }

    /// `None` for text in another format; the report is shown again after the next recalibration.
    pub fn read(text: &str) -> Option<ReportView> {
        let mut parts = text.split(' ');
        if parts.next()? != FORMAT {
            return None;
        }
        let mut next = || parts.next();
        let trained_at_unix = next()?.parse().ok()?;
        let training_games = next()?.parse().ok()?;
        let test_games = next()?.parse().ok()?;
        let own_test_games = next()?.parse().ok()?;
        let test = read_comparison(&mut next)?;
        let own_test = match next()? {
            "1" => Some(read_comparison(&mut next)?),
            _ => None,
        };
        Some(ReportView {
            trained_at_unix,
            training_games,
            test_games,
            own_test_games,
            test,
            own_test,
        })
    }

    fn read_comparison<'a>(next: &mut impl FnMut() -> Option<&'a str>) -> Option<ComparisonView> {
        let mut scores = || -> Option<ScoresView> {
            Some(ScoresView {
                log_loss: next()?.parse().ok()?,
                brier: next()?.parse().ok()?,
                accuracy: next()?.parse().ok()?,
            })
        };
        let fitted = scores()?;
        let previous = scores()?;
        let lead_only = scores()?;
        let bins: usize = next()?.parse().ok()?;
        let calibration = (0..bins)
            .map(|_| {
                Some(BinView {
                    from_percent: next()?.parse().ok()?,
                    samples: next()?.parse().ok()?,
                    predicted: next()?.parse().ok()?,
                    actual: next()?.parse().ok()?,
                })
            })
            .collect::<Option<_>>()?;
        Some(ComparisonView {
            fitted,
            previous,
            lead_only,
            calibration,
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn scores(base: f64) -> ScoresView {
            ScoresView {
                log_loss: base,
                brier: base / 3.0,
                accuracy: 0.7,
            }
        }

        fn comparison() -> ComparisonView {
            ComparisonView {
                fitted: scores(0.48),
                previous: scores(0.5),
                lead_only: scores(0.53),
                calibration: vec![BinView {
                    from_percent: 70,
                    samples: 266,
                    predicted: 0.746,
                    actual: 0.865,
                }],
            }
        }

        #[test]
        fn a_report_survives_its_text_form() {
            for own_test in [None, Some(comparison())] {
                let report = ReportView {
                    trained_at_unix: 1_797_000_000,
                    training_games: 718,
                    test_games: 191,
                    own_test_games: 13,
                    test: comparison(),
                    own_test,
                };
                assert_eq!(read(&write(&report)), Some(report));
            }
        }

        #[test]
        fn other_formats_are_not_read() {
            assert_eq!(read("2 1 2 3"), None);
            assert_eq!(read("1 1 2"), None);
        }
    }
}
