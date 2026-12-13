//! Build orders the player follows live, one TOML file each, in a folder per 1v1 matchup:
//! `builds/PvZ/chargelot-immortal.toml`. `PvR` holds builds for random opponents.
//!
//! Steps are timed by the game clock: the Client API reports no supply.

use serde::Deserialize;
use std::fmt;
use std::path::{Path, PathBuf};

const BUILD_EXTENSION: &str = "toml";
const SECONDS_PER_MINUTE: f64 = 60.0;

#[derive(Debug, Clone, PartialEq)]
pub struct BuildOrder {
    /// The file's path relative to the builds folder, with `/` separators, e.g. `PvZ/blink.toml`.
    pub id: String,
    pub matchup: String,
    pub name: String,
    pub notes: Option<String>,
    /// Sorted by time.
    pub steps: Vec<BuildOrderStep>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BuildOrderStep {
    /// When to start it, on the game clock.
    pub at_seconds: f64,
    pub text: String,
    /// What to speak instead of `text`, if set.
    pub say: Option<String>,
    /// What the step makes, for checking it against a replay: the file's `unit`, else
    /// `text` without a count suffix. Whether it names a real unit is up to the checker.
    pub unit: String,
    /// How many: the file's `count`, else a `×3`/`x3` suffix of `text`, else 1.
    pub count: u32,
}

#[derive(Debug)]
pub enum BuildError {
    Io(std::io::Error),
    Toml(toml::de::Error),
    BadTime { step: usize, time: String },
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Toml(error) => write!(f, "{error}"),
            Self::BadTime { step, time } => {
                write!(f, "step {step}: time {time:?} is not m:ss")
            }
        }
    }
}

impl std::error::Error for BuildError {}

/// A file that could not be read, reported so the user can fix it.
#[derive(Debug)]
pub struct BuildFileError {
    pub path: PathBuf,
    pub error: BuildError,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BuildFile {
    name: String,
    notes: Option<String>,
    steps: Vec<StepFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StepFile {
    time: String,
    text: String,
    say: Option<String>,
    unit: Option<String>,
    count: Option<u32>,
}

pub fn parse_build(id: &str, matchup: &str, text: &str) -> Result<BuildOrder, BuildError> {
    let file: BuildFile = toml::from_str(text).map_err(BuildError::Toml)?;
    let mut steps = file
        .steps
        .into_iter()
        .enumerate()
        .map(|(index, step)| {
            let at_seconds = parse_clock(&step.time).ok_or_else(|| BuildError::BadTime {
                step: index + 1,
                time: step.time.clone(),
            })?;
            let (text_unit, text_count) = split_count(&step.text);
            Ok(BuildOrderStep {
                at_seconds,
                unit: step.unit.unwrap_or_else(|| text_unit.to_owned()),
                count: step.count.unwrap_or(text_count),
                text: step.text,
                say: step.say,
            })
        })
        .collect::<Result<Vec<_>, BuildError>>()?;
    // Stable, so steps written at the same time keep their order.
    steps.sort_by(|a, b| a.at_seconds.total_cmp(&b.at_seconds));
    Ok(BuildOrder {
        id: id.to_owned(),
        matchup: matchup.to_owned(),
        name: file.name,
        notes: file.notes,
        steps,
    })
}

/// "Gateway ×3" → ("Gateway", 3); text without such a suffix counts once.
fn split_count(text: &str) -> (&str, u32) {
    let trimmed = text.trim();
    let suffix = trimmed.rsplit_once(' ').and_then(|(name, last)| {
        let digits = last.strip_prefix('×').or_else(|| last.strip_prefix('x'))?;
        Some((name.trim_end(), digits.parse().ok()?))
    });
    suffix.unwrap_or((trimmed, 1))
}

/// `m:ss` as on the game clock, e.g. `1:29`.
fn parse_clock(text: &str) -> Option<f64> {
    let (minutes, seconds) = text.trim().split_once(':')?;
    let minutes: u32 = minutes.parse().ok()?;
    let seconds: u32 = seconds.parse().ok()?;
    (seconds < 60).then(|| f64::from(minutes) * SECONDS_PER_MINUTE + f64::from(seconds))
}

/// A 1v1 matchup folder name such as `PvZ` or `TvR`.
pub fn is_matchup(name: &str) -> bool {
    matches!(name.as_bytes(), [mine, b'v', theirs]
        if b"PTZ".contains(mine) && b"PTZR".contains(theirs))
}

/// Every build in the matchup folders under `dir`, sorted by matchup and name. A missing
/// folder means no builds; files that fail to read are returned alongside.
pub fn load_builds(dir: &Path) -> (Vec<BuildOrder>, Vec<BuildFileError>) {
    let mut builds = Vec::new();
    let mut errors = Vec::new();
    for (matchup, matchup_dir) in matchup_dirs(dir) {
        for path in build_files(&matchup_dir) {
            let id = format!("{matchup}/{}", file_name(&path));
            let result = std::fs::read_to_string(&path)
                .map_err(BuildError::Io)
                .and_then(|text| parse_build(&id, &matchup, &text));
            match result {
                Ok(build) => builds.push(build),
                Err(error) => errors.push(BuildFileError { path, error }),
            }
        }
    }
    builds.sort_by(|a, b| (&a.matchup, &a.name).cmp(&(&b.matchup, &b.name)));
    (builds, errors)
}

fn matchup_dirs(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && is_matchup(&file_name(path)))
        .map(|path| (file_name(&path), path))
        .collect()
}

fn build_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case(BUILD_EXTENSION))
        })
        .collect()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
        name = "Test build"
        notes = "Wall at the natural"

        [[steps]]
        time = "0:39"
        text = "Gateway"
        say = "Gate"

        [[steps]]
        time = "0:17"
        text = "Pylon"
    "#;

    #[test]
    fn parses_and_sorts_steps() {
        let build = parse_build("PvZ/test.toml", "PvZ", SAMPLE).unwrap();
        assert_eq!(build.name, "Test build");
        assert_eq!(build.steps[0].text, "Pylon");
        assert_eq!(build.steps[0].at_seconds, 17.0);
        assert_eq!(build.steps[1].say.as_deref(), Some("Gate"));
    }

    #[test]
    fn unit_and_count_come_from_text_unless_given() {
        let text = r#"
            name = "x"
            [[steps]]
            time = "3:37"
            text = "Gateway ×3"
            [[steps]]
            time = "4:00"
            text = "Warp in DTs"
            unit = "DarkTemplar"
            count = 4
            [[steps]]
            time = "4:10"
            text = "Pylon x2"
        "#;
        let build = parse_build("PvZ/x.toml", "PvZ", text).unwrap();
        let units: Vec<(&str, u32)> = build
            .steps
            .iter()
            .map(|step| (step.unit.as_str(), step.count))
            .collect();
        assert_eq!(
            units,
            vec![("Gateway", 3), ("DarkTemplar", 4), ("Pylon", 2)]
        );
    }

    #[test]
    fn bad_time_names_the_step() {
        let text = "name = \"x\"\n[[steps]]\ntime = \"1:75\"\ntext = \"Nexus\"";
        let error = parse_build("PvZ/x.toml", "PvZ", text).unwrap_err();
        assert_eq!(error.to_string(), "step 1: time \"1:75\" is not m:ss");
    }

    #[test]
    fn typo_in_a_key_is_an_error() {
        let text = "name = \"x\"\n[[steps]]\ntime = \"1:00\"\ntxt = \"Nexus\"";
        assert!(matches!(
            parse_build("PvZ/x.toml", "PvZ", text),
            Err(BuildError::Toml(_))
        ));
    }

    #[test]
    fn matchup_folder_names() {
        assert!(is_matchup("PvZ"));
        assert!(is_matchup("PvR"));
        assert!(!is_matchup("RvP"));
        assert!(!is_matchup("PPvTZ"));
        assert!(!is_matchup("pvz"));
    }
}
