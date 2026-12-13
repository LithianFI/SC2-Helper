use super::*;
use sc2_analysis::{Checkpoint, Economy, KeyTimings, Period};
use sc2_model::{Player, ToonHandle};

const OWNER: ToonHandle = ToonHandle {
    region: 2,
    realm: 1,
    id: 1,
};
const OPPONENT: ToonHandle = ToonHandle {
    region: 2,
    realm: 1,
    id: 2,
};

fn player(player_id: u8, toon: ToonHandle, race: Race, result: GameResult) -> Player {
    Player {
        player_id,
        user_id: Some(u32::from(player_id) - 1),
        name: format!("p{player_id}"),
        clan_tag: None,
        race,
        result,
        team: player_id - 1,
        toon,
        is_human: true,
    }
}

fn replay(ended_at_unix: i64) -> Replay {
    Replay {
        map: "Test LE".into(),
        ended_at_unix,
        game_build: 98745,
        duration: GameLoop(13440),
        players: vec![
            player(1, OPPONENT, Race::Zerg, GameResult::Loss),
            player(2, OWNER, Race::Protoss, GameResult::Win),
        ],
        builds: vec![],
        stats: vec![],
        units: vec![],
        commands: vec![],
    }
}

fn analysis(player_id: u8, blocked: f64) -> PlayerAnalysis {
    PlayerAnalysis {
        player_id,
        supply_blocks: vec![Period::new(GameLoop(0), GameLoop::from_seconds(blocked))],
        supply_blocked_seconds: blocked,
        checkpoints: vec![Checkpoint {
            at: GameLoop(5376),
            workers: 30,
            income: 1200,
        }],
        economy: Some(Economy {
            average_unspent: 400.0,
            average_income: 1500.0,
            spending_quotient: 80.0,
        }),
        timings: KeyTimings {
            second_base: Some(GameLoop(1960)),
            ..KeyTimings::default()
        },
        chrono: None,
        probe_production: None,
    }
}

fn stamp(path: &str, size: u64) -> FileStamp {
    FileStamp {
        path: path.into(),
        size,
        modified_unix: 1000,
    }
}

fn save(store: &mut Store, file: &FileStamp, replay: &Replay, version: u32) -> i64 {
    let analyses = [analysis(1, 5.0), analysis(2, 12.0)];
    let game = NewGame {
        file,
        owner: OWNER,
        kind: GameKind::Played,
        replay,
        analyses: &analyses,
    };
    store.save_game(&game, version).unwrap()
}

#[test]
fn saved_game_is_listed_with_owner_view() {
    let mut store = Store::open_in_memory().unwrap();
    save(&mut store, &stamp("a.SC2Replay", 10), &replay(100), 1);

    let games = store.games(OWNER).unwrap();
    assert_eq!(games.len(), 1);
    let game = &games[0];
    assert_eq!(game.matchup.as_deref(), Some("PvZ"));
    assert_eq!(
        (game.owner_race, game.owner_result),
        (Some(Race::Protoss), Some(GameResult::Win))
    );
    assert_eq!(
        game.owner_metrics.as_ref().unwrap().supply_blocked_seconds,
        12.0
    );
    assert!(
        store.games(OPPONENT).unwrap().is_empty(),
        "listed per owner"
    );
}

#[test]
fn files_are_imported_once_unless_changed_or_outdated() {
    let mut store = Store::open_in_memory().unwrap();
    let file = stamp("a.SC2Replay", 10);
    assert!(store.needs_import(&file, 1).unwrap());
    save(&mut store, &file, &replay(100), 1);
    assert!(!store.needs_import(&file, 1).unwrap());
    assert!(
        store.needs_import(&stamp("a.SC2Replay", 11), 1).unwrap(),
        "changed size"
    );
    assert!(store.needs_import(&file, 2).unwrap(), "newer analysis");
}

#[test]
fn same_game_from_two_files_is_stored_once() {
    let mut store = Store::open_in_memory().unwrap();
    save(&mut store, &stamp("a.SC2Replay", 10), &replay(100), 1);
    save(
        &mut store,
        &stamp("copy of a.SC2Replay", 10),
        &replay(100),
        1,
    );
    save(&mut store, &stamp("b.SC2Replay", 10), &replay(200), 1);
    assert_eq!(store.games(OWNER).unwrap().len(), 2);
}

#[test]
fn failures_are_remembered() {
    let mut store = Store::open_in_memory().unwrap();
    let file = stamp("broken.SC2Replay", 3);
    store.save_failure(&file, "not a replay", 1).unwrap();
    assert!(!store.needs_import(&file, 1).unwrap());
    assert_eq!(
        store.failed_files().unwrap(),
        vec![(PathBuf::from("broken.SC2Replay"), "not a replay".to_owned())]
    );
}

#[test]
fn very_short_games_are_not_listed() {
    let mut store = Store::open_in_memory().unwrap();
    let mut short = replay(100);
    short.duration = GameLoop(MIN_GAME_DURATION.0 - 1);
    save(&mut store, &stamp("short.SC2Replay", 10), &short, 1);
    save(&mut store, &stamp("long.SC2Replay", 10), &replay(200), 1);
    let games = store.games(OWNER).unwrap();
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].ended_at_unix, 200);
}

#[test]
fn game_file_finds_the_replay_and_owner() {
    let mut store = Store::open_in_memory().unwrap();
    let id = save(&mut store, &stamp("a.SC2Replay", 10), &replay(100), 1);
    assert_eq!(
        store.game_file(id).unwrap(),
        Some(GameFile {
            path: PathBuf::from("a.SC2Replay"),
            owner: OWNER,
        })
    );
    assert_eq!(store.game_file(id + 1).unwrap(), None);
}

#[test]
fn player_names_are_the_accounts_names() {
    let mut store = Store::open_in_memory().unwrap();
    save(&mut store, &stamp("a.SC2Replay", 10), &replay(100), 1);
    save(&mut store, &stamp("b.SC2Replay", 10), &replay(200), 1);
    assert_eq!(store.player_names(OWNER).unwrap(), vec!["p2".to_owned()]);
}

#[test]
fn settings_round_trip_and_overwrite() {
    let store = Store::open_in_memory().unwrap();
    assert_eq!(store.setting("build.PvZ").unwrap(), None);
    store.set_setting("build.PvZ", "PvZ/a.toml").unwrap();
    store.set_setting("build.PvZ", "PvZ/b.toml").unwrap();
    assert_eq!(
        store.setting("build.PvZ").unwrap().as_deref(),
        Some("PvZ/b.toml")
    );
}

#[test]
fn economy_timings_and_checkpoints_round_trip() {
    let mut store = Store::open_in_memory().unwrap();
    save(&mut store, &stamp("a.SC2Replay", 10), &replay(100), 1);
    let games = store.games(OWNER).unwrap();
    let metrics = games[0].owner_metrics.as_ref().unwrap();
    let expected = analysis(2, 12.0);
    assert_eq!(metrics.economy, expected.economy);
    assert_eq!(metrics.timings, expected.timings);
    assert_eq!(metrics.checkpoints, expected.checkpoints);
}

#[test]
fn upgrade_to_version_4_marks_games_against_the_ai() {
    let mut store = Store::open_in_memory().unwrap();
    let mut versus_ai = replay(100);
    versus_ai.players[0].is_human = false;
    save(&mut store, &stamp("ai.SC2Replay", 10), &versus_ai, 1);
    save(&mut store, &stamp("human.SC2Replay", 10), &replay(200), 1);
    // As a version 3 database would have stored them.
    store
        .connection
        .execute_batch("UPDATE games SET kind = 'played'; PRAGMA user_version = 3;")
        .unwrap();
    schema::migrate(&store.connection).unwrap();
    let kinds: Vec<(i64, GameKind)> = store
        .games(OWNER)
        .unwrap()
        .into_iter()
        .map(|game| (game.ended_at_unix, game.kind))
        .collect();
    assert_eq!(
        kinds,
        vec![(200, GameKind::Played), (100, GameKind::VersusAi)]
    );
}
