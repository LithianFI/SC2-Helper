//! The game page's minimap: what stood and moved where (`sc2_analysis::map_marks`), drawn over
//! the map's own minimap image when Battle.net's cache has the map.

use crate::library::Library;
use sc2_analysis::{MapMarks, map_marks};
use sc2_library::{map_cache_dirs, read_map_image};
use sc2_model::{GameLoop, MapImage, MapPoint, Replay};
use serde::Serialize;
use tauri::State;
use tauri::ipc::Response;

/// Cells added around everything seen when the map's own playable area is unknown.
const BOUNDS_MARGIN: u8 = 6;
/// A cache handle is a 64-digit hex hash, and becomes part of a file path.
const CACHE_HASH_HEX_LEN: usize = 64;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapView {
    /// For [`map_image`]; empty when the replay names none.
    pub cache_handles: Vec<String>,
    /// Everything seen, with a margin: the area drawn when there is no map image.
    pub bounds: AreaView,
    pub structures: Vec<StructureView>,
    pub units: Vec<UnitView>,
    pub resources: Vec<ResourceView>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AreaView {
    pub left: u32,
    pub bottom: u32,
    pub right: u32,
    pub top: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StructureView {
    pub player_id: u8,
    pub x: u8,
    pub y: u8,
    /// Cells per side.
    pub size: u8,
    pub started_seconds: f64,
    pub finished_seconds: Option<f64>,
    pub ended_seconds: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitView {
    pub player_id: u8,
    pub is_worker: bool,
    /// `[seconds, x, y]` in time order, from where it appeared; a death is the last.
    pub sightings: Vec<(f64, u8, u8)>,
    pub ended_seconds: Option<f64>,
    pub was_killed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceView {
    pub x: u8,
    pub y: u8,
    pub is_gas: bool,
    pub ended_seconds: Option<f64>,
}

pub fn map_view(replay: &Replay) -> MapView {
    let marks = map_marks(replay);
    let seconds = |at: Option<GameLoop>| at.map(GameLoop::as_seconds);
    MapView {
        cache_handles: replay.map_record.cache_handles.clone(),
        bounds: bounds(&marks),
        structures: marks
            .structures
            .iter()
            .map(|mark| StructureView {
                player_id: mark.owner,
                x: mark.point.x,
                y: mark.point.y,
                size: mark.footprint,
                started_seconds: mark.started.as_seconds(),
                finished_seconds: seconds(mark.finished),
                ended_seconds: seconds(mark.ended),
            })
            .collect(),
        units: marks
            .units
            .iter()
            .map(|track| UnitView {
                player_id: track.owner,
                is_worker: track.is_worker,
                sightings: track
                    .sightings
                    .iter()
                    .map(|(at, point)| (at.as_seconds(), point.x, point.y))
                    .collect(),
                ended_seconds: seconds(track.ended),
                was_killed: track.was_killed,
            })
            .collect(),
        resources: marks
            .resources
            .iter()
            .map(|mark| ResourceView {
                x: mark.point.x,
                y: mark.point.y,
                is_gas: mark.is_gas,
                ended_seconds: seconds(mark.ended),
            })
            .collect(),
    }
}

fn bounds(marks: &MapMarks) -> AreaView {
    let points = marks
        .resources
        .iter()
        .map(|mark| mark.point)
        .chain(marks.structures.iter().map(|mark| mark.point))
        .chain(
            marks
                .units
                .iter()
                .flat_map(|track| track.sightings.iter().map(|(_, point)| *point)),
        );
    let (mut low, mut high) = (
        MapPoint {
            x: u8::MAX,
            y: u8::MAX,
        },
        MapPoint { x: 0, y: 0 },
    );
    for point in points {
        (low.x, low.y) = (low.x.min(point.x), low.y.min(point.y));
        (high.x, high.y) = (high.x.max(point.x), high.y.max(point.y));
    }
    if low.x > high.x {
        // Nothing seen: any square will do.
        (low, high) = (MapPoint { x: 0, y: 0 }, MapPoint { x: 1, y: 1 });
    }
    AreaView {
        left: u32::from(low.x.saturating_sub(BOUNDS_MARGIN)),
        bottom: u32::from(low.y.saturating_sub(BOUNDS_MARGIN)),
        right: u32::from(high.x.saturating_add(BOUNDS_MARGIN)),
        top: u32::from(high.y.saturating_add(BOUNDS_MARGIN)),
    }
}

/// The map's minimap image as bytes, without JSON: six little-endian u32s (width, height, and
/// the playable area's left, bottom, right and top cells), then the RGBA pixels row by row from
/// the top. Empty when no cache on this computer has the map.
#[tauri::command]
pub async fn map_image(
    library: State<'_, Library>,
    cache_handles: Vec<String>,
) -> Result<Response, String> {
    let handles: Vec<String> = cache_handles
        .into_iter()
        .filter(|handle| is_cache_hash(handle))
        .collect();
    let starcraft_dirs: Vec<_> = {
        let store = library.store.lock().map_err(|error| error.to_string())?;
        crate::accounts::find(&store, library.documents_dir.as_deref())
            .map_err(|error| error.to_string())?
            .starcraft_dirs
            .into_iter()
            .map(|dir| dir.path)
            .collect()
    };
    let image = read_map_image(&map_cache_dirs(&starcraft_dirs), &handles);
    Ok(Response::new(
        image.map_or_else(Vec::new, |image| image_bytes(&image)),
    ))
}

fn is_cache_hash(handle: &str) -> bool {
    handle.len() == CACHE_HASH_HEX_LEN && handle.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn image_bytes(image: &MapImage) -> Vec<u8> {
    let area = image.playable;
    let header = [
        image.width,
        image.height,
        area.left,
        area.bottom,
        area.right,
        area.top,
    ];
    let mut bytes = Vec::with_capacity(header.len() * 4 + image.pixels.len());
    for value in header {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&image.pixels);
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_analysis::{ResourceMark, StructureMark};
    use sc2_model::PlayableArea;

    #[test]
    fn bounds_cover_everything_seen_with_a_margin() {
        let marks = MapMarks {
            resources: vec![ResourceMark {
                point: MapPoint { x: 3, y: 40 },
                is_gas: false,
                ended: None,
            }],
            structures: vec![StructureMark {
                owner: 1,
                point: MapPoint { x: 120, y: 90 },
                footprint: 5,
                started: GameLoop(0),
                finished: None,
                ended: None,
            }],
            units: vec![],
        };
        assert_eq!(
            bounds(&marks),
            AreaView {
                left: 0,
                bottom: 34,
                right: 126,
                top: 96
            }
        );
    }

    #[test]
    fn only_hex_hashes_reach_the_file_system() {
        assert!(is_cache_hash(&"ab".repeat(32)));
        assert!(!is_cache_hash(&format!("../{}", "a".repeat(61))));
        assert!(!is_cache_hash("abc"));
    }

    #[test]
    fn image_bytes_start_with_their_header() {
        let image = MapImage {
            width: 1,
            height: 1,
            pixels: vec![1, 2, 3, 255],
            playable: PlayableArea {
                left: 10,
                bottom: 20,
                right: 30,
                top: 40,
            },
        };
        let bytes = image_bytes(&image);
        assert_eq!(bytes.len(), 28);
        assert_eq!(&bytes[8..12], &10u32.to_le_bytes());
        assert_eq!(&bytes[24..], &[1, 2, 3, 255]);
    }
}
