//! Labels for how a player opened (proxies, rushes, expansion and tech choices), each
//! with the evidence behind it, so games can be tagged and filtered.
//!
//! Distances are in map cells. Thresholds come from 70 ladder and 59 pro 1v1 replays:
//! mains are ~150 apart, naturals 23–35 from their main, thirds ~60, and every proxy
//! production building found was 80+ cells from its owner's main.

use crate::build_draft::readable_name;
use sc2_model::{BuildStepKind, GameLoop, MapPoint, Race, Replay, UnitLife};

#[derive(Debug, Clone, PartialEq)]
pub struct OpeningTag {
    pub name: String,
    /// When the evidence happened, e.g. the proxy's start.
    pub at: GameLoop,
    /// Readable evidence, e.g. "Gateway at 0:50, 105 cells from their main".
    pub detail: String,
}

pub const PROXY: &str = "Proxy";
pub const PROXY_HATCHERY: &str = "Proxy Hatchery";
pub const CANNON_RUSH: &str = "Cannon rush";
pub const BUNKER_RUSH: &str = "Bunker rush";
pub const SPINE_RUSH: &str = "Spine rush";
pub const EARLY_POOL: &str = "Early pool";
pub const ONE_BASE: &str = "One base";
pub const NEXUS_FIRST: &str = "Nexus first";
pub const CC_FIRST: &str = "CC first";
pub const RAX_EXPAND: &str = "Rax expand";
pub const FACTORY_EXPAND: &str = "Factory expand";
pub const POOL_FIRST: &str = "Pool first";
pub const HATCH_FIRST: &str = "Hatch first";
pub const THREE_HATCH_BEFORE_POOL: &str = "3 Hatch before pool";
pub const ONE_ONE_ONE: &str = "1-1-1";
pub const THREE_RAX: &str = "3-Rax";
pub const STARGATE: &str = "Stargate";
pub const ROBO: &str = "Robo";
pub const TWILIGHT: &str = "Twilight";
pub const DARK_SHRINE: &str = "Dark Shrine";
pub const BLINK: &str = "Blink";
pub const CHARGE: &str = "Charge";
pub const GLAIVES: &str = "Glaives";
pub const EARLY_ROACH_WARREN: &str = "Early Roach Warren";
pub const EARLY_BANELING_NEST: &str = "Early Baneling Nest";
pub const FAST_LAIR: &str = "Fast Lair";

const TOWN_HALLS: &[&str] = &["Nexus", "CommandCenter", "Hatchery"];
const PROXY_PRODUCTION: &[&str] = &[
    "Gateway",
    "Barracks",
    "Factory",
    "Starport",
    "RoboticsFacility",
    "Stargate",
];
/// Rushing structures and the tag each gets near the enemy.
const RUSH_STRUCTURES: &[(&str, &str)] = &[
    ("Hatchery", PROXY_HATCHERY),
    ("PhotonCannon", CANNON_RUSH),
    ("Bunker", BUNKER_RUSH),
    ("SpineCrawler", SPINE_RUSH),
];
const PROTOSS_TECH: &[(&str, &str)] = &[
    ("Stargate", STARGATE),
    ("RoboticsFacility", ROBO),
    ("TwilightCouncil", TWILIGHT),
];
const TWILIGHT_RESEARCH: &[(&str, &str)] = &[
    ("BlinkTech", BLINK),
    ("Charge", CHARGE),
    ("AdeptPiercingAttack", GLAIVES),
];

/// Structures started up to here are the opening.
const OPENING_END_SECONDS: f64 = 240.0;
/// Farther than a third base, which was ~60 cells from the main.
const PROXY_MIN_DISTANCE: f64 = 70.0;
/// Within reach of the enemy's main or natural; rushes were 9–37 cells from it.
const RUSH_MAX_ENEMY_DISTANCE: f64 = 45.0;
/// A 14 pool or earlier; a standard pool starts after ~1:00.
const EARLY_POOL_SECONDS: f64 = 45.0;
/// Standard Roach Warrens started after 3:15 in the sample; Baneling Nests before 3:00 are ling-bane openers.
const EARLY_ZERG_TECH_SECONDS: f64 = 180.0;
const FAST_LAIR_SECONDS: f64 = 240.0;
const DARK_SHRINE_SECONDS: f64 = 300.0;
/// Research that finishes this early was the opening's plan, not a later addition.
const EARLY_RESEARCH_SECONDS: f64 = 360.0;
const THREE_RAX_SECONDS: f64 = 210.0;
const THREE_RAX_COUNT: usize = 3;

/// Opening tags for one player, earliest first, one per tag name. Empty when the player
/// has no starting town hall (e.g. not a player in the replay).
pub fn opening_tags(replay: &Replay, player_id: u8) -> Vec<OpeningTag> {
    let Some(context) = Context::new(replay, player_id) else {
        return Vec::new();
    };
    let mut tags = context.placement_tags();
    tags.extend(context.expansion_tags());
    tags.extend(match context.race {
        Race::Protoss => context.protoss_tags(replay),
        Race::Terran => context.terran_tags(),
        Race::Zerg => context.zerg_tags(),
        _ => Vec::new(),
    });
    tags.sort_by_key(|tag| tag.at);
    let mut seen = std::collections::HashSet::new();
    tags.retain(|tag| seen.insert(tag.name.clone()));
    tags
}

struct Context<'a> {
    race: Race,
    game_end: GameLoop,
    own_main: MapPoint,
    enemy_mains: Vec<MapPoint>,
    starting_hall: &'a UnitLife,
    /// Structures the player started up to the latest cut-off, in start order.
    structures: Vec<&'a UnitLife>,
}

impl<'a> Context<'a> {
    fn new(replay: &'a Replay, player_id: u8) -> Option<Self> {
        let player = replay.players.iter().find(|p| p.player_id == player_id)?;
        let own_hall = starting_hall(replay, player_id)?;
        let enemy_mains = replay
            .players
            .iter()
            .filter(|other| other.team != player.team)
            .filter_map(|other| starting_hall(replay, other.player_id))
            .map(|hall| hall.position)
            .collect();
        let latest = GameLoop::from_seconds(DARK_SHRINE_SECONDS);
        let structures = replay
            .units
            .iter()
            .filter(|unit| unit.owner == player_id && !std::ptr::eq(*unit, own_hall))
            // Trained units are complete on creation; structures are not.
            .filter(|unit| unit.completed_at != Some(unit.created_at))
            .filter(|unit| unit.created_at <= latest)
            .collect();
        Some(Self {
            race: player.race,
            game_end: replay.duration,
            own_main: own_hall.position,
            enemy_mains,
            starting_hall: own_hall,
            structures,
        })
    }

    fn distance_from_main(&self, unit: &UnitLife) -> f64 {
        unit.position.distance_to(self.own_main)
    }

    /// Distance to the nearest enemy main; `None` without known enemies.
    fn distance_from_enemy(&self, unit: &UnitLife) -> Option<f64> {
        self.enemy_mains
            .iter()
            .map(|main| unit.position.distance_to(*main))
            .min_by(f64::total_cmp)
    }

    /// Far from home and nearer an enemy than its own main.
    fn is_forward(&self, unit: &UnitLife) -> bool {
        let own = self.distance_from_main(unit);
        own >= PROXY_MIN_DISTANCE
            && self
                .distance_from_enemy(unit)
                .is_some_and(|enemy| enemy < own)
    }

    fn is_at_enemy(&self, unit: &UnitLife) -> bool {
        self.is_forward(unit)
            && self
                .distance_from_enemy(unit)
                .is_some_and(|enemy| enemy <= RUSH_MAX_ENEMY_DISTANCE)
    }

    /// Structures started during the opening.
    fn opening(&self) -> impl Iterator<Item = &'a UnitLife> + '_ {
        let end = GameLoop::from_seconds(OPENING_END_SECONDS);
        self.structures
            .iter()
            .copied()
            .filter(move |unit| unit.created_at <= end)
    }

    fn first(&self, unit_type: &str) -> Option<&'a UnitLife> {
        self.opening().find(|unit| unit.unit_type == unit_type)
    }

    /// Town halls taken as bases; proxy Hatcheries do not count.
    fn expansions(&self) -> impl Iterator<Item = &'a UnitLife> + '_ {
        self.opening()
            .filter(|unit| TOWN_HALLS.contains(&unit.unit_type.as_str()) && !self.is_at_enemy(unit))
    }

    fn placement_tags(&self) -> Vec<OpeningTag> {
        let mut tags = Vec::new();
        for unit in self.opening() {
            if PROXY_PRODUCTION.contains(&unit.unit_type.as_str()) && self.is_forward(unit) {
                tags.push(self.placement_tag(PROXY, unit));
            }
            let rush = RUSH_STRUCTURES
                .iter()
                .find(|(unit_type, _)| *unit_type == unit.unit_type);
            if let Some((_, name)) = rush
                && self.is_at_enemy(unit)
            {
                tags.push(self.placement_tag(name, unit));
            }
        }
        tags
    }

    fn placement_tag(&self, name: &str, unit: &UnitLife) -> OpeningTag {
        let detail = format!(
            "{} at {}, {:.0} cells from their main, {:.0} from the enemy's",
            readable_name(&unit.unit_type),
            unit.created_at,
            self.distance_from_main(unit),
            self.distance_from_enemy(unit).unwrap_or_default(),
        );
        tag(name, unit.created_at, detail)
    }

    fn expansion_tags(&self) -> Vec<OpeningTag> {
        let expansion = self.expansions().next();
        let Some(expansion) = expansion else {
            let end = GameLoop::from_seconds(OPENING_END_SECONDS);
            // A game over before then says nothing about the plan.
            if self.game_end <= end {
                return Vec::new();
            }
            return vec![tag(ONE_BASE, end, format!("No second base by {end}"))];
        };
        let first_production = match self.race {
            Race::Protoss => self.first("Gateway"),
            Race::Terran => self.first("Barracks"),
            Race::Zerg => self.first("SpawningPool"),
            _ => None,
        };
        let name = match self.race {
            Race::Protoss => NEXUS_FIRST,
            Race::Terran => CC_FIRST,
            Race::Zerg => HATCH_FIRST,
            _ => return Vec::new(),
        };
        let is_before_production = |unit: &UnitLife| {
            first_production.is_none_or(|production| unit.created_at < production.created_at)
        };
        if is_before_production(expansion) {
            // The rarer, greedier plan replaces Hatch first rather than adding to it.
            let third = self
                .expansions()
                .nth(1)
                .filter(|unit| is_before_production(unit));
            if let (Race::Zerg, Some(third)) = (self.race, third) {
                let detail = format!(
                    "Third Hatchery at {}, before a Spawning Pool",
                    third.created_at
                );
                return vec![tag(THREE_HATCH_BEFORE_POOL, third.created_at, detail)];
            }
            let detail = format!(
                "{} at {}",
                readable_name(&expansion.unit_type),
                expansion.created_at
            );
            return vec![tag(name, expansion.created_at, detail)];
        }
        Vec::new()
    }

    fn protoss_tags(&self, replay: &Replay) -> Vec<OpeningTag> {
        let mut tags = Vec::new();
        let first_tech = self.opening().find_map(|unit| {
            PROTOSS_TECH
                .iter()
                .find(|(unit_type, _)| *unit_type == unit.unit_type)
                .map(|(_, name)| (unit, *name))
        });
        if let Some((unit, name)) = first_tech {
            let detail = format!(
                "{} at {}, the first tech building",
                readable_name(&unit.unit_type),
                unit.created_at
            );
            tags.push(tag(name, unit.created_at, detail));
        }
        if let Some(unit) = self.started_before("DarkShrine", DARK_SHRINE_SECONDS) {
            tags.push(started_tag(DARK_SHRINE, unit));
        }
        let researched = replay
            .build_of(self.starting_hall.owner)
            .into_iter()
            .flat_map(|build| &build.steps)
            .filter(|step| step.kind == BuildStepKind::Researched)
            .filter(|step| step.at <= GameLoop::from_seconds(EARLY_RESEARCH_SECONDS));
        for step in researched {
            if let Some((_, name)) = TWILIGHT_RESEARCH
                .iter()
                .find(|(research, _)| *research == step.name)
            {
                tags.push(tag(
                    name,
                    step.at,
                    format!("{name} finished at {}", step.at),
                ));
            }
        }
        tags
    }

    fn terran_tags(&self) -> Vec<OpeningTag> {
        let mut tags = Vec::new();
        let expansion = self.expansions().next().map(|unit| unit.created_at);
        let barracks = self.first("Barracks");
        let factory = self.first("Factory");
        let starport = self.first("Starport");
        if let (Some(barracks), Some(cc)) = (barracks, expansion)
            && barracks.created_at < cc
            && factory.is_none_or(|factory| cc < factory.created_at)
        {
            tags.push(tag(
                RAX_EXPAND,
                cc,
                format!("Command Center at {cc}, before a Factory"),
            ));
        }
        // The usual Reaper, 2 gas, Factory, CC; a Starport before the CC makes it 1-1-1 instead.
        if let (Some(barracks), Some(factory), Some(cc)) = (barracks, factory, expansion)
            && barracks.created_at < factory.created_at
            && factory.created_at < cc
            && starport.is_none_or(|starport| cc < starport.created_at)
        {
            tags.push(tag(
                FACTORY_EXPAND,
                cc,
                format!("Factory at {}, Command Center at {cc}", factory.created_at),
            ));
        }
        if let (Some(_), Some(_), Some(starport)) = (barracks, factory, starport)
            && expansion.is_none_or(|cc| starport.created_at < cc)
        {
            tags.push(tag(
                ONE_ONE_ONE,
                starport.created_at,
                format!("Starport at {} before a second base", starport.created_at),
            ));
        }
        let rax_end = GameLoop::from_seconds(THREE_RAX_SECONDS);
        let early_rax: Vec<&UnitLife> = self
            .opening()
            .filter(|unit| unit.unit_type == "Barracks" && unit.created_at <= rax_end)
            .collect();
        if let Some(third) = early_rax.get(THREE_RAX_COUNT - 1) {
            tags.push(tag(
                THREE_RAX,
                third.created_at,
                format!("Third Barracks at {}", third.created_at),
            ));
        }
        tags
    }

    fn zerg_tags(&self) -> Vec<OpeningTag> {
        let mut tags = Vec::new();
        if let Some(pool) = self.first("SpawningPool") {
            if pool.created_at <= GameLoop::from_seconds(EARLY_POOL_SECONDS) {
                tags.push(started_tag(EARLY_POOL, pool));
            } else if self
                .expansions()
                .next()
                .is_none_or(|hatchery| pool.created_at < hatchery.created_at)
            {
                tags.push(tag(
                    POOL_FIRST,
                    pool.created_at,
                    format!(
                        "Spawning Pool at {}, before a second Hatchery",
                        pool.created_at
                    ),
                ));
            }
        }
        if let Some(unit) = self.started_before("RoachWarren", EARLY_ZERG_TECH_SECONDS) {
            tags.push(started_tag(EARLY_ROACH_WARREN, unit));
        }
        if let Some(unit) = self.started_before("BanelingNest", EARLY_ZERG_TECH_SECONDS) {
            tags.push(started_tag(EARLY_BANELING_NEST, unit));
        }
        let lair = self
            .starting_hall
            .type_changes
            .iter()
            .find(|(_, unit_type)| unit_type == "Lair")
            .filter(|(at, _)| *at <= GameLoop::from_seconds(FAST_LAIR_SECONDS));
        if let Some((at, _)) = lair {
            tags.push(tag(FAST_LAIR, *at, format!("Lair at {at}")));
        }
        tags
    }

    /// Also looks past the opening, for tech that still counts as early after 4:00.
    fn started_before(&self, unit_type: &str, seconds: f64) -> Option<&'a UnitLife> {
        self.structures
            .iter()
            .copied()
            .find(|unit| unit.unit_type == unit_type)
            .filter(|unit| unit.created_at <= GameLoop::from_seconds(seconds))
    }
}

fn starting_hall(replay: &Replay, player_id: u8) -> Option<&UnitLife> {
    replay
        .units
        .iter()
        .find(|unit| unit.owner == player_id && TOWN_HALLS.contains(&unit.unit_type.as_str()))
}

fn tag(name: &str, at: GameLoop, detail: String) -> OpeningTag {
    OpeningTag {
        name: name.to_owned(),
        at,
        detail,
    }
}

fn started_tag(name: &str, unit: &UnitLife) -> OpeningTag {
    tag(
        name,
        unit.created_at,
        format!("{} at {}", readable_name(&unit.unit_type), unit.created_at),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_model::{BuildStep, GameResult, Player, PlayerBuild, ToonHandle, UnitTag};

    const PLAYER: u8 = 1;
    const ENEMY: u8 = 2;
    const OWN_MAIN: MapPoint = MapPoint { x: 30, y: 30 };
    const ENEMY_MAIN: MapPoint = MapPoint { x: 130, y: 130 };
    /// Where the player's natural would be.
    const NATURAL: MapPoint = MapPoint { x: 50, y: 40 };
    /// 105 cells from the player's main, 36 from the enemy's.
    const NEAR_ENEMY: MapPoint = MapPoint { x: 105, y: 105 };
    const GAME_LENGTH_SECONDS: f64 = 600.0;

    fn player(player_id: u8, race: Race) -> Player {
        Player {
            player_id,
            user_id: None,
            name: format!("p{player_id}"),
            clan_tag: None,
            race,
            result: GameResult::Undecided,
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

    fn structure(owner: u8, unit_type: &str, seconds: f64, position: MapPoint) -> UnitLife {
        UnitLife {
            tag: UnitTag(0),
            owner,
            unit_type: unit_type.into(),
            position,
            created_at: GameLoop::from_seconds(seconds),
            completed_at: None,
            died_at: None,
            killed_by: None,
            killer: None,
            creator: None,
            type_changes: Vec::new(),
        }
    }

    /// A 1v1 where both start with a town hall, then the player's `structures`.
    fn replay(race: Race, hall: &str, structures: Vec<UnitLife>) -> Replay {
        let mut units = vec![
            structure(PLAYER, hall, 0.0, OWN_MAIN),
            structure(ENEMY, "Nexus", 0.0, ENEMY_MAIN),
        ];
        units.extend(structures);
        Replay {
            map: "Test".into(),
            ended_at_unix: 0,
            game_build: 0,
            duration: GameLoop::from_seconds(GAME_LENGTH_SECONDS),
            players: vec![player(PLAYER, race), player(ENEMY, Race::Protoss)],
            builds: vec![],
            stats: vec![],
            units,
            commands: vec![],
            actions: vec![],
            map_record: Default::default(),
        }
    }

    fn names(replay: &Replay) -> Vec<String> {
        opening_tags(replay, PLAYER)
            .into_iter()
            .map(|tag| tag.name)
            .collect()
    }

    #[test]
    fn proxy_and_cannon_rush_near_the_enemy() {
        let game = replay(
            Race::Protoss,
            "Nexus",
            vec![
                structure(PLAYER, "Pylon", 30.0, NEAR_ENEMY),
                structure(PLAYER, "Gateway", 50.0, NEAR_ENEMY),
                structure(PLAYER, "PhotonCannon", 90.0, NEAR_ENEMY),
                structure(PLAYER, "Nexus", 300.0, NATURAL),
            ],
        );
        let tags = opening_tags(&game, PLAYER);
        assert_eq!(
            tags.iter().map(|tag| tag.name.as_str()).collect::<Vec<_>>(),
            [PROXY, CANNON_RUSH, ONE_BASE]
        );
        assert_eq!(
            tags[0].detail,
            "Gateway at 0:50, 106 cells from their main, 35 from the enemy's"
        );
    }

    #[test]
    fn home_structures_and_a_lone_forward_pylon_are_not_proxies() {
        let game = replay(
            Race::Protoss,
            "Nexus",
            vec![
                structure(PLAYER, "Gateway", 40.0, OWN_MAIN),
                structure(PLAYER, "Nexus", 85.0, NATURAL),
                structure(PLAYER, "Pylon", 130.0, NEAR_ENEMY),
                structure(PLAYER, "Stargate", 145.0, OWN_MAIN),
                structure(PLAYER, "TwilightCouncil", 150.0, OWN_MAIN),
            ],
        );
        assert_eq!(names(&game), [STARGATE]);
    }

    #[test]
    fn short_games_are_not_one_base() {
        let mut game = replay(Race::Protoss, "Nexus", vec![]);
        game.duration = GameLoop::from_seconds(200.0);
        assert!(names(&game).is_empty());
    }

    #[test]
    fn terran_expansion_order() {
        let rax_expand = replay(
            Race::Terran,
            "CommandCenter",
            vec![
                structure(PLAYER, "Barracks", 40.0, OWN_MAIN),
                structure(PLAYER, "CommandCenter", 100.0, NATURAL),
                structure(PLAYER, "Factory", 130.0, OWN_MAIN),
            ],
        );
        assert_eq!(names(&rax_expand), [RAX_EXPAND]);
        let one_one_one = replay(
            Race::Terran,
            "CommandCenter",
            vec![
                structure(PLAYER, "Barracks", 40.0, OWN_MAIN),
                structure(PLAYER, "Factory", 105.0, OWN_MAIN),
                structure(PLAYER, "Starport", 150.0, OWN_MAIN),
                structure(PLAYER, "CommandCenter", 160.0, NATURAL),
            ],
        );
        assert_eq!(names(&one_one_one), [ONE_ONE_ONE]);
        let factory_expand = replay(
            Race::Terran,
            "CommandCenter",
            vec![
                structure(PLAYER, "Barracks", 40.0, OWN_MAIN),
                structure(PLAYER, "Factory", 105.0, OWN_MAIN),
                structure(PLAYER, "CommandCenter", 145.0, NATURAL),
                structure(PLAYER, "Starport", 180.0, OWN_MAIN),
            ],
        );
        assert_eq!(names(&factory_expand), [FACTORY_EXPAND]);
    }

    #[test]
    fn zerg_pool_timing_and_proxy_hatchery() {
        let early_pool = replay(
            Race::Zerg,
            "Hatchery",
            vec![
                structure(PLAYER, "SpawningPool", 18.0, OWN_MAIN),
                structure(PLAYER, "Hatchery", 60.0, NEAR_ENEMY),
                structure(PLAYER, "Hatchery", 150.0, NATURAL),
            ],
        );
        assert_eq!(names(&early_pool), [EARLY_POOL, PROXY_HATCHERY]);
        let pool_first = replay(
            Race::Zerg,
            "Hatchery",
            vec![
                structure(PLAYER, "SpawningPool", 60.0, OWN_MAIN),
                structure(PLAYER, "Hatchery", 75.0, NATURAL),
            ],
        );
        assert_eq!(names(&pool_first), [POOL_FIRST]);
    }

    #[test]
    fn zerg_hatcheries_before_the_pool() {
        let hatch_first = replay(
            Race::Zerg,
            "Hatchery",
            vec![
                structure(PLAYER, "Hatchery", 47.0, NATURAL),
                structure(PLAYER, "SpawningPool", 70.0, OWN_MAIN),
                structure(PLAYER, "Hatchery", 120.0, OWN_MAIN),
            ],
        );
        assert_eq!(names(&hatch_first), [HATCH_FIRST]);
        let three_hatch = replay(
            Race::Zerg,
            "Hatchery",
            vec![
                structure(PLAYER, "Hatchery", 47.0, NATURAL),
                structure(PLAYER, "Hatchery", 80.0, OWN_MAIN),
                structure(PLAYER, "SpawningPool", 95.0, OWN_MAIN),
            ],
        );
        let tags = opening_tags(&three_hatch, PLAYER);
        assert_eq!(
            tags.iter().map(|tag| tag.name.as_str()).collect::<Vec<_>>(),
            [THREE_HATCH_BEFORE_POOL]
        );
        assert_eq!(
            tags[0].detail,
            "Third Hatchery at 1:20, before a Spawning Pool"
        );
    }

    #[test]
    fn fast_lair_and_early_research() {
        let mut lair = replay(
            Race::Zerg,
            "Hatchery",
            vec![structure(PLAYER, "Hatchery", 45.0, NATURAL)],
        );
        lair.units[0]
            .type_changes
            .push((GameLoop::from_seconds(200.0), "Lair".into()));
        assert_eq!(names(&lair), [HATCH_FIRST, FAST_LAIR]);

        let mut blink = replay(
            Race::Protoss,
            "Nexus",
            vec![
                structure(PLAYER, "Gateway", 40.0, OWN_MAIN),
                structure(PLAYER, "Nexus", 85.0, NATURAL),
            ],
        );
        let researched = |seconds, name: &str| BuildStep {
            producer: None,
            at: GameLoop::from_seconds(seconds),
            kind: BuildStepKind::Researched,
            name: name.into(),
        };
        blink.builds = vec![PlayerBuild {
            player_id: PLAYER,
            steps: vec![researched(290.0, "BlinkTech"), researched(400.0, "Charge")],
            workers_built: 0,
        }];
        assert_eq!(
            names(&blink),
            [BLINK],
            "Charge finished too late to be the plan"
        );
    }
}
