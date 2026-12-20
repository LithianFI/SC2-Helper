//! Numeric ability ids, which can change between game builds.

/// `(first game build, Chrono Boost ability id)`, oldest first: the ability Protoss players
/// target their own Nexus with, by build in 60 replays of builds 87702–98745 (one id per build,
/// changing between 92440 and 93333 and between 96883 and 97425). Older builds are unknown;
/// newer builds assume the latest id until shown otherwise.
const CHRONO_BOOST: &[(u32, u16)] = &[(87702, 722), (93333, 723), (97425, 724)];

pub fn chrono_boost(game_build: u32) -> Option<u16> {
    CHRONO_BOOST
        .iter()
        .rev()
        .find(|(first_build, _)| *first_build <= game_build)
        .map(|(_, ability_id)| *ability_id)
}

/// Research commands below were verified on builds 97563, 98310 and 98745; newer builds assume
/// the same until shown otherwise.
const RESEARCH_FROM_BUILD: u32 = 97563;

/// `(ability id, command index, research)`: each research building has one research ability
/// and the command index picks the upgrade. Found by matching commands to research finishes in
/// 179 replays (own and pro, all races) and kept only where one pair stood out; Terran and Zerg
/// command-to-finish times then equal the research time (no Chrono Boost to shorten them).
const RESEARCH_COMMANDS: &[(u16, i64, &str)] = &[
    // Twilight Council
    (239, 0, "Charge"),
    (239, 1, "BlinkTech"),
    (239, 2, "AdeptPiercingAttack"),
    // Cybernetics Core
    (238, 0, "ProtossAirWeaponsLevel1"),
    (238, 1, "ProtossAirWeaponsLevel2"),
    (238, 2, "ProtossAirWeaponsLevel3"),
    (238, 3, "ProtossAirArmorsLevel1"),
    (238, 4, "ProtossAirArmorsLevel2"),
    (238, 6, "WarpGateResearch"),
    // Forge
    (182, 0, "ProtossGroundWeaponsLevel1"),
    (182, 1, "ProtossGroundWeaponsLevel2"),
    (182, 2, "ProtossGroundWeaponsLevel3"),
    (182, 3, "ProtossGroundArmorsLevel1"),
    (182, 4, "ProtossGroundArmorsLevel2"),
    (182, 5, "ProtossGroundArmorsLevel3"),
    (182, 6, "ProtossShieldsLevel1"),
    (182, 7, "ProtossShieldsLevel2"),
    // Templar Archives, Robotics Bay, Fleet Beacon, Dark Shrine
    (184, 4, "PsiStormTech"),
    (183, 5, "ExtendedThermalLance"),
    (71, 2, "PhoenixRangeUpgrade"),
    (71, 4, "VoidRaySpeedUpgrade"),
    (71, 5, "TempestGroundAttackUpgrade"),
    (714, 0, "DarkTemplarBlinkUpgrade"),
    // Barracks, Factory and Starport Tech Labs; Ghost Academy
    (167, 0, "Stimpack"),
    (167, 1, "ShieldWall"),
    (167, 2, "PunisherGrenades"),
    (168, 1, "HighCapacityBarrels"),
    (168, 4, "DrillClaws"),
    (168, 9, "CycloneLockOnDamageUpgrade"),
    (169, 0, "BansheeCloak"),
    (170, 0, "PersonalCloaking"),
    // Engineering Bay
    (164, 2, "TerranInfantryWeaponsLevel1"),
    (164, 3, "TerranInfantryWeaponsLevel2"),
    (164, 4, "TerranInfantryWeaponsLevel3"),
    (164, 7, "TerranInfantryArmorsLevel2"),
    (164, 8, "TerranInfantryArmorsLevel3"),
    // Armory
    (171, 5, "TerranVehicleWeaponsLevel1"),
    (171, 6, "TerranVehicleWeaponsLevel2"),
    (171, 7, "TerranVehicleWeaponsLevel3"),
    (171, 11, "TerranShipWeaponsLevel1"),
    (171, 12, "TerranShipWeaponsLevel2"),
    (171, 14, "TerranVehicleAndShipArmorsLevel1"),
    (171, 15, "TerranVehicleAndShipArmorsLevel2"),
    // Evolution Chamber
    (187, 0, "ZergMeleeWeaponsLevel1"),
    (187, 1, "ZergMeleeWeaponsLevel2"),
    (187, 2, "ZergMeleeWeaponsLevel3"),
    (187, 3, "ZergGroundArmorsLevel1"),
    (187, 4, "ZergGroundArmorsLevel2"),
    (187, 5, "ZergGroundArmorsLevel3"),
    (187, 6, "ZergMissileWeaponsLevel1"),
    (187, 7, "ZergMissileWeaponsLevel2"),
    (187, 8, "ZergMissileWeaponsLevel3"),
    // Spawning Pool, Hatchery, Roach Warren, Hydralisk Den, Baneling Nest, Lurker Den, Spire
    (192, 0, "zerglingattackspeed"),
    (192, 1, "zerglingmovementspeed"),
    (191, 1, "overlordspeed"),
    (191, 3, "Burrow"),
    (109, 1, "GlialReconstitution"),
    (109, 2, "TunnelingClaws"),
    (193, 0, "EvolveGroovedSpines"),
    (193, 2, "Frenzy"),
    (226, 0, "CentrificalHooks"),
    (715, 1, "LurkerRange"),
    (194, 0, "ZergFlyerWeaponsLevel1"),
    (194, 1, "ZergFlyerWeaponsLevel2"),
];

/// The research a command starts, by its replay name (`BlinkTech`), if known for the build.
pub fn research(game_build: u32, ability_id: u16, command: i64) -> Option<&'static str> {
    if game_build < RESEARCH_FROM_BUILD {
        return None;
    }
    RESEARCH_COMMANDS
        .iter()
        .find(|(id, index, _)| *id == ability_id && *index == command)
        .map(|(_, _, name)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_up_by_build() {
        assert_eq!(chrono_boost(98745), Some(724));
        assert_eq!(chrono_boost(120_000), Some(724));
        assert_eq!(chrono_boost(97425), Some(724));
        assert_eq!(chrono_boost(96883), Some(723));
        assert_eq!(chrono_boost(92440), Some(722));
        assert_eq!(chrono_boost(80_000), None);
    }

    #[test]
    fn research_needs_both_id_and_command() {
        assert_eq!(research(98745, 239, 1), Some("BlinkTech"));
        assert_eq!(research(98745, 239, 0), Some("Charge"));
        assert_eq!(research(98745, 239, 9), None);
        assert_eq!(research(90_000, 239, 1), None);
    }
}
