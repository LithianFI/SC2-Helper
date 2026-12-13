use super::*;
use api::ApiPlayer;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;

fn api_player(id: u32, name: &str, kind: &str, race: &str, result: &str) -> ApiPlayer {
    ApiPlayer {
        id,
        name: name.into(),
        kind: kind.into(),
        race: race.into(),
        result: result.into(),
    }
}

fn one_v_one(my_result: &str) -> ApiGame {
    ApiGame {
        is_replay: false,
        display_time: 90.0,
        players: vec![
            api_player(1, "Temper", "user", "Zerg", UNDECIDED),
            api_player(2, "Lithian", "user", "Prot", my_result),
        ],
    }
}

fn ui(screens: &[&str]) -> ApiUi {
    ApiUi {
        active_screens: screens.iter().map(|screen| (*screen).to_owned()).collect(),
    }
}

fn my_names() -> Vec<String> {
    vec!["lithian".to_owned()]
}

fn game_of(state: LiveState) -> LiveGame {
    match state {
        LiveState::Game(game) => game,
        other => panic!("expected a game, got {other:?}"),
    }
}

#[test]
fn playing_game_has_matchup_from_my_side() {
    let game = game_of(interpret(&ui(&[]), &one_v_one(UNDECIDED), &my_names()));
    assert_eq!(game.phase, GamePhase::Playing);
    assert_eq!(game.me, Some(1));
    assert_eq!(game.matchup().as_deref(), Some("PvZ"));
    assert_eq!(
        game.opponent().map(|player| player.name.as_str()),
        Some("Temper")
    );
}

#[test]
fn random_opponent_reads_as_r() {
    let mut api_game = one_v_one(UNDECIDED);
    api_game.players[0].race = "random".into();
    let game = game_of(interpret(&ui(&[]), &api_game, &my_names()));
    assert_eq!(game.matchup().as_deref(), Some("PvR"));
}

#[test]
fn loading_screen_is_loading_phase() {
    let game = game_of(interpret(
        &ui(&[LOADING_SCREEN]),
        &one_v_one(UNDECIDED),
        &my_names(),
    ));
    assert_eq!(game.phase, GamePhase::Loading);
}

#[test]
fn result_in_means_ended() {
    let game = game_of(interpret(&ui(&[]), &one_v_one("Victory"), &my_names()));
    assert_eq!(game.phase, GamePhase::Ended);
}

#[test]
fn previous_game_is_ignored_in_menus() {
    let state = interpret(
        &ui(&["ScreenScore/ScreenScore"]),
        &one_v_one("Defeat"),
        &my_names(),
    );
    assert_eq!(state, LiveState::Menus);
}

#[test]
fn only_human_is_me_against_ai() {
    let api_game = ApiGame {
        is_replay: false,
        display_time: 0.0,
        players: vec![
            api_player(1, "Someone", "user", "Prot", UNDECIDED),
            api_player(2, "A.I. 1 (Elite)", "computer", "Terr", UNDECIDED),
        ],
    };
    let game = game_of(interpret(&ui(&[]), &api_game, &[]));
    assert_eq!(game.me, Some(0));
    assert_eq!(game.matchup().as_deref(), Some("PvT"));
}

#[test]
fn unknown_me_has_no_matchup() {
    let game = game_of(interpret(&ui(&[]), &one_v_one(UNDECIDED), &[]));
    assert_eq!(game.me, None);
    assert_eq!(game.matchup(), None);
    assert_eq!(game.opponent(), None);
}

#[test]
fn nothing_listening_is_offline() {
    // Bind then drop, so the port is very likely closed.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let api = ClientApi::with_base_url(&format!("http://127.0.0.1:{port}"));
    assert_eq!(api.poll(&my_names()).unwrap(), LiveState::Offline);
}

/// Answers `/ui` and `/game` like the game would, for exactly two requests.
fn fake_client_api(ui_body: &'static str, game_body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(2) {
            let mut stream = stream.unwrap();
            let mut request_line = String::new();
            let mut reader = BufReader::new(&stream);
            reader.read_line(&mut request_line).unwrap();
            // Skip headers.
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 2 {
                line.clear();
            }
            let body = if request_line.contains("/ui") {
                ui_body
            } else {
                game_body
            };
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    format!("http://{address}")
}

#[test]
fn polls_over_http() {
    let base_url = fake_client_api(
        r#"{"activeScreens":[]}"#,
        r#"{"isReplay":false,"displayTime":42.0,"players":[
            {"id":1,"name":"Lithian","type":"user","race":"Prot","result":"Undecided"},
            {"id":2,"name":"Temper","type":"user","race":"Terr","result":"Undecided"}]}"#,
    );
    let game = game_of(
        ClientApi::with_base_url(&base_url)
            .poll(&my_names())
            .unwrap(),
    );
    assert_eq!(game.display_time, 42.0);
    assert_eq!(game.matchup().as_deref(), Some("PvT"));
}

#[test]
fn unexpected_json_is_an_error() {
    let base_url = fake_client_api(r#"{"activeScreens":[]}"#, r#"{"nope":1}"#);
    let result = ClientApi::with_base_url(&base_url).poll(&my_names());
    assert!(
        matches!(result, Err(LiveError::Json("/game", _))),
        "{result:?}"
    );
}
