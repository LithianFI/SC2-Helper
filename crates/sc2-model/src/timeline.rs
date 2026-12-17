//! Game-wide event data, kept close to what the replay records so analysis can
//! derive metrics without depending on the replay format.

use crate::GameLoop;

/// Identifies one unit for the whole game. Game events and tracker events use the same tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnitTag(pub u32);

/// Bits the tag's index is shifted by; the low bits are the recycle counter.
const UNIT_TAG_INDEX_SHIFT: u32 = 18;

impl UnitTag {
    pub fn from_parts(index: u32, recycle: u32) -> Self {
        Self((index << UNIT_TAG_INDEX_SHIFT) | recycle)
    }
}

/// A map position in whole cells, as tracker events record it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MapPoint {
    pub x: u8,
    pub y: u8,
}

impl MapPoint {
    pub fn distance_to(self, other: MapPoint) -> f64 {
        let dx = f64::from(self.x) - f64::from(other.x);
        let dy = f64::from(self.y) - f64::from(other.y);
        dx.hypot(dy)
    }
}

/// A player's economy and army totals. The game records one every 160 loops (~7 s)
/// per player, starting at loop 1, plus extra ones at the end of the game (possibly duplicated).
#[derive(Debug, Clone, PartialEq)]
pub struct StatsSnapshot {
    pub at: GameLoop,
    pub player_id: u8,
    pub minerals: i32,
    pub vespene: i32,
    /// Collection rates, per in-game minute.
    pub minerals_per_minute: i32,
    pub vespene_per_minute: i32,
    pub workers_active: i32,
    /// Whole supply; half-supply units (Zerglings) are rounded down by the decoder.
    pub supply_used: i32,
    /// Supply provided by Pylons/Nexuses etc. Can exceed 200; the usable cap is `min(200)`.
    pub supply_cap: i32,
    /// Resources in army units alive or in production.
    pub army_value: i32,
    /// Resources the player lost, across army, economy and tech.
    pub resources_lost: i32,
    /// Resources the player destroyed of the opponent's.
    pub resources_killed: i32,
    /// The army part of `resources_lost` and `resources_killed`: fights, not raided workers or
    /// buildings. Running totals, like those.
    pub army_lost: i32,
    pub army_killed: i32,
}

/// One unit or structure from creation to death.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitLife {
    pub tag: UnitTag,
    pub owner: u8,
    /// The type it was created as. Later morphs are in `type_changes`.
    pub unit_type: String,
    /// Where it was created. Units move, so this is only meaningful for structures.
    pub position: MapPoint,
    /// When construction or warp-in began, or when it appeared if it was trained.
    pub created_at: GameLoop,
    /// When it became usable; `None` if it died unfinished or the game ended first.
    pub completed_at: Option<GameLoop>,
    /// When it left the game. Besides deaths in combat this includes units consumed by
    /// morphs (Drones into buildings, High Templar into Archons) and cancelled construction.
    pub died_at: Option<GameLoop>,
    /// The player whose unit killed it; `None` for most non-combat removals above. A cancelled
    /// structure reads as killed by its own owner.
    pub killed_by: Option<u8>,
    /// The unit that killed it, when the replay records one.
    pub killer: Option<UnitTag>,
    /// The unit that produced it (e.g. the Nexus for a Probe), when the replay records one.
    pub creator: Option<UnitTag>,
    /// Morphs such as Gateway → WarpGate, in game order.
    pub type_changes: Vec<(GameLoop, String)>,
}

impl UnitLife {
    pub fn is_alive_at(&self, at: GameLoop) -> bool {
        self.created_at <= at && self.died_at.is_none_or(|died| at < died)
    }
}

/// Something a player did that counts towards APM: an order, a selection change or a control
/// group change (not camera moves).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerAction {
    pub at: GameLoop,
    pub player_id: u8,
}

/// An ability a player ordered. Ability ids are numeric and tied to the game build.
#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub at: GameLoop,
    pub player_id: u8,
    pub ability_id: u16,
    /// Which command of the ability (e.g. train-slot or research index).
    pub ability_command: i64,
    pub target_unit: Option<UnitTag>,
}
