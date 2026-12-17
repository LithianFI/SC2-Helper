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
        .collect()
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
