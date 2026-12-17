//! Reads `.SC2Replay` files into [`sc2_model::Replay`] using the `s2protocol` crate.
//! Everything that depends on s2protocol's types stays inside this crate.

mod build;
mod metadata;
mod names;
mod players;
mod timeline;

use sc2_model::{GameLoop, Replay};
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum ParseError {
    Io(PathBuf, std::io::Error),
    /// The file is not a readable MPQ archive (corrupt, truncated, or not a replay).
    Archive(PathBuf, String),
    /// A section of the replay could not be decoded, e.g. an unsupported game build.
    Protocol(PathBuf, s2protocol::S2ProtocolError),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(path, error) => write!(f, "{}: {error}", path.display()),
            Self::Archive(path, error) => {
                write!(f, "{}: not a replay archive: {error}", path.display())
            }
            Self::Protocol(path, error) => write!(f, "{}: {error}", path.display()),
        }
    }
}

impl std::error::Error for ParseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(_, error) => Some(error),
            Self::Archive(..) => None,
            Self::Protocol(_, error) => Some(error),
        }
    }
}

/// Windows FILETIME ticks (100 ns) per second, and the ticks between 1601-01-01 and 1970-01-01.
const FILE_TIME_TICKS_PER_SECOND: i64 = 10_000_000;
const FILE_TIME_UNIX_EPOCH: i64 = 116_444_736_000_000_000;

/// Replays store their save time (the end of the game) as a Windows FILETIME in UTC. (s2protocol's
/// `ext_datetime` would be the converted form, but it is only filled in by its own CLI.)
fn windows_file_time_to_unix(file_time: i64) -> i64 {
    (file_time - FILE_TIME_UNIX_EPOCH) / FILE_TIME_TICKS_PER_SECOND
}

pub fn parse_replay(path: &Path) -> Result<Replay, ParseError> {
    let contents = std::fs::read(path).map_err(|error| ParseError::Io(path.to_owned(), error))?;
    parse_replay_bytes(path, &contents)
}

/// `path` is only used for error messages.
pub fn parse_replay_bytes(path: &Path, contents: &[u8]) -> Result<Replay, ParseError> {
    let protocol_error = |error| ParseError::Protocol(path.to_owned(), error);
    let (_, mpq) = s2protocol::parser::parse(contents)
        .map_err(|error| ParseError::Archive(path.to_owned(), format!("{error:?}")))?;
    let (_, header) = s2protocol::read_protocol_header(&mpq).map_err(protocol_error)?;
    let file_name = path.to_string_lossy();
    let details = s2protocol::read_details(&file_name, &mpq, contents).map_err(protocol_error)?;
    let tracker =
        s2protocol::read_tracker_events(&file_name, &mpq, contents).map_err(protocol_error)?;
    let game = s2protocol::read_game_events(&file_name, &mpq, contents).map_err(protocol_error)?;
    let ratings = metadata::ratings(&mpq, contents);
    let players = players::players(&details.player_list, &tracker, &ratings);

    Ok(Replay {
        map: details.title.clone(),
        ended_at_unix: windows_file_time_to_unix(details.time_utc),
        game_build: header.m_version.m_base_build,
        duration: GameLoop(header.m_elapsed_game_loops),
        builds: build::player_builds(&tracker),
        stats: timeline::stats(&tracker),
        units: timeline::units(&tracker),
        commands: timeline::commands(&game, &players),
        actions: timeline::actions(&game, &players),
        players,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_windows_file_time() {
        assert_eq!(windows_file_time_to_unix(FILE_TIME_UNIX_EPOCH), 0);
        // Value from a real replay: 2026-12-02 ~16:46 UTC.
        assert_eq!(
            windows_file_time_to_unix(134_406_195_799_569_391),
            1_796_145_979
        );
    }
}
