//! The map's minimap image, from the map file Battle.net keeps in its cache once the game has
//! downloaded the map (`Cache/<2 hex>/<2 hex>/<hash>.s2ma`). Maps never played or watched on
//! this computer are not there.

use s2protocol::cache_handles::map_info::MapInfo;
use s2protocol::cache_handles::minimap::Minimap;
use s2protocol::cache_handles::{
    CACHE_MPQ_ARCHIVE_EXTENSION, CacheCollection, MAP_INFO_FILE_NAME, MINIMAP_FILE_NAME,
};
use sc2_model::{MapImage, PlayableArea};
use std::path::{Path, PathBuf};

/// The image of the map among `cache_handles` (a replay's [`sc2_model::MapRecord`]), from the
/// first of `cache_dirs` that has it. `None` when no cache has the map, or its image can't be
/// read: the page then draws the map without it.
pub fn read_map_image(cache_dirs: &[PathBuf], cache_handles: &[String]) -> Option<MapImage> {
    // The map comes after the mods it depends on, usually last.
    cache_handles.iter().rev().find_map(|hash| {
        let file = cache_file(cache_dirs, hash)?;
        image_from_file(&file, hash)
    })
}

fn cache_file(cache_dirs: &[PathBuf], hash: &str) -> Option<PathBuf> {
    let (first, second) = (hash.get(0..2)?, hash.get(2..4)?);
    let name = format!("{hash}.{CACHE_MPQ_ARCHIVE_EXTENSION}");
    cache_dirs
        .iter()
        .map(|dir| dir.join(first).join(second).join(&name))
        .find(|file| file.is_file())
}

/// `None` for a file that is not a map (a mod has no map info) or can't be decoded.
fn image_from_file(file: &Path, hash: &str) -> Option<MapImage> {
    let mut collection = CacheCollection::new(file.parent()?.to_string_lossy().into_owned());
    collection.add_cache_ids(&[hash.to_owned()]);
    let ids = [hash];
    let (_, info) = collection
        .try_get_sector_content_from_collection(&ids, MAP_INFO_FILE_NAME)
        .ok()?;
    let (_, info) = MapInfo::parse(hash.to_owned(), &info).ok()?;
    let (_, tga) = collection
        .try_get_sector_content_from_collection(&ids, MINIMAP_FILE_NAME)
        .ok()?;
    let minimap = Minimap::parse(hash.to_owned(), &tga)
        .ok()?
        .crop_to_playable(&info);
    let cell = |value: usize| u32::try_from(value).ok();
    Some(MapImage {
        width: minimap.width,
        height: minimap.height,
        pixels: minimap.pixels,
        playable: PlayableArea {
            left: cell(info.cell_left)?,
            bottom: cell(info.cell_bottom)?,
            right: cell(info.cell_right)?,
            top: cell(info.cell_top)?,
        },
    })
}
