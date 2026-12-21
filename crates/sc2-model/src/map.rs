//! Where things were on the map beyond where they were created ([`crate::UnitLife::position`]),
//! and which map files draw it.

use crate::{GameLoop, MapPoint, UnitTag};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MapRecord {
    /// The map's files in Battle.net's cache, as hex hashes (the file names without `.s2ma`).
    /// The map's own file is one of them; the others are mods and dependencies.
    pub cache_handles: Vec<String>,
    /// In game order.
    pub sightings: Vec<Sighting>,
}

/// A unit seen at a place after its creation: the replay samples units that dealt or took
/// damage (~every 11 s), and records where each unit died (a sighting at its `died_at`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sighting {
    pub at: GameLoop,
    pub tag: UnitTag,
    pub point: MapPoint,
}

/// The map's minimap as the game draws it, cropped to the playable area.
#[derive(Debug, Clone, PartialEq)]
pub struct MapImage {
    pub width: u32,
    pub height: u32,
    /// RGBA, 4 bytes a pixel, row by row from the top (the highest y) left.
    pub pixels: Vec<u8>,
    /// The cells the image covers.
    pub playable: PlayableArea,
}

/// The playable part of a map in cells, as unit positions count them: x from `left` to
/// `right`, y from `bottom` to `top`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayableArea {
    pub left: u32,
    pub bottom: u32,
    pub right: u32,
    pub top: u32,
}
