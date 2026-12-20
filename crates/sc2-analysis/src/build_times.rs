//! What the analysis knows about each build item: build times, structures, and names.
//!
//! Times were measured on 175 replays (builds 97563–98745): Zerg units from egg or cocoon to
//! hatch, Terran and Protoss units from production gaps, research from command to finish
//! (Protoss only where no Chrono Boost landed on the building). Items too rare to measure
//! (Lair, Hive, Greater Spire, the Command Center morphs, most Protoss research) are from
//! the game data. Sentry, Shadow Stride and Tectonic Destabilizers were too rare to measure;
//! their times were confirmed by the user.

/// Game seconds to train, morph or research, at Faster speed. Only needed for items
/// whose replay time is when they finish.
pub const BUILD_SECONDS: &[(&str, f64)] = &[
    // Protoss
    ("Zealot", 27.0),
    ("Stalker", 27.0),
    ("Sentry", 23.0),
    ("Adept", 30.0),
    ("HighTemplar", 39.0),
    ("DarkTemplar", 39.0),
    ("Immortal", 39.0),
    ("Colossus", 54.0),
    ("Disruptor", 36.0),
    ("Observer", 18.0),
    ("WarpPrism", 36.0),
    ("Phoenix", 25.0),
    ("VoidRay", 43.0),
    ("Oracle", 37.0),
    ("Tempest", 43.0),
    ("Carrier", 64.0),
    ("Mothership", 89.0),
    ("WarpGateResearch", 100.0),
    ("Charge", 100.0),
    ("BlinkTech", 121.0),
    ("AdeptPiercingAttack", 100.0),
    ("PsiStormTech", 79.0),
    ("DarkTemplarBlinkUpgrade", 100.0),
    ("ExtendedThermalLance", 100.0),
    ("ObserverGraviticBooster", 57.0),
    ("GraviticDrive", 57.0),
    ("PhoenixRangeUpgrade", 64.0),
    ("VoidRaySpeedUpgrade", 57.0),
    ("TempestGroundAttackUpgrade", 100.0),
    ("ProtossGroundWeaponsLevel1", 121.0),
    ("ProtossGroundWeaponsLevel2", 145.0),
    ("ProtossGroundWeaponsLevel3", 168.0),
    ("ProtossGroundArmorsLevel1", 121.0),
    ("ProtossGroundArmorsLevel2", 145.0),
    ("ProtossGroundArmorsLevel3", 168.0),
    ("ProtossShieldsLevel1", 121.0),
    ("ProtossShieldsLevel2", 145.0),
    ("ProtossShieldsLevel3", 168.0),
    ("ProtossAirWeaponsLevel1", 129.0),
    ("ProtossAirWeaponsLevel2", 154.0),
    ("ProtossAirWeaponsLevel3", 179.0),
    ("ProtossAirArmorsLevel1", 129.0),
    ("ProtossAirArmorsLevel2", 154.0),
    ("ProtossAirArmorsLevel3", 179.0),
    // Terran
    ("Marine", 18.0),
    ("Marauder", 21.0),
    ("Reaper", 32.0),
    ("Ghost", 29.0),
    ("Hellion", 21.0),
    ("HellionTank", 21.0),
    ("WidowMine", 21.0),
    ("SiegeTank", 32.0),
    ("Cyclone", 32.0),
    ("Thor", 43.0),
    ("VikingFighter", 30.0),
    ("Medivac", 30.0),
    ("Liberator", 43.0),
    ("Raven", 34.0),
    ("Banshee", 43.0),
    ("Battlecruiser", 64.0),
    ("OrbitalCommand", 25.0),
    ("PlanetaryFortress", 36.0),
    ("Stimpack", 100.0),
    ("ShieldWall", 79.0),
    ("PunisherGrenades", 43.0),
    ("HighCapacityBarrels", 79.0),
    ("DrillClaws", 79.0),
    ("CycloneLockOnDamageUpgrade", 100.0),
    ("BansheeCloak", 79.0),
    ("PersonalCloaking", 86.0),
    ("LiberatorAGRangeUpgrade", 79.0),
    ("TerranInfantryWeaponsLevel1", 114.0),
    ("TerranInfantryWeaponsLevel2", 136.0),
    ("TerranInfantryWeaponsLevel3", 157.0),
    ("TerranInfantryArmorsLevel1", 114.0),
    ("TerranInfantryArmorsLevel2", 136.0),
    ("TerranInfantryArmorsLevel3", 157.0),
    ("TerranVehicleWeaponsLevel1", 114.0),
    ("TerranVehicleWeaponsLevel2", 136.0),
    ("TerranVehicleWeaponsLevel3", 157.0),
    ("TerranShipWeaponsLevel1", 114.0),
    ("TerranShipWeaponsLevel2", 136.0),
    ("TerranShipWeaponsLevel3", 157.0),
    ("TerranVehicleAndShipArmorsLevel1", 114.0),
    ("TerranVehicleAndShipArmorsLevel2", 136.0),
    ("TerranVehicleAndShipArmorsLevel3", 157.0),
    // Zerg
    ("Overlord", 18.0),
    ("Queen", 36.0),
    ("Zergling", 17.0),
    ("Baneling", 14.0),
    ("Roach", 19.0),
    ("Ravager", 12.0),
    ("Hydralisk", 24.0),
    ("LurkerMP", 18.0),
    ("Infestor", 36.0),
    ("SwarmHostMP", 29.0),
    ("Ultralisk", 39.0),
    ("Overseer", 12.0),
    ("Mutalisk", 24.0),
    ("Corruptor", 29.0),
    ("BroodLord", 24.0),
    ("Viper", 29.0),
    ("Lair", 57.0),
    ("Hive", 71.0),
    ("GreaterSpire", 71.0),
    ("zerglingmovementspeed", 79.0),
    ("zerglingattackspeed", 93.0),
    ("overlordspeed", 43.0),
    ("Burrow", 71.0),
    ("CentrificalHooks", 71.0),
    ("GlialReconstitution", 79.0),
    ("TunnelingClaws", 79.0),
    ("EvolveGroovedSpines", 50.0),
    ("EvolveMuscularAugments", 64.0),
    ("Frenzy", 64.0),
    ("LurkerRange", 57.0),
    ("ZergMeleeWeaponsLevel1", 114.0),
    ("ZergMeleeWeaponsLevel2", 136.0),
    ("ZergMeleeWeaponsLevel3", 157.0),
    ("ZergMissileWeaponsLevel1", 114.0),
    ("ZergMissileWeaponsLevel2", 136.0),
    ("ZergMissileWeaponsLevel3", 157.0),
    ("ZergGroundArmorsLevel1", 114.0),
    ("ZergGroundArmorsLevel2", 136.0),
    ("ZergGroundArmorsLevel3", 157.0),
    ("ZergFlyerWeaponsLevel1", 114.0),
    ("ZergFlyerWeaponsLevel2", 136.0),
    ("ZergFlyerWeaponsLevel3", 157.0),
    ("ZergFlyerArmorsLevel1", 114.0),
    ("ZergFlyerArmorsLevel2", 136.0),
    ("ZergFlyerArmorsLevel3", 157.0),
];

/// Structures and add-ons, whose replay time is already the start.
pub const STRUCTURES: &[&str] = &[
    // Protoss
    "Nexus",
    "Pylon",
    "Assimilator",
    "Gateway",
    "Forge",
    "CyberneticsCore",
    "PhotonCannon",
    "ShieldBattery",
    "TwilightCouncil",
    "RoboticsFacility",
    "Stargate",
    "TemplarArchive",
    "DarkShrine",
    "RoboticsBay",
    "FleetBeacon",
    // Terran
    "CommandCenter",
    "SupplyDepot",
    "Refinery",
    "Barracks",
    "EngineeringBay",
    "Bunker",
    "MissileTurret",
    "SensorTower",
    "Factory",
    "GhostAcademy",
    "Starport",
    "Armory",
    "FusionCore",
    "BarracksTechLab",
    "BarracksReactor",
    "FactoryTechLab",
    "FactoryReactor",
    "StarportTechLab",
    "StarportReactor",
    // Zerg
    "Hatchery",
    "Extractor",
    "SpawningPool",
    "EvolutionChamber",
    "RoachWarren",
    "BanelingNest",
    "SpineCrawler",
    "SporeCrawler",
    "HydraliskDen",
    "LurkerDenMP",
    "InfestationPit",
    "Spire",
    "NydusNetwork",
    "UltraliskCavern",
];

/// Replay names that count as another for matching (a gas on a rich geyser is still a gas).
/// Structures that only come from morphing another, so the replay records them as made.
pub const STRUCTURE_MORPHS: &[&str] = &[
    "OrbitalCommand",
    "PlanetaryFortress",
    "Lair",
    "Hive",
    "GreaterSpire",
];

pub const ALIASES: &[(&str, &str)] = &[
    ("AssimilatorRich", "Assimilator"),
    ("RefineryRich", "Refinery"),
    ("ExtractorRich", "Extractor"),
];

/// Modes a unit switches between, named as the unit itself.
const MODE_NAMES: &[(&str, &str)] = &[
    ("SwarmHostBurrowedMP", "SwarmHostMP"),
    ("LiberatorAG", "Liberator"),
    ("ThorAP", "Thor"),
    ("VikingAssault", "VikingFighter"),
    ("GhostAlternate", "Ghost"),
];
const MODE_SUFFIXES: &[&str] = &[
    "Burrowed",
    "Sieged",
    "Lowered",
    "Flying",
    "Uprooted",
    "Phasing",
    "SiegeMode",
];

/// In-game names for replay names that word splitting doesn't make readable. Plans may
/// use either.
pub const DISPLAY_NAMES: &[(&str, &str)] = &[
    ("HellionTank", "Hellbat"),
    ("VikingFighter", "Viking"),
    ("ShieldWall", "Combat Shield"),
    ("PunisherGrenades", "Concussive Shells"),
    ("HighCapacityBarrels", "Infernal Pre-Igniter"),
    ("LurkerMP", "Lurker"),
    ("LurkerDenMP", "Lurker Den"),
    ("LurkerMPEgg", "Lurker Egg"),
    ("SwarmHostMP", "Swarm Host"),
    ("zerglingmovementspeed", "Metabolic Boost"),
    ("zerglingattackspeed", "Adrenal Glands"),
    ("overlordspeed", "Pneumatized Carapace"),
    ("CentrificalHooks", "Centrifugal Hooks"),
    ("EvolveGroovedSpines", "Grooved Spines"),
    ("EvolveMuscularAugments", "Muscular Augments"),
    ("LurkerRange", "Seismic Spines"),
];

/// The in-game name for a replay name, if it differs from the split-up replay name.
pub fn display_name(replay_name: &str) -> Option<&'static str> {
    DISPLAY_NAMES
        .iter()
        .find(|(name, _)| *name == replay_name)
        .map(|(_, display)| *display)
}

/// The build time of an item whose replay time is its finish.
pub fn build_seconds(replay_name: &str) -> Option<f64> {
    BUILD_SECONDS
        .iter()
        .find(|(name, _)| *name == replay_name)
        .map(|(_, seconds)| *seconds)
}

/// Every replay name the analysis knows.
pub fn known_replay_names() -> impl Iterator<Item = &'static str> {
    BUILD_SECONDS
        .iter()
        .map(|(name, _)| *name)
        .chain(STRUCTURES.iter().copied())
}

/// The unit a mode belongs to: `SiegeTankSieged` → `SiegeTank`, `LurkerMPBurrowed` → `LurkerMP`.
pub(crate) fn base_name(name: &str) -> String {
    if let Some((_, base)) = MODE_NAMES.iter().find(|(mode, _)| *mode == name) {
        return (*base).to_owned();
    }
    MODE_SUFFIXES
        .iter()
        .find_map(|suffix| name.strip_suffix(suffix))
        .unwrap_or(name)
        .to_owned()
}
