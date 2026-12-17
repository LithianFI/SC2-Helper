use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Race {
    Protoss,
    Terran,
    Zerg,
    /// The replay's race name was not one we recognise (e.g. a localized client).
    Unknown,
}

impl Race {
    pub fn from_replay_name(name: &str) -> Self {
        match name {
            "Protoss" | "Prot" => Self::Protoss,
            "Terran" | "Terr" => Self::Terran,
            "Zerg" => Self::Zerg,
            _ => Self::Unknown,
        }
    }

    /// The English name, as replays write it; `from_replay_name` reads it back.
    pub fn name(self) -> &'static str {
        match self {
            Self::Protoss => "Protoss",
            Self::Terran => "Terran",
            Self::Zerg => "Zerg",
            Self::Unknown => "Unknown",
        }
    }

    /// Single-letter form used in matchup names such as "PvZ".
    pub fn letter(self) -> char {
        match self {
            Self::Protoss => 'P',
            Self::Terran => 'T',
            Self::Zerg => 'Z',
            Self::Unknown => '?',
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameResult {
    Win,
    Loss,
    Tie,
    /// The replay ended without a decided result (e.g. the replay owner left a team game).
    Undecided,
}

impl GameResult {
    /// The name replays use; `from_replay_name` reads it back.
    pub fn name(self) -> &'static str {
        match self {
            Self::Win => "Win",
            Self::Loss => "Loss",
            Self::Tie => "Tie",
            Self::Undecided => "Undecided",
        }
    }

    pub fn from_replay_name(name: &str) -> Self {
        match name {
            "Win" => Self::Win,
            "Loss" => Self::Loss,
            "Tie" => Self::Tie,
            _ => Self::Undecided,
        }
    }
}

const TOON_PROGRAM: &str = "S2";

/// A Battle.net account's StarCraft II profile, written as `region-S2-realm-id`
/// (e.g. `2-S2-1-978970`). This is also the name of the profile's folder under
/// `Documents/StarCraft II/Accounts/<account>/`, which is how we know whose replays a folder holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ToonHandle {
    pub region: u8,
    pub realm: u32,
    pub id: u64,
}

impl fmt::Display for ToonHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}-{TOON_PROGRAM}-{}-{}",
            self.region, self.realm, self.id
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToonHandleParseError(pub String);

impl fmt::Display for ToonHandleParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "not a toon handle (expected region-S2-realm-id): {:?}",
            self.0
        )
    }
}

impl std::error::Error for ToonHandleParseError {}

impl FromStr for ToonHandle {
    type Err = ToonHandleParseError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let error = || ToonHandleParseError(text.to_owned());
        let parts: Vec<&str> = text.split('-').collect();
        let [region, program, realm, id] = parts.as_slice() else {
            return Err(error());
        };
        if *program != TOON_PROGRAM {
            return Err(error());
        }
        Ok(Self {
            region: region.parse().map_err(|_| error())?,
            realm: realm.parse().map_err(|_| error())?,
            id: id.parse().map_err(|_| error())?,
        })
    }
}

/// A participant in a game (observers are not included).
#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    /// The id tracker events use for this player (1-based).
    pub player_id: u8,
    /// The id game events (commands, selections) use; `None` for AI players.
    pub user_id: Option<u32>,
    pub name: String,
    pub clan_tag: Option<String>,
    pub race: Race,
    pub result: GameResult,
    pub team: u8,
    pub toon: ToonHandle,
    pub is_human: bool,
    /// Matchmaking rating going into the game, from the replay's metadata. Outside ladder games
    /// it is the player's last ladder rating; `None` when the replay has none (AI, unranked).
    pub mmr: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toon_handle_round_trips() {
        let handle: ToonHandle = "2-S2-1-978970".parse().unwrap();
        assert_eq!(
            handle,
            ToonHandle {
                region: 2,
                realm: 1,
                id: 978970
            }
        );
        assert_eq!(handle.to_string(), "2-S2-1-978970");
    }

    #[test]
    fn toon_handle_rejects_malformed_input() {
        for bad in ["", "2-S2-1", "2-XX-1-5", "a-S2-1-5", "2-S2-1-5-6"] {
            assert!(bad.parse::<ToonHandle>().is_err(), "{bad} should not parse");
        }
    }

    #[test]
    fn race_accepts_replay_and_client_api_spellings() {
        assert_eq!(Race::from_replay_name("Protoss"), Race::Protoss);
        assert_eq!(Race::from_replay_name("Prot"), Race::Protoss);
        assert_eq!(Race::from_replay_name("Протосс"), Race::Unknown);
    }
}
