//! Joins the replay's player list (names, races, results) with the tracker's
//! player setup events, which give each player's game-event user id.
//!
//! The player id is the 1-based position in the details list. Matching
//! `working_set_slot_id` against `PlayerSetup.slot_id` looks tempting but is wrong in
//! some games (seen in observed games: slot 15 for one player, and swapped players).

use crate::names::split_player_name;
use s2protocol::details::PlayerDetails;
use s2protocol::tracker_events::{PlayerSetupEvent, ReplayTrackerEvent, TrackerEvent};
use sc2_model::{GameResult, Player, Race, ToonHandle};
use std::collections::HashMap;

/// `PlayerDetails::control` value for a human-controlled slot (3 is an AI).
const CONTROL_HUMAN: u8 = 2;

/// Each race's town hall, as every player starts with one. Replays name races in the
/// client's language ("Протосс"), but unit names are always English.
const TOWN_HALLS: &[(&str, Race)] = &[
    ("Nexus", Race::Protoss),
    ("CommandCenter", Race::Terran),
    ("Hatchery", Race::Zerg),
];

/// `ratings`: MMR by player id, from the replay's metadata.
pub fn players(
    details: &[PlayerDetails],
    tracker: &[TrackerEvent],
    ratings: &HashMap<u8, u32>,
) -> Vec<Player> {
    let setups: Vec<&PlayerSetupEvent> = tracker
        .iter()
        .filter_map(|event| match &event.event {
            ReplayTrackerEvent::PlayerSetup(setup) => Some(setup),
            _ => None,
        })
        .collect();

    details
        .iter()
        .enumerate()
        .filter(|(_, detail)| detail.observe == 0)
        .map(|(index, detail)| to_player(index, detail, &setups, ratings))
        .map(|mut player| {
            if player.race == Race::Unknown {
                player.race = starting_race(tracker, player.player_id);
            }
            player
        })
        .collect()
}

/// The race of the player's first town hall; `Unknown` if they never had one.
fn starting_race(tracker: &[TrackerEvent], player_id: u8) -> Race {
    tracker
        .iter()
        .find_map(|event| match &event.event {
            ReplayTrackerEvent::UnitBorn(unit) if unit.control_player_id == player_id => TOWN_HALLS
                .iter()
                .find(|(hall, _)| *hall == unit.unit_type_name)
                .map(|(_, race)| *race),
            _ => None,
        })
        .unwrap_or(Race::Unknown)
}

fn to_player(
    index: usize,
    detail: &PlayerDetails,
    setups: &[&PlayerSetupEvent],
    ratings: &HashMap<u8, u32>,
) -> Player {
    let player_id = index as u8 + 1;
    let setup = setups.iter().find(|setup| setup.player_id == player_id);
    let (name, clan_tag) = split_player_name(&detail.name);

    Player {
        player_id,
        user_id: setup.and_then(|setup| setup.user_id),
        name,
        clan_tag,
        race: Race::from_replay_name(&detail.race),
        result: GameResult::from_replay_name(&detail.result),
        team: detail.team_id,
        toon: ToonHandle {
            region: detail.toon.region,
            realm: detail.toon.realm,
            id: detail.toon.id,
        },
        is_human: detail.control == CONTROL_HUMAN,
        mmr: ratings.get(&player_id).copied(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use s2protocol::tracker_events::UnitBornEvent;

    fn born(player: u8, unit: &str) -> TrackerEvent {
        TrackerEvent {
            delta: 0,
            event: ReplayTrackerEvent::UnitBorn(UnitBornEvent {
                unit_tag_index: 0,
                unit_tag_recycle: 0,
                unit_type_name: unit.into(),
                control_player_id: player,
                upkeep_player_id: player,
                x: 0,
                y: 0,
                creator_unit_tag_index: None,
                creator_unit_tag_recycle: None,
                creator_ability_name: None,
            }),
        }
    }

    #[test]
    fn race_comes_from_the_first_town_hall() {
        let tracker = [
            born(0, "MineralField"),
            born(1, "Probe"),
            born(1, "Nexus"),
            born(2, "Hatchery"),
        ];
        assert_eq!(starting_race(&tracker, 1), Race::Protoss);
        assert_eq!(starting_race(&tracker, 2), Race::Zerg);
        assert_eq!(starting_race(&tracker, 3), Race::Unknown);
    }
}
