use crate::{
    Command, GameLoop, MapRecord, Player, PlayerAction, StatsSnapshot, ToonHandle, UnitLife,
    UnitTag,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildStepKind {
    /// Construction or a warp-in began (structures, warped units, morphs into Archons).
    Started,
    /// A unit finished training and appeared, or a morph finished (Orbital Command, Lair,
    /// Baneling).
    Produced,
    /// An upgrade or research finished.
    Researched,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BuildStep {
    pub at: GameLoop,
    pub kind: BuildStepKind,
    /// The game's internal name, e.g. `CyberneticsCore`, `WarpGateResearch`.
    pub name: String,
    /// The building that trained a produced unit (a Gateway, a Nexus); `None` for other steps.
    pub producer: Option<UnitTag>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayerBuild {
    pub player_id: u8,
    pub steps: Vec<BuildStep>,
    /// Workers are left out of `steps` to keep the build readable; this counts them instead.
    pub workers_built: u32,
}

/// What we read out of one replay file.
#[derive(Debug, Clone, PartialEq)]
pub struct Replay {
    pub map: String,
    /// When the game ended and the replay was saved, as Unix seconds (UTC).
    /// The start is `ended_at_unix - duration`.
    pub ended_at_unix: i64,
    /// The game's build number; ability ids and balance data are tied to it.
    pub game_build: u32,
    pub duration: GameLoop,
    pub players: Vec<Player>,
    pub builds: Vec<PlayerBuild>,
    /// In game order.
    pub stats: Vec<StatsSnapshot>,
    /// Every unit and structure of every player, including neutral (player 0), by creation order.
    pub units: Vec<UnitLife>,
    /// Ability orders by players, in game order.
    pub commands: Vec<Command>,
    /// Every player's actions, in game order.
    pub actions: Vec<PlayerAction>,
    pub map_record: MapRecord,
}

impl Replay {
    pub fn player_by_toon(&self, toon: ToonHandle) -> Option<&Player> {
        self.players.iter().find(|player| player.toon == toon)
    }

    pub fn build_of(&self, player_id: u8) -> Option<&PlayerBuild> {
        self.builds
            .iter()
            .find(|build| build.player_id == player_id)
    }

    /// Matchup from `perspective`'s side, e.g. "PvZ" or, for team games, "PPvTZ".
    /// Each side's races are sorted so the same team composition always reads the same.
    pub fn matchup_for(&self, perspective: &Player) -> String {
        let side = |is_ally: bool| -> String {
            let mut letters: Vec<char> = self
                .players
                .iter()
                .filter(|player| (player.team == perspective.team) == is_ally)
                .map(|player| player.race.letter())
                .collect();
            letters.sort_unstable();
            letters.into_iter().collect()
        };
        format!("{}v{}", side(true), side(false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GameResult, Race};

    fn player(player_id: u8, team: u8, race: Race) -> Player {
        Player {
            player_id,
            user_id: Some(u32::from(player_id) - 1),
            name: format!("p{player_id}"),
            clan_tag: None,
            race,
            result: GameResult::Undecided,
            team,
            toon: ToonHandle {
                region: 2,
                realm: 1,
                id: u64::from(player_id),
            },
            is_human: true,
            mmr: None,
        }
    }

    fn replay(players: Vec<Player>) -> Replay {
        Replay {
            map: "Test".into(),
            ended_at_unix: 0,
            game_build: 0,
            duration: GameLoop(0),
            players,
            builds: vec![],
            stats: vec![],
            units: vec![],
            commands: vec![],
            actions: vec![],
            map_record: Default::default(),
        }
    }

    #[test]
    fn one_v_one_matchup() {
        let game = replay(vec![player(1, 0, Race::Zerg), player(2, 1, Race::Protoss)]);
        assert_eq!(game.matchup_for(&game.players[1]), "PvZ");
        assert_eq!(game.matchup_for(&game.players[0]), "ZvP");
    }

    #[test]
    fn team_matchup_is_sorted_per_side() {
        let game = replay(vec![
            player(1, 0, Race::Zerg),
            player(2, 0, Race::Protoss),
            player(3, 1, Race::Zerg),
            player(4, 1, Race::Terran),
        ]);
        assert_eq!(game.matchup_for(&game.players[0]), "PZvTZ");
    }
}
