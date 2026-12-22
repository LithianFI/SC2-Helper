//! Build orders the player follows live, one TOML file each, in a folder per 1v1 matchup:
//! `builds/PvZ/chargelot-immortal.toml`. `PvR` holds builds for random opponents.
//!
//! Steps are timed by the game clock: the Client API reports no supply.

use crate::reminders::{self, Reminder, ReminderFile};
use sc2_model::SECONDS_PER_MINUTE;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};

const BUILD_EXTENSION: &str = "toml";

#[derive(Debug, Clone, PartialEq)]
pub struct BuildOrder {
    /// The file's path relative to the builds folder, with `/` separators, e.g. `PvZ/blink.toml`.
    pub id: String,
    pub matchup: String,
    pub name: String,
    pub notes: Option<String>,
    /// The maps it is for, as replays name them; empty means any map.
    pub maps: Vec<String>,
    /// Steps after this are shown, not spoken: cues matter in the opening. None: all game.
    pub speak_until_seconds: Option<f64>,
    /// Sorted by time.
    pub steps: Vec<BuildOrderStep>,
    pub reminders: Vec<Reminder>,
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
    /// Supply used when it starts ("14 Pylon"), if the file says; shown, never spoken.
    pub supply: Option<u32>,
    /// Spoken as a cue; a silent step is still shown and checked.
    pub speak: bool,
}

#[derive(Debug)]
pub enum BuildError {
    Io(std::io::Error),
    Toml(toml::de::Error),
    BadTime {
        step: usize,
        time: String,
    },
    BadSpeakUntil(String),
    Write(toml::ser::Error),
    BadReminder {
        reminder: usize,
        problem: String,
    },
    NotAMatchup(String),
    /// Not `<matchup>/<file>.toml` inside the builds folder.
    BadId(String),
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Toml(error) => write!(f, "{error}"),
            Self::BadTime { step, time } => {
                write!(f, "step {step}: time {time:?} is not m:ss")
            }
            Self::BadSpeakUntil(time) => write!(f, "speak_until {time:?} is not m:ss"),
            Self::Write(error) => write!(f, "{error}"),
            Self::BadReminder { reminder, problem } => write!(f, "reminder {reminder}: {problem}"),
            Self::NotAMatchup(name) => write!(f, "{name:?} is not a matchup such as PvZ"),
            Self::BadId(id) => write!(f, "{id:?} is not a build such as PvZ/blink.toml"),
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
    #[serde(default)]
    maps: Vec<String>,
    speak_until: Option<String>,
    steps: Vec<StepFile>,
    #[serde(default)]
    reminders: Vec<ReminderFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StepFile {
    time: String,
    text: String,
    say: Option<String>,
    unit: Option<String>,
    count: Option<u32>,
    supply: Option<u32>,
    speak: Option<bool>,
}

pub fn parse_build(id: &str, matchup: &str, text: &str) -> Result<BuildOrder, BuildError> {
    let file: BuildFile = toml::from_str(text).map_err(BuildError::Toml)?;
    let speak_until_seconds = file
        .speak_until
        .map(|time| parse_clock(&time).ok_or(BuildError::BadSpeakUntil(time)))
        .transpose()?;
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
                supply: step.supply,
                speak: step.speak.unwrap_or(true),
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
        maps: file.maps,
        speak_until_seconds,
        steps,
        reminders: reminders::from_files(file.reminders)?,
    })
}

/// A build to save as a new file.
#[derive(Debug, Clone, PartialEq)]
pub struct NewBuild {
    pub name: String,
    pub notes: Option<String>,
    /// Empty means any map.
    pub maps: Vec<String>,
    pub speak_until_seconds: Option<f64>,
    pub steps: Vec<NewBuildStep>,
    pub reminders: Vec<Reminder>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewBuildStep {
    pub at_seconds: f64,
    pub text: String,
    pub say: Option<String>,
    pub unit: Option<String>,
    pub count: Option<u32>,
    pub supply: Option<u32>,
    pub speak: bool,
}

impl NewBuildStep {
    /// A step as edited, leaving out what the file would get anyway: an empty `say`, and a
    /// `unit` and `count` that only repeat the text ("Gateway ×3" already says Gateway, 3).
    pub fn edited(
        at_seconds: f64,
        text: &str,
        say: &str,
        unit: &str,
        count: u32,
        supply: Option<u32>,
        speak: bool,
    ) -> Self {
        let text = text.trim();
        let (text_unit, text_count) = split_count(text);
        let unit = unit.trim();
        let non_empty = |value: &str| (!value.is_empty()).then(|| value.to_owned());
        Self {
            at_seconds,
            text: text.to_owned(),
            say: non_empty(say.trim()),
            unit: (unit != text_unit).then(|| non_empty(unit)).flatten(),
            count: (count != text_count).then_some(count),
            supply,
            speak,
        }
    }
}

#[derive(Serialize)]
struct BuildFileOut<'a> {
    name: &'a str,
    notes: Option<&'a str>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    maps: &'a [String],
    // Before the steps: TOML can't have a plain value after an array of tables.
    #[serde(skip_serializing_if = "Option::is_none")]
    speak_until: Option<String>,
    steps: Vec<StepFileOut<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    reminders: Vec<ReminderFile>,
}

#[derive(Serialize)]
struct StepFileOut<'a> {
    time: String,
    text: &'a str,
    say: Option<&'a str>,
    unit: Option<&'a str>,
    count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    supply: Option<u32>,
    /// Written only for silent steps: spoken is the default.
    #[serde(skip_serializing_if = "Option::is_none")]
    speak: Option<bool>,
}

const WRITTEN_HEADER: &str = "# Written by SC2 Helper; edit it as you like. The example build \
                              (PvZ/dt-prism-example.toml) explains the fields.\n\n";
const FALLBACK_FILE_STEM: &str = "build";
/// Not `toml`, so the loader skips a file left over from an interrupted save.
const TEMPORARY_EXTENSION: &str = "toml-saving";
/// Gives up finding a free file name after this many tries; only reachable with a full folder.
const MAX_NAME_TRIES: u32 = 1000;

/// The build as file text, in the format [`parse_build`] reads.
pub fn build_file_text(build: &NewBuild) -> Result<String, BuildError> {
    let file = BuildFileOut {
        name: &build.name,
        notes: build.notes.as_deref(),
        maps: &build.maps,
        speak_until: build.speak_until_seconds.map(format_clock),
        steps: build
            .steps
            .iter()
            .map(|step| StepFileOut {
                time: format_clock(step.at_seconds),
                text: &step.text,
                say: step.say.as_deref(),
                unit: step.unit.as_deref(),
                count: step.count,
                supply: step.supply,
                speak: (!step.speak).then_some(false),
            })
            .collect(),
        reminders: reminders::to_files(&build.reminders),
    };
    let body = toml::to_string(&file).map_err(BuildError::Write)?;
    Ok(format!("{WRITTEN_HEADER}{body}"))
}

/// Writes the build to `<dir>/<matchup>/<name>.toml`, never over an existing file
/// (`-2`, `-3`… are added instead). Returns its id, e.g. `PvZ/hero-blink.toml`.
pub fn save_new_build(dir: &Path, matchup: &str, build: &NewBuild) -> Result<String, BuildError> {
    if !is_matchup(matchup) {
        return Err(BuildError::NotAMatchup(matchup.to_owned()));
    }
    let text = build_file_text(build)?;
    let matchup_dir = dir.join(matchup);
    std::fs::create_dir_all(&matchup_dir).map_err(BuildError::Io)?;
    let stem = file_stem(&build.name);
    for attempt in 1..=MAX_NAME_TRIES {
        let name = if attempt == 1 {
            format!("{stem}.{BUILD_EXTENSION}")
        } else {
            format!("{stem}-{attempt}.{BUILD_EXTENSION}")
        };
        // create_new fails if the file exists, so a file made meanwhile is never overwritten.
        match std::fs::File::create_new(matchup_dir.join(&name)) {
            Ok(mut file) => {
                file.write_all(text.as_bytes()).map_err(BuildError::Io)?;
                return Ok(format!("{matchup}/{name}"));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(BuildError::Io(error)),
        }
    }
    Err(BuildError::Io(std::io::Error::other(
        "no free file name for the build",
    )))
}

/// Replaces an existing build's file; its name stays, so a picked build stays picked.
/// Written to a temporary file first, so a reader never sees half a build.
pub fn overwrite_build(dir: &Path, id: &str, build: &NewBuild) -> Result<(), BuildError> {
    let path = build_path(dir, id)?;
    if !path.is_file() {
        return Err(BuildError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("{id} no longer exists"),
        )));
    }
    let text = build_file_text(build)?;
    let temporary = path.with_extension(TEMPORARY_EXTENSION);
    std::fs::write(&temporary, text)
        .and_then(|()| std::fs::rename(&temporary, &path))
        .map_err(BuildError::Io)
}

pub fn delete_build(dir: &Path, id: &str) -> Result<(), BuildError> {
    std::fs::remove_file(build_path(dir, id)?).map_err(BuildError::Io)
}

/// The file of a build id, refusing anything that would reach outside its matchup folder.
fn build_path(dir: &Path, id: &str) -> Result<PathBuf, BuildError> {
    let bad_id = || BuildError::BadId(id.to_owned());
    let (matchup, file) = id.split_once('/').ok_or_else(bad_id)?;
    let file_path = Path::new(file);
    let is_plain_name = file_path.file_name() == Some(file.as_ref())
        && !file.starts_with('.')
        && !file.contains(['/', '\\'])
        && file_path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case(BUILD_EXTENSION));
    if !is_matchup(matchup) || !is_plain_name {
        return Err(bad_id());
    }
    Ok(dir.join(matchup).join(file))
}

/// "herO PvT – Washout LE" → "hero-pvt-washout-le".
fn file_stem(name: &str) -> String {
    let lowered: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect();
    let stem = lowered.split_whitespace().collect::<Vec<_>>().join("-");
    if stem.is_empty() {
        FALLBACK_FILE_STEM.to_owned()
    } else {
        stem
    }
}

/// `m:ss` as on the game clock, rounded to the second.
pub(crate) fn format_clock(seconds: f64) -> String {
    let whole = seconds.max(0.0).round() as u32;
    let minute = SECONDS_PER_MINUTE as u32;
    format!("{}:{:02}", whole / minute, whole % minute)
}

/// "Gateway ×3" → ("Gateway", 3); text without such a suffix counts once.
pub(crate) fn split_count(text: &str) -> (&str, u32) {
    let trimmed = text.trim();
    let suffix = trimmed.rsplit_once(' ').and_then(|(name, last)| {
        let digits = last.strip_prefix('×').or_else(|| last.strip_prefix('x'))?;
        Some((name.trim_end(), digits.parse().ok()?))
    });
    suffix.unwrap_or((trimmed, 1))
}

/// `m:ss` as on the game clock, e.g. `1:29`.
pub(crate) fn parse_clock(text: &str) -> Option<f64> {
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
        assert!(build.steps.iter().all(|step| step.speak));
        assert_eq!(build.speak_until_seconds, None);
    }

    #[test]
    fn bad_speak_until_is_named() {
        let text = "name = \"x\"\nspeak_until = \"six\"\nsteps = []";
        let error = parse_build("PvZ/x.toml", "PvZ", text).unwrap_err();
        assert_eq!(error.to_string(), "speak_until \"six\" is not m:ss");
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

    fn new_build() -> NewBuild {
        NewBuild {
            name: "herO PvT – Washout LE".to_owned(),
            notes: Some("From herO vs \"Clem\"".to_owned()),
            maps: vec!["Washout LE".to_owned(), "Old Sun Temple LE".to_owned()],
            speak_until_seconds: Some(360.0),
            steps: vec![
                NewBuildStep {
                    at_seconds: 19.6,
                    text: "Pylon".to_owned(),
                    say: None,
                    unit: Some("Pylon".to_owned()),
                    count: Some(1),
                    supply: Some(14),
                    speak: true,
                },
                NewBuildStep {
                    at_seconds: 200.0,
                    text: "Gateway ×2".to_owned(),
                    say: Some("Two gates".to_owned()),
                    unit: Some("Gateway".to_owned()),
                    count: Some(2),
                    supply: None,
                    speak: false,
                },
            ],
            reminders: vec![Reminder {
                at_seconds: 210.0,
                every_seconds: Some(60),
                until_seconds: Some(600.0),
                text: "Scout".to_owned(),
                say: None,
            }],
        }
    }

    #[test]
    fn written_builds_read_back_the_same() {
        let text = build_file_text(&new_build()).unwrap();
        let build = parse_build("PvT/x.toml", "PvT", &text).unwrap();
        assert_eq!(build.name, "herO PvT – Washout LE");
        assert_eq!(build.notes.as_deref(), Some("From herO vs \"Clem\""));
        let steps: Vec<(f64, &str, &str, u32, Option<u32>)> = build
            .steps
            .iter()
            .map(|step| {
                (
                    step.at_seconds,
                    step.text.as_str(),
                    step.unit.as_str(),
                    step.count,
                    step.supply,
                )
            })
            .collect();
        assert_eq!(
            steps,
            vec![
                (20.0, "Pylon", "Pylon", 1, Some(14)),
                (200.0, "Gateway ×2", "Gateway", 2, None)
            ]
        );
        assert_eq!(text.matches("supply").count(), 1);
        // Only the silent step says so.
        assert_eq!(text.matches("speak = false").count(), 1);
        assert!(!text.contains("speak = true"));
        let speaks: Vec<bool> = build.steps.iter().map(|step| step.speak).collect();
        assert_eq!(speaks, [true, false]);
        assert_eq!(build.reminders, new_build().reminders);
        assert_eq!(build.maps, new_build().maps);
        assert_eq!(build.speak_until_seconds, Some(360.0));
    }

    #[test]
    fn maps_are_optional_and_left_out_when_empty() {
        let build = NewBuild {
            maps: Vec::new(),
            ..new_build()
        };
        let text = build_file_text(&build).unwrap();
        assert!(!text.contains("maps"));
        assert!(
            parse_build("PvT/x.toml", "PvT", &text)
                .unwrap()
                .maps
                .is_empty()
        );
    }

    #[test]
    fn bad_reminder_names_it() {
        let text = "name = \"x\"\nsteps = []\n[[reminders]]\ntime = \"1:00\"\nevery = 2\ntext = \"Chrono\"";
        let error = parse_build("PvZ/x.toml", "PvZ", text).unwrap_err();
        assert_eq!(
            error.to_string(),
            "reminder 1: repeats must be at least 10 s apart"
        );
    }

    #[test]
    fn saving_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("sc2-live-save-{}", std::process::id()));
        let first = save_new_build(&dir, "PvT", &new_build());
        let second = save_new_build(&dir, "PvT", &new_build());
        let bad = save_new_build(&dir, "Protoss", &new_build());
        let (builds, errors) = load_builds(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(first.unwrap(), "PvT/hero-pvt-washout-le.toml");
        assert_eq!(second.unwrap(), "PvT/hero-pvt-washout-le-2.toml");
        assert!(matches!(bad, Err(BuildError::NotAMatchup(_))));
        assert_eq!((builds.len(), errors.len()), (2, 0));
    }

    #[test]
    fn edited_steps_leave_out_what_the_text_says() {
        let step = NewBuildStep::edited(20.0, " Gateway ×3 ", " ", "Gateway", 3, None, true);
        assert_eq!(
            (step.text.as_str(), step.say, step.unit, step.count),
            ("Gateway ×3", None, None, None)
        );
        let step = NewBuildStep::edited(
            20.0,
            "Warp in DTs",
            "DTs",
            "DarkTemplar",
            4,
            Some(40),
            false,
        );
        assert_eq!(
            (step.say.as_deref(), step.unit.as_deref(), step.count),
            (Some("DTs"), Some("DarkTemplar"), Some(4))
        );
        assert!(!step.speak);
    }

    #[test]
    fn overwrite_and_delete_stay_inside_the_builds_folder() {
        let dir = std::env::temp_dir().join(format!("sc2-live-edit-{}", std::process::id()));
        let id = save_new_build(&dir, "PvT", &new_build()).unwrap();
        let mut renamed = new_build();
        renamed.name = "Renamed".to_owned();
        overwrite_build(&dir, &id, &renamed).unwrap();
        let (builds, _) = load_builds(&dir);
        let bad_ids = [
            "../x.toml",
            "PvT/../x.toml",
            "PvT/.hidden.toml",
            "PvT/x.txt",
            "Nope/x.toml",
            "PvT",
        ];
        let refused = bad_ids.iter().all(|bad| {
            matches!(
                overwrite_build(&dir, bad, &renamed),
                Err(BuildError::BadId(_))
            )
        });
        let missing = overwrite_build(&dir, "PvT/missing.toml", &renamed);
        delete_build(&dir, &id).unwrap();
        let (after_delete, _) = load_builds(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            (builds.len(), builds[0].id.as_str(), builds[0].name.as_str()),
            (1, id.as_str(), "Renamed")
        );
        assert!(refused, "ids reaching outside are refused");
        assert!(matches!(missing, Err(BuildError::Io(_))));
        assert!(after_delete.is_empty());
    }
}
