//! Converts tracker and game events into the model's timeline types.

use s2protocol::game_events::{GameEvent, GameSCmdData, ReplayGameEvent};
use s2protocol::tracker_events::{PlayerStats, ReplayTrackerEvent, TrackerEvent};
use sc2_model::{
    Command, GameLoop, MapPoint, Player, PlayerAction, Sighting, StatsSnapshot, UnitLife, UnitTag,
};
use std::collections::HashMap;

pub fn stats(tracker: &[TrackerEvent]) -> Vec<StatsSnapshot> {
    with_game_loops(tracker)
        .filter_map(|(at, event)| match event {
            ReplayTrackerEvent::PlayerStats(snapshot) => {
                Some(to_snapshot(at, snapshot.player_id, &snapshot.stats))
            }
            _ => None,
        })
        .collect()
}

fn to_snapshot(at: GameLoop, player_id: u8, stats: &PlayerStats) -> StatsSnapshot {
    StatsSnapshot {
        at,
        player_id,
        minerals: stats.minerals_current,
        vespene: stats.vespene_current,
        minerals_per_minute: stats.minerals_collection_rate,
        vespene_per_minute: stats.vespene_collection_rate,
        workers_active: stats.workers_active_count,
        supply_used: stats.food_used,
        supply_cap: stats.food_made,
        army_value: stats.minerals_used_current_army
            + stats.vespene_used_current_army
            + stats.minerals_used_in_progress_army
            + stats.vespene_used_in_progress_army,
        resources_lost: stats.minerals_lost_army
            + stats.minerals_lost_economy
            + stats.minerals_lost_technology
            + stats.vespene_lost_army
            + stats.vespene_lost_economy
            + stats.vespene_lost_technology,
        resources_killed: stats.minerals_killed_army
            + stats.minerals_killed_economy
            + stats.minerals_killed_technology
            + stats.vespene_killed_army
            + stats.vespene_killed_economy
            + stats.vespene_killed_technology,
        army_lost: stats.minerals_lost_army + stats.vespene_lost_army,
        army_killed: stats.minerals_killed_army + stats.vespene_killed_army,
    }
}

pub fn units(tracker: &[TrackerEvent]) -> Vec<UnitLife> {
    let mut units: Vec<UnitLife> = Vec::new();
    // A tag's index is reused after death, but (index, recycle) is unique, so the
    // latest unit with a tag is always the one later events refer to.
    let mut by_tag: HashMap<UnitTag, usize> = HashMap::new();
    for (at, event) in with_game_loops(tracker) {
        if let Some(unit) = new_unit(at, event) {
            by_tag.insert(unit.tag, units.len());
            units.push(unit);
            continue;
        }
        let Some((tag, change)) = unit_change(event) else {
            continue;
        };
        if let Some(&index) = by_tag.get(&tag) {
            apply_change(&mut units[index], at, change);
        }
    }
    units
}

fn new_unit(at: GameLoop, event: &ReplayTrackerEvent) -> Option<UnitLife> {
    let life = |tag, owner, unit_type: &str, (x, y), completed_at, creator| UnitLife {
        tag,
        owner,
        unit_type: unit_type.to_owned(),
        position: MapPoint { x, y },
        created_at: at,
        completed_at,
        died_at: None,
        killed_by: None,
        killer: None,
        creator,
        type_changes: Vec::new(),
    };
    match event {
        ReplayTrackerEvent::UnitInit(unit) => Some(life(
            UnitTag::from_parts(unit.unit_tag_index, unit.unit_tag_recycle),
            unit.control_player_id,
            &unit.unit_type_name,
            (unit.x, unit.y),
            None,
            None,
        )),
        ReplayTrackerEvent::UnitBorn(unit) => {
            let creator = unit
                .creator_unit_tag_index
                .zip(unit.creator_unit_tag_recycle)
                .map(|(index, recycle)| UnitTag::from_parts(index, recycle));
            Some(life(
                UnitTag::from_parts(unit.unit_tag_index, unit.unit_tag_recycle),
                unit.control_player_id,
                &unit.unit_type_name,
                (unit.x, unit.y),
                Some(at),
                creator,
            ))
        }
        _ => None,
    }
}

/// Position samples count this many to a map cell (after s2protocol's own scaling).
const POSITION_UNITS_PER_CELL: i32 = 4;

/// Where units were seen after their creation: the replay's position samples and their deaths.
pub fn sightings(tracker: &[TrackerEvent]) -> Vec<Sighting> {
    // Position samples name a unit by its tag's index alone: the latest unit with that index.
    let mut tag_by_index: HashMap<u32, UnitTag> = HashMap::new();
    let mut sightings = Vec::new();
    for (at, event) in with_game_loops(tracker) {
        match event {
            ReplayTrackerEvent::UnitInit(unit) => {
                let tag = UnitTag::from_parts(unit.unit_tag_index, unit.unit_tag_recycle);
                tag_by_index.insert(unit.unit_tag_index, tag);
            }
            ReplayTrackerEvent::UnitBorn(unit) => {
                let tag = UnitTag::from_parts(unit.unit_tag_index, unit.unit_tag_recycle);
                tag_by_index.insert(unit.unit_tag_index, tag);
            }
            ReplayTrackerEvent::UnitDied(unit) => sightings.push(Sighting {
                at,
                tag: UnitTag::from_parts(unit.unit_tag_index, unit.unit_tag_recycle),
                point: MapPoint {
                    x: unit.x,
                    y: unit.y,
                },
            }),
            ReplayTrackerEvent::UnitPosition(positions) => {
                sightings.extend(
                    positions
                        .clone()
                        .to_unit_positions_vec()
                        .into_iter()
                        .filter_map(|position| {
                            Some(Sighting {
                                at,
                                tag: *tag_by_index.get(&position.tag)?,
                                point: cell_of(position.x, position.y),
                            })
                        }),
                );
            }
            _ => {}
        }
    }
    sightings
}

fn cell_of(x: i32, y: i32) -> MapPoint {
    let cell = |value: i32| (value / POSITION_UNITS_PER_CELL).clamp(0, i32::from(u8::MAX)) as u8;
    MapPoint {
        x: cell(x),
        y: cell(y),
    }
}

enum UnitChange<'a> {
    Completed,
    Died {
        killed_by: Option<u8>,
        killer: Option<UnitTag>,
    },
    Morphed(&'a str),
}

fn unit_change(event: &ReplayTrackerEvent) -> Option<(UnitTag, UnitChange<'_>)> {
    match event {
        ReplayTrackerEvent::UnitDone(unit) => Some((
            UnitTag::from_parts(unit.unit_tag_index, unit.unit_tag_recycle),
            UnitChange::Completed,
        )),
        ReplayTrackerEvent::UnitDied(unit) => Some((
            UnitTag::from_parts(unit.unit_tag_index, unit.unit_tag_recycle),
            UnitChange::Died {
                killed_by: unit.killer_player_id,
                killer: unit
                    .killer_unit_tag_index
                    .zip(unit.killer_unit_tag_recycle)
                    .map(|(index, recycle)| UnitTag::from_parts(index, recycle)),
            },
        )),
        ReplayTrackerEvent::UnitTypeChange(unit) => Some((
            UnitTag::from_parts(unit.unit_tag_index, unit.unit_tag_recycle),
            UnitChange::Morphed(&unit.unit_type_name),
        )),
        _ => None,
    }
}

fn apply_change(unit: &mut UnitLife, at: GameLoop, change: UnitChange<'_>) {
    match change {
        UnitChange::Completed => unit.completed_at = Some(at),
        UnitChange::Died { killed_by, killer } => {
            unit.died_at = Some(at);
            unit.killed_by = killed_by;
            unit.killer = killer;
        }
        UnitChange::Morphed(unit_type) => unit.type_changes.push((at, unit_type.to_owned())),
    }
}

/// Commands by the given players; observers' and system commands are dropped.
pub fn commands(game: &[GameEvent], players: &[Player]) -> Vec<Command> {
    let player_by_user: HashMap<i64, u8> = players
        .iter()
        .filter_map(|player| Some((i64::from(player.user_id?), player.player_id)))
        .collect();
    let mut now: i64 = 0;
    let mut commands = Vec::new();
    // Each user's last command ability: a repeat of it on another unit (rapid-fire casting, e.g.
    // Chrono Boost on several buildings) is recorded as a target update without the ability.
    let mut last_ability: HashMap<i64, (u16, i64)> = HashMap::new();
    for event in game {
        now += event.delta;
        let Some(&player_id) = player_by_user.get(&event.user_id) else {
            continue;
        };
        let (ability, target_unit) = match &event.event {
            ReplayGameEvent::Cmd(cmd) => {
                let Some(ability) = &cmd.m_abil else {
                    last_ability.remove(&event.user_id);
                    continue;
                };
                let ability = (ability.m_abil_link, ability.m_abil_cmd_index);
                last_ability.insert(event.user_id, ability);
                let target_unit = match &cmd.m_data {
                    GameSCmdData::TargetUnit(target) => Some(UnitTag(target.m_tag)),
                    _ => None,
                };
                (ability, target_unit)
            }
            ReplayGameEvent::CmdUpdateTargetUnit(update) => {
                let Some(&ability) = last_ability.get(&event.user_id) else {
                    continue;
                };
                (ability, Some(UnitTag(update.m_target.m_tag)))
            }
            _ => continue,
        };
        commands.push(Command {
            at: GameLoop(now as u32),
            player_id,
            ability_id: ability.0,
            ability_command: ability.1,
            target_unit,
        });
    }
    commands
}

/// Orders, selection and control group changes by players, as APM counts them.
pub fn actions(game: &[GameEvent], players: &[Player]) -> Vec<PlayerAction> {
    let player_by_user: HashMap<i64, u8> = players
        .iter()
        .filter_map(|player| Some((i64::from(player.user_id?), player.player_id)))
        .collect();
    let mut now: i64 = 0;
    let mut actions = Vec::new();
    for event in game {
        now += event.delta;
        let is_action = matches!(
            event.event,
            ReplayGameEvent::Cmd(_)
                | ReplayGameEvent::CmdUpdateTargetPoint(_)
                | ReplayGameEvent::CmdUpdateTargetUnit(_)
                | ReplayGameEvent::SelectionDelta(_)
                | ReplayGameEvent::ControlGroupUpdate(_)
        );
        if let (true, Some(&player_id)) = (is_action, player_by_user.get(&event.user_id)) {
            actions.push(PlayerAction {
                at: GameLoop(now as u32),
                player_id,
            });
        }
    }
    actions
}

/// Tracker event deltas are relative to the previous event; this yields absolute times.
fn with_game_loops(
    tracker: &[TrackerEvent],
) -> impl Iterator<Item = (GameLoop, &ReplayTrackerEvent)> {
    tracker.iter().scan(0u32, |now, event| {
        *now += event.delta;
        Some((GameLoop(*now), &event.event))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use s2protocol::tracker_events::{
        UnitBornEvent, UnitDiedEvent, UnitDoneEvent, UnitInitEvent, UnitPositionsEvent,
    };

    fn event(delta: u32, event: ReplayTrackerEvent) -> TrackerEvent {
        TrackerEvent { delta, event }
    }

    fn init(index: u32, unit: &str) -> ReplayTrackerEvent {
        ReplayTrackerEvent::UnitInit(UnitInitEvent {
            unit_tag_index: index,
            unit_tag_recycle: 1,
            unit_type_name: unit.into(),
            control_player_id: 1,
            upkeep_player_id: 1,
            x: 0,
            y: 0,
        })
    }

    fn born(index: u32, unit: &str, creator: Option<u32>) -> ReplayTrackerEvent {
        ReplayTrackerEvent::UnitBorn(UnitBornEvent {
            unit_tag_index: index,
            unit_tag_recycle: 1,
            unit_type_name: unit.into(),
            control_player_id: 1,
            upkeep_player_id: 1,
            x: 0,
            y: 0,
            creator_unit_tag_index: creator,
            creator_unit_tag_recycle: creator.map(|_| 1),
            creator_ability_name: None,
        })
    }

    fn died(index: u32) -> ReplayTrackerEvent {
        ReplayTrackerEvent::UnitDied(UnitDiedEvent {
            unit_tag_index: index,
            unit_tag_recycle: 1,
            killer_player_id: Some(2),
            x: 0,
            y: 0,
            killer_unit_tag_index: None,
            killer_unit_tag_recycle: None,
            cause: Default::default(),
        })
    }

    #[test]
    fn tracks_unit_lifetimes() {
        let tracker = vec![
            event(0, born(1, "Nexus", None)),
            event(100, init(2, "Pylon")),
            event(50, born(3, "Probe", Some(1))),
            event(
                250,
                ReplayTrackerEvent::UnitDone(UnitDoneEvent {
                    unit_tag_index: 2,
                    unit_tag_recycle: 1,
                }),
            ),
            event(100, died(3)),
        ];
        let units = units(&tracker);
        assert_eq!(units.len(), 3);

        let pylon = &units[1];
        assert_eq!(
            (pylon.created_at, pylon.completed_at),
            (GameLoop(100), Some(GameLoop(400)))
        );

        let probe = &units[2];
        assert_eq!(
            probe.completed_at,
            Some(GameLoop(150)),
            "trained units are complete on birth"
        );
        assert_eq!(probe.creator, Some(UnitTag::from_parts(1, 1)));
        assert_eq!(
            (probe.died_at, probe.killed_by),
            (Some(GameLoop(500)), Some(2))
        );
        assert!(probe.is_alive_at(GameLoop(499)) && !probe.is_alive_at(GameLoop(500)));
    }

    #[test]
    fn sightings_name_the_unit_alive_with_the_sampled_index() {
        let mut died_there = died(5);
        if let ReplayTrackerEvent::UnitDied(death) = &mut died_there {
            (death.x, death.y) = (12, 34);
        }
        let mut reborn = born(5, "Zergling", None);
        if let ReplayTrackerEvent::UnitBorn(unit) = &mut reborn {
            unit.unit_tag_recycle = 2;
        }
        let tracker = vec![
            event(0, born(5, "Zergling", None)),
            event(100, died_there),
            event(10, reborn),
            event(
                130,
                ReplayTrackerEvent::UnitPosition(UnitPositionsEvent {
                    first_unit_index: 5,
                    // Index offset, then x and y; unknown indexes (9) are dropped.
                    items: vec![0, 30, 40, 4, 1, 1],
                }),
            ),
        ];
        let found: Vec<(GameLoop, UnitTag, MapPoint)> = sightings(&tracker)
            .iter()
            .map(|sighting| (sighting.at, sighting.tag, sighting.point))
            .collect();
        assert_eq!(
            found,
            [
                (
                    GameLoop(100),
                    UnitTag::from_parts(5, 1),
                    MapPoint { x: 12, y: 34 }
                ),
                (
                    GameLoop(240),
                    UnitTag::from_parts(5, 2),
                    MapPoint { x: 30, y: 40 }
                ),
            ]
        );
    }
}
