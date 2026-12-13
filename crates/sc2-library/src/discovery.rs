//! Finds replay folders: `<StarCraft II>/Accounts/<account>/<toon>/Replays/Multiplayer`.

use sc2_model::ToonHandle;
use std::path::{Path, PathBuf};

/// One profile's ladder/custom replays. The toon handle tells whose games they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayFolder {
    pub toon: ToonHandle,
    pub path: PathBuf,
}

const STARCRAFT_DIR: &str = "StarCraft II";
const DOCUMENTS_DIR: &str = "Documents";
const WINE_DRIVE_DIR: &str = "drive_c";
const WINE_USERS_DIR: &str = "users";

/// Wine prefixes are found by searching these (relative to home) for `drive_c`.
/// Covers plain Wine, Lutris/Faugus-style `~/Games` and Steam's Proton prefixes.
#[cfg(target_os = "linux")]
const WINE_SEARCH_ROOTS: &[&str] = &[
    ".wine",
    "Games",
    ".local/share/Steam/steamapps/compatdata",
    ".steam/steam/steamapps/compatdata",
    ".local/share/lutris/prefixes",
];
/// Deep enough for `~/Games/Prefixes/<launcher>/<prefix>/drive_c`.
#[cfg(target_os = "linux")]
const WINE_SEARCH_DEPTH: usize = 5;

/// Every replay folder under a `StarCraft II` documents directory, one per profile.
pub fn replay_folders(starcraft_dir: &Path) -> Vec<ReplayFolder> {
    let mut folders = Vec::new();
    for account in subdirectories(&starcraft_dir.join("Accounts")) {
        for profile in subdirectories(&account) {
            let Some(toon) = profile
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.parse::<ToonHandle>().ok())
            else {
                continue;
            };
            let path = profile.join("Replays").join("Multiplayer");
            if path.is_dir() {
                folders.push(ReplayFolder { toon, path });
            }
        }
    }
    folders.sort_by(|a, b| a.path.cmp(&b.path));
    folders
}

/// Where the game keeps its documents on this platform, including inside Wine/Proton
/// prefixes on Linux. Only existing directories are returned.
pub fn default_starcraft_dirs() -> Vec<PathBuf> {
    let Some(home) = home_dir() else {
        return Vec::new();
    };
    let mut candidates = vec![
        home.join(DOCUMENTS_DIR).join(STARCRAFT_DIR),
        // Windows with Documents synced to OneDrive.
        home.join("OneDrive")
            .join(DOCUMENTS_DIR)
            .join(STARCRAFT_DIR),
        // macOS.
        home.join("Library/Application Support/Blizzard")
            .join(STARCRAFT_DIR),
    ];
    #[cfg(target_os = "linux")]
    candidates.extend(wine_starcraft_dirs(&home));
    candidates.retain(|dir| dir.is_dir());
    candidates.dedup();
    candidates
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

#[cfg(target_os = "linux")]
fn wine_starcraft_dirs(home: &Path) -> Vec<PathBuf> {
    let mut drives = Vec::new();
    for root in WINE_SEARCH_ROOTS {
        find_named_dirs(
            &home.join(root),
            WINE_DRIVE_DIR,
            WINE_SEARCH_DEPTH,
            &mut drives,
        );
    }
    drives
        .iter()
        .flat_map(|drive| subdirectories(&drive.join(WINE_USERS_DIR)))
        .map(|user| user.join(DOCUMENTS_DIR).join(STARCRAFT_DIR))
        .collect()
}

/// Depth-limited search that does not descend into matches or follow symlinks.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn find_named_dirs(dir: &Path, name: &str, depth: usize, found: &mut Vec<PathBuf>) {
    if dir.file_name().is_some_and(|dir_name| dir_name == name) {
        found.push(dir.to_owned());
        return;
    }
    if depth == 0 {
        return;
    }
    for child in subdirectories(dir) {
        find_named_dirs(&child, name, depth - 1, found);
    }
}

/// Real (non-symlink) subdirectories; unreadable directories count as empty.
fn subdirectories(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sc2-library-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn finds_profile_replay_folders() {
        let root = temp_dir("folders");
        let starcraft = root.join(STARCRAFT_DIR);
        let replays = starcraft.join("Accounts/948824/2-S2-1-978970/Replays/Multiplayer");
        std::fs::create_dir_all(&replays).unwrap();
        // Not profiles: account-level folders such as Hotkeys, and profiles without replays.
        std::fs::create_dir_all(starcraft.join("Accounts/948824/Hotkeys")).unwrap();
        std::fs::create_dir_all(starcraft.join("Accounts/948824/1-S2-1-5/Banks")).unwrap();

        let folders = replay_folders(&starcraft);
        assert_eq!(
            folders,
            vec![ReplayFolder {
                toon: "2-S2-1-978970".parse().unwrap(),
                path: replays
            }]
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn finds_nested_wine_drives() {
        let root = temp_dir("wine");
        let drive = root.join("Prefixes/Faugus/battlenet/drive_c");
        std::fs::create_dir_all(drive.join("users/steamuser")).unwrap();
        let mut found = Vec::new();
        find_named_dirs(&root, WINE_DRIVE_DIR, 4, &mut found);
        assert_eq!(found, vec![drive]);

        let mut too_shallow = Vec::new();
        find_named_dirs(&root, WINE_DRIVE_DIR, 3, &mut too_shallow);
        assert!(too_shallow.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }
}
