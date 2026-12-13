//! The SC2 Client API's JSON, as the game serves it on `localhost:6119`.
//! Documented by Blizzard in `s2client-proto/docs/client_api.md`.

use serde::Deserialize;

/// `GET /game`: the current or most recent game. Players stay listed after the game
/// ends (with results filled in) until the next one loads.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ApiGame {
    pub is_replay: bool,
    /// The in-game clock, in seconds.
    pub display_time: f64,
    pub players: Vec<ApiPlayer>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct ApiPlayer {
    pub id: u32,
    pub name: String,
    /// "user" or "computer".
    #[serde(rename = "type")]
    pub kind: String,
    /// "Prot", "Terr", "Zerg" or "random".
    pub race: String,
    /// "Undecided", "Victory", "Defeat" or "Tie".
    pub result: String,
}

/// `GET /ui`: which menu screens are open. Empty while a game or replay is on screen.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ApiUi {
    pub active_screens: Vec<String>,
}

pub const USER_PLAYER: &str = "user";
pub const UNDECIDED: &str = "Undecided";
pub const LOADING_SCREEN: &str = "ScreenLoading/ScreenLoading";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_documented_game_response() {
        let json = r#"{"isReplay":false,"displayTime":83.5,"players":[
            {"id":1,"name":"Lithian","type":"user","race":"Prot","result":"Undecided"},
            {"id":2,"name":"Temper","type":"user","race":"random","result":"Undecided"}]}"#;
        let game: ApiGame = serde_json::from_str(json).unwrap();
        assert!(!game.is_replay);
        assert_eq!(game.display_time, 83.5);
        assert_eq!(game.players[1].race, "random");
        assert_eq!(game.players[0].kind, USER_PLAYER);
    }

    #[test]
    fn parses_ui_response() {
        let ui: ApiUi =
            serde_json::from_str(r#"{"activeScreens":["ScreenLoading/ScreenLoading"]}"#).unwrap();
        assert_eq!(ui.active_screens, vec![LOADING_SCREEN]);
    }
}
