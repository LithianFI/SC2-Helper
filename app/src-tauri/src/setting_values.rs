//! How on/off values and folder lists are written in the settings table, and the check a picked
//! folder passes before it is saved in one.

use sc2_store::{Store, StoreResult};
use std::path::{Path, PathBuf};

const ON: &str = "true";
const OFF: &str = "false";
/// Folders in one setting, a line each: the one character folder names practically never hold.
const FOLDER_SEPARATOR: char = '\n';

pub fn flag_text(is_on: bool) -> &'static str {
    if is_on { ON } else { OFF }
}

/// Anything but "true", including no value yet, is off.
pub fn is_flag_on(value: Option<&str>) -> bool {
    value == Some(ON)
}

pub fn read_flag(store: &Store, key: &str) -> StoreResult<bool> {
    Ok(is_flag_on(store.setting(key)?.as_deref()))
}

pub fn read_folders(store: &Store, key: &str) -> StoreResult<Vec<PathBuf>> {
    Ok(store
        .setting(key)?
        .map(|value| {
            value
                .split(FOLDER_SEPARATOR)
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default())
}

pub fn write_folders(store: &Store, key: &str, folders: &[PathBuf]) -> StoreResult<()> {
    let value = folders
        .iter()
        .map(|folder| folder.to_string_lossy())
        .collect::<Vec<_>>()
        .join(&FOLDER_SEPARATOR.to_string());
    store.set_setting(key, &value)
}

/// A folder name that can't be stored in a list.
pub fn check_storable(folder: &Path) -> Result<(), String> {
    if folder.to_string_lossy().contains(FOLDER_SEPARATOR) {
        return Err("folder names with line breaks are not supported".to_owned());
    }
    Ok(())
}

/// The picked path as a canonical folder, ready to save in a list.
pub fn picked_folder(path: &str) -> Result<PathBuf, String> {
    let folder = Path::new(path)
        .canonicalize()
        .map_err(|error| format!("{path}: {error}"))?;
    if !folder.is_dir() {
        return Err(format!("{path} is not a folder"));
    }
    check_storable(&folder)?;
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_round_trip_and_anything_else_is_off() {
        assert!(is_flag_on(Some(flag_text(true))));
        assert!(!is_flag_on(Some(flag_text(false))));
        assert!(!is_flag_on(Some("yes")));
        assert!(!is_flag_on(None));
    }

    #[test]
    fn a_folder_with_a_line_break_cannot_be_stored() {
        assert!(check_storable(Path::new("/games/replays")).is_ok());
        assert!(check_storable(Path::new("/games/re\nplays")).is_err());
    }
}
