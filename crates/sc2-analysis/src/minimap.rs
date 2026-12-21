//! What the game page's minimap draws: each structure where it stood, each unit wherever the
//! replay saw it (where it appeared, in position samples during fights, where it died), and the
//! mineral fields and geysers. Armies are not recorded between fights, so the page shows units
//! only near a sighting.

use crate::game_state::{is_shown, is_structure, shown_name};
use crate::unit_spans::WORKERS;
use sc2_model::{GameLoop, MapPoint, Replay, UnitLife, UnitTag};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MapMarks {
    pub structures: Vec<StructureMark>,
    pub units: Vec<UnitTrack>,
    pub resources: Vec<ResourceMark>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructureMark {
    pub owner: u8,
    /// Its centre.
    pub point: MapPoint,
    /// Cells per side.
    pub footprint: u8,
    /// When construction began.
    pub started: GameLoop,
    /// `None` if it never finished.
    pub finished: Option<GameLoop>,
    /// `None` if it stood to the end.
    pub ended: Option<GameLoop>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UnitTrack {
    pub owner: u8,
    pub is_worker: bool,
    /// Where it was seen, in time order, starting where it appeared; a death is the last.
    pub sightings: Vec<(GameLoop, MapPoint)>,
    /// `None` if it lived to the end.
    pub ended: Option<GameLoop>,
    /// It ended killed, rather than consumed by a morph (a Drone into a structure) or expiring.
    pub was_killed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResourceMark {
    pub point: MapPoint,
    pub is_gas: bool,
    /// When it was mined out (minerals) or left the map; `None` if it lasted.
    pub ended: Option<GameLoop>,
}

/// Town halls are 5 × 5 cells; most structures are 3 × 3.
const TOWN_HALLS: &[&str] = &[
    "Nexus",
    "CommandCenter",
    "OrbitalCommand",
    "PlanetaryFortress",
    "Hatchery",
    "Lair",
    "Hive",
];
const SMALL_STRUCTURES: &[&str] = &[
    "Pylon",
    "SupplyDepot",
    "PhotonCannon",
    "ShieldBattery",
    "MissileTurret",
    "SensorTower",
    "SpineCrawler",
    "SporeCrawler",
    "DarkShrine",
    "Reactor",
    "TechLab",
    "BarracksReactor",
    "BarracksTechLab",
    "FactoryReactor",
    "FactoryTechLab",
    "StarportReactor",
    "StarportTechLab",
];
const TINY_STRUCTURES: &[&str] = &["CreepTumor", "CreepTumorBurrowed", "CreepTumorQueen"];
const TOWN_HALL_CELLS: u8 = 5;
const STRUCTURE_CELLS: u8 = 3;
const SMALL_STRUCTURE_CELLS: u8 = 2;
const TINY_STRUCTURE_CELLS: u8 = 1;
/// Resource names vary by map and kind ("RichMineralField750", "PurifierVespeneGeyser").
const MINERAL_MARK: &str = "MineralField";
const GEYSER_MARK: &str = "Geyser";

pub fn map_marks(replay: &Replay) -> MapMarks {
    let mut sightings: HashMap<UnitTag, Vec<(GameLoop, MapPoint)>> = HashMap::new();
    for sighting in &replay.map_record.sightings {
        sightings
            .entry(sighting.tag)
            .or_default()
            .push((sighting.at, sighting.point));
    }
    let is_player = |owner: u8| {
        replay
            .players
            .iter()
            .any(|player| player.player_id == owner)
    };
    let mut marks = MapMarks::default();
    for unit in &replay.units {
        if let Some(resource) = resource_mark(unit) {
            marks.resources.push(resource);
            continue;
        }
        if !is_player(unit.owner) {
            continue;
        }
        let name = shown_name(&unit.unit_type);
        if is_structure(&name) {
            marks.structures.push(structure_mark(unit, &name));
        } else if is_shown(&name) || WORKERS.contains(&name.as_str()) {
            let seen_later = sightings.remove(&unit.tag).unwrap_or_default();
            marks.units.push(unit_track(unit, &name, seen_later));
        }
    }
    marks
}

fn resource_mark(unit: &UnitLife) -> Option<ResourceMark> {
    let is_gas = unit.unit_type.contains(GEYSER_MARK);
    (is_gas || unit.unit_type.contains(MINERAL_MARK)).then_some(ResourceMark {
        point: unit.position,
        is_gas,
        ended: unit.died_at,
    })
}

fn structure_mark(unit: &UnitLife, name: &str) -> StructureMark {
    StructureMark {
        owner: unit.owner,
        point: unit.position,
        footprint: footprint(name),
        started: unit.created_at,
        finished: unit.completed_at,
        ended: unit.died_at,
    }
}

fn footprint(name: &str) -> u8 {
    if TOWN_HALLS.contains(&name) {
        TOWN_HALL_CELLS
    } else if SMALL_STRUCTURES.contains(&name) {
        SMALL_STRUCTURE_CELLS
    } else if TINY_STRUCTURES.contains(&name) {
        TINY_STRUCTURE_CELLS
    } else {
        STRUCTURE_CELLS
    }
}

fn unit_track(unit: &UnitLife, name: &str, seen_later: Vec<(GameLoop, MapPoint)>) -> UnitTrack {
    let mut sightings = vec![(unit.created_at, unit.position)];
    sightings.extend(seen_later);
    UnitTrack {
        owner: unit.owner,
        is_worker: WORKERS.contains(&name),
        sightings,
        ended: unit.died_at,
        was_killed: unit.killed_by.is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_model::{GameResult, MapRecord, Player, Race, Sighting, ToonHandle};

    fn point(x: u8, y: u8) -> MapPoint {
        MapPoint { x, y }
    }

    fn unit(tag: u32, owner: u8, unit_type: &str, at: u32, died: Option<u32>) -> UnitLife {
        UnitLife {
            tag: UnitTag(tag),
            owner,
            unit_type: unit_type.into(),
            position: point(10, 20),
            created_at: GameLoop(at),
            completed_at: Some(GameLoop(at + 100)),
            died_at: died.map(GameLoop),
            killed_by: None,
            killer: None,
            creator: None,
            type_changes: vec![],
        }
    }

    fn player(player_id: u8) -> Player {
        Player {
            player_id,
            user_id: None,
            name: format!("p{player_id}"),
            clan_tag: None,
            race: Race::Protoss,
            result: GameResult::Win,
            team: player_id,
            toon: ToonHandle {
                region: 2,
                realm: 1,
                id: u64::from(player_id),
            },
            is_human: true,
            mmr: None,
        }
    }

    fn replay(units: Vec<UnitLife>, sightings: Vec<Sighting>) -> Replay {
        Replay {
            map: "Test".into(),
            ended_at_unix: 0,
            game_build: 0,
            duration: GameLoop::from_seconds(600.0),
            players: vec![player(1), player(2)],
            builds: vec![],
            stats: vec![],
            units,
            commands: vec![],
            actions: vec![],
            map_record: MapRecord {
                cache_handles: vec![],
                sightings,
            },
        }
    }

    #[test]
    fn marks_structures_units_and_resources() {
        let units = vec![
            unit(1, 1, "Nexus", 0, None),
            unit(2, 1, "SupplyDepotLowered", 50, Some(900)),
            unit(3, 2, "Stalker", 300, Some(800)),
            unit(4, 2, "Probe", 10, None),
            unit(5, 0, "RichMineralField750", 0, Some(5000)),
            unit(6, 0, "PurifierVespeneGeyser", 0, None),
            unit(7, 0, "DestructibleRockEx16x6", 0, None),
            unit(8, 1, "Larva", 0, None),
        ];
        let sightings = vec![
            Sighting {
                at: GameLoop(500),
                tag: UnitTag(3),
                point: point(60, 70),
            },
            Sighting {
                at: GameLoop(800),
                tag: UnitTag(3),
                point: point(64, 72),
            },
        ];
        let marks = map_marks(&replay(units, sightings));

        let footprints: Vec<(u8, u8)> = marks
            .structures
            .iter()
            .map(|mark| (mark.owner, mark.footprint))
            .collect();
        assert_eq!(footprints, [(1, 5), (1, 2)], "a lowered depot is a depot");
        assert_eq!(marks.structures[1].ended, Some(GameLoop(900)));

        assert_eq!(marks.units.len(), 2, "larvae are left out");
        let stalker = &marks.units[0];
        assert_eq!(
            stalker.sightings,
            [
                (GameLoop(300), point(10, 20)),
                (GameLoop(500), point(60, 70)),
                (GameLoop(800), point(64, 72)),
            ]
        );
        assert_eq!(
            (
                stalker.owner,
                stalker.is_worker,
                stalker.ended,
                stalker.was_killed
            ),
            (2, false, Some(GameLoop(800)), false)
        );
        assert!(marks.units[1].is_worker);

        let resources: Vec<(bool, Option<GameLoop>)> = marks
            .resources
            .iter()
            .map(|mark| (mark.is_gas, mark.ended))
            .collect();
        assert_eq!(resources, [(false, Some(GameLoop(5000))), (true, None)]);
    }
}
