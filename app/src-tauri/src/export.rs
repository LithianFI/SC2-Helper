//! Saves a game export to the file the user picked in a save dialog: the summary card as PNG, or the
//! game's figures as JSON. The page builds the contents; this only writes files of those two kinds.

use serde::Deserialize;
use std::path::{Path, PathBuf};

pub(crate) const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportKind {
    Png,
    Json,
}

impl ExportKind {
    fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Json => "json",
        }
    }

    /// Enough to refuse anything that isn't what it claims to be.
    fn accepts(self, contents: &[u8]) -> bool {
        match self {
            Self::Png => contents.starts_with(PNG_SIGNATURE),
            Self::Json => {
                std::str::from_utf8(contents).is_ok_and(|text| text.trim_start().starts_with('{'))
            }
        }
    }
}

/// The path to write: absolute, with the kind's extension added when the name lacks it.
fn export_path(path: &str, kind: ExportKind) -> Result<PathBuf, String> {
    let path = Path::new(path);
    if !path.is_absolute() || path.file_name().is_none() {
        return Err(format!("{} is not a file to save to", path.display()));
    }
    let has_extension = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(kind.extension()));
    if has_extension {
        return Ok(path.to_owned());
    }
    let mut with_extension = path.as_os_str().to_owned();
    with_extension.push(format!(".{}", kind.extension()));
    Ok(PathBuf::from(with_extension))
}

/// Returns where it was saved.
#[tauri::command]
pub fn save_export(path: String, kind: ExportKind, contents: Vec<u8>) -> Result<String, String> {
    if !kind.accepts(&contents) {
        return Err(format!("the export is not a {} file", kind.extension()));
    }
    let path = export_path(&path, kind)?;
    std::fs::write(&path, contents).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_the_extension_only_when_missing() {
        let base = std::env::temp_dir();
        let named = |name: &str| base.join(name).to_string_lossy().into_owned();
        assert_eq!(
            export_path(&named("game"), ExportKind::Png).unwrap(),
            base.join("game.png")
        );
        assert_eq!(
            export_path(&named("game.PNG"), ExportKind::Png).unwrap(),
            base.join("game.PNG")
        );
        assert_eq!(
            export_path(&named("game.png"), ExportKind::Json).unwrap(),
            base.join("game.png.json")
        );
        assert!(export_path("relative.png", ExportKind::Png).is_err());
    }

    #[test]
    fn contents_must_match_the_kind() {
        assert!(ExportKind::Png.accepts(b"\x89PNG\r\n\x1a\nrest"));
        assert!(!ExportKind::Png.accepts(b"{}"));
        assert!(ExportKind::Json.accepts(b"  {\"a\": 1}"));
        assert!(!ExportKind::Json.accepts(b"\x89PNG\r\n\x1a\n"));
    }
}
