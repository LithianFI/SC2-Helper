use super::*;
use sc2_analysis::{
    Checkpoint, ChronoMinute, IdleMinute, InjectMinute, KeyTimings, MinuteStats, OpeningTag,
    Period, StartedItem,
};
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
        mmr: None,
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
        actions: vec![],
        map_record: Default::default(),
    }
}

fn analysis(player_id: u8, blocked: f64) -> PlayerAnalysis {
    PlayerAnalysis {
        player_id,
        supply_blocks: vec![Period::new(GameLoop(0), GameLoop::from_seconds(blocked))],
        checkpoints: vec![Checkpoint {
            at: GameLoop(5376),
            workers: 30,
            income: 1200,
        }],
        timings: KeyTimings {
            second_base: Some(GameLoop(1960)),
            first_fight: Some(GameLoop(7000)),
            second_level_upgrade: Some(GameLoop(13000)),
            ..KeyTimings::default()
        },
        chrono: None,
        worker_production: None,
        production: None,
        inject: None,
        larvae: None,
        opening: vec![opening_tag(player_id)],
        opening_build: vec![StartedItem {
            name: "Gateway",
            start_seconds: 40.0,
            is_estimated: false,
            is_research: false,
            supply: 14,
        }],
        minutes: minutes(blocked),
    }
}

/// Two minutes, `blocked` seconds supply blocked in all; the second carries every race's figures.
fn minutes(blocked: f64) -> Vec<MinuteStats> {
    let first = MinuteStats {
        supply_blocked_seconds: blocked,
        supply_blocks: 1,
        workers: 16,
        snapshots: 8,
        unspent_total: 1200.0,
        income_total: 4000.0,
        ..MinuteStats::default()
    };
    let second = MinuteStats {
        workers: 22,
        actions: 180,
        army_lost: 350,
        army_killed: 500,
        chrono: Some(ChronoMinute {
            casts: 1,
            available: 1.5,
            wasted: 0.25,
        }),
        probes: Some(IdleMinute {
            idle_seconds: 3.0,
            possible_seconds: 60.0,
        }),
        inject: Some(InjectMinute {
            injects: 2,
            injected_seconds: 40.0,
            possible_seconds: 55.0,
        }),
        larvae: Some(IdleMinute {
            idle_seconds: 10.0,
            possible_seconds: 50.0,
        }),
        ..MinuteStats::default()
    };
    vec![first, second]
}

fn blocked_seconds(metrics: &PlayerMetrics) -> f64 {
    metrics
        .minutes
        .iter()
        .map(|minute| minute.supply_blocked_seconds)
        .sum()
}

/// Player 1 (the opponent in own games) opens earlier than player 2.
fn opening_tag(player_id: u8) -> OpeningTag {
    let (name, at) = if player_id == 1 {
        ("Early pool", 400)
    } else {
        ("Stargate", 3000)
    };
    OpeningTag {
        name: name.into(),
        at: GameLoop(at),
        detail: format!("p{player_id}"),
    }
}

fn tag_view(tags: &[SummaryTag]) -> Vec<(bool, &str)> {
    tags.iter()
        .map(|tag| (tag.is_own, tag.tag.name.as_str()))
        .collect()
}

/// Takes a database back to before schema version 5 (and so before later ones), to test upgrades.
/// Version 10's dropped columns come back empty; version 8 adds the inject ones itself.
const UNDO_VERSION_5: &str = "DROP TABLE player_build_items; DROP TABLE player_minutes;
    ALTER TABLE players DROP COLUMN mmr;
    ALTER TABLE player_metrics DROP COLUMN first_fight_loop;
    ALTER TABLE player_metrics DROP COLUMN first_upgrade_loop;
    ALTER TABLE player_metrics DROP COLUMN second_level_upgrade_loop;
    ALTER TABLE player_metrics DROP COLUMN fourth_base_loop;
    ALTER TABLE player_metrics ADD COLUMN supply_blocked_seconds REAL;
    ALTER TABLE player_metrics ADD COLUMN supply_block_count INTEGER;
    ALTER TABLE player_metrics ADD COLUMN chrono_casts INTEGER;
    ALTER TABLE player_metrics ADD COLUMN chrono_available REAL;
    ALTER TABLE player_metrics ADD COLUMN chrono_wasted REAL;
    ALTER TABLE player_metrics ADD COLUMN probe_idle_seconds REAL;
    ALTER TABLE player_metrics ADD COLUMN probe_nexus_seconds REAL;
    ALTER TABLE player_metrics ADD COLUMN average_unspent REAL;
    ALTER TABLE player_metrics ADD COLUMN average_income REAL;
    ALTER TABLE player_metrics ADD COLUMN spending_quotient REAL;
    DROP TABLE live_builds; DROP TABLE game_builds; DROP TABLE recordings;
    DROP TABLE opponent_notes; DROP TABLE opponent_labels; DROP TABLE player_tags;
    DROP INDEX games_by_source; ALTER TABLE games DROP COLUMN source;";

fn stamp(path: &str, size: u64) -> FileStamp {
    FileStamp {
        path: path.into(),
        size,
        modified_unix: 1000,
    }
}

fn save(store: &mut Store, file: &FileStamp, replay: &Replay, version: u32) -> i64 {
    save_from(store, GameSource::Own(OWNER), file, replay, version)
}

fn save_reference(store: &mut Store, path: &str, replay: &Replay) -> i64 {
    save_from(store, GameSource::Reference, &stamp(path, 10), replay, 1)
}

fn save_from(
    store: &mut Store,
    source: GameSource,
    file: &FileStamp,
    replay: &Replay,
    version: u32,
) -> i64 {
    let analyses = [analysis(1, 5.0), analysis(2, 12.0)];
    let game = NewGame {
        file,
        source,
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
    assert_eq!(game.opponent_names, ["p1"]);
    assert_eq!(
        (game.owner_race, game.owner_result),
        (Some(Race::Protoss), Some(GameResult::Win))
    );
    assert_eq!(blocked_seconds(game.owner_metrics.as_ref().unwrap()), 12.0);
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
            source: GameSource::Own(OWNER),
        })
    );
    assert_eq!(store.game_file(id + 1).unwrap(), None);
    let reference = save_reference(&mut store, "pro/a.SC2Replay", &replay(100));
    assert_eq!(
        store.game_file(reference).unwrap().unwrap().source,
        GameSource::Reference
    );
}

#[test]
fn reference_games_are_listed_apart_with_all_players() {
    let mut store = Store::open_in_memory().unwrap();
    save_reference(&mut store, "pro/a.SC2Replay", &replay(100));
    assert!(store.games(OWNER).unwrap().is_empty());
    let games = store.reference_games().unwrap();
    assert_eq!(games.len(), 1);
    let matchups: Vec<&str> = games[0]
        .players
        .iter()
        .map(|player| player.matchup.as_str())
        .collect();
    assert_eq!(matchups, vec!["ZvP", "PvZ"]);
    let tags: Vec<&str> = games[0]
        .players
        .iter()
        .flat_map(|player| player.tags.iter().map(|tag| tag.name.as_str()))
        .collect();
    assert_eq!(tags, ["Early pool", "Stargate"], "each player's own tags");
}

#[test]
fn reference_games_give_a_summary_per_player() {
    let mut store = Store::open_in_memory().unwrap();
    save_reference(&mut store, "pro/a.SC2Replay", &replay(100));
    save(&mut store, &stamp("mine/b.SC2Replay", 10), &replay(200), 1);
    let rows = store.reference_player_games().unwrap();
    let views: Vec<(Option<&str>, f64, usize)> = rows
        .iter()
        .map(|row| {
            let metrics = row.owner_metrics.as_ref().unwrap();
            (
                row.matchup.as_deref(),
                blocked_seconds(metrics),
                metrics.checkpoints.len(),
            )
        })
        .collect();
    assert_eq!(views, vec![(Some("ZvP"), 5.0, 1), (Some("PvZ"), 12.0, 1)]);
    assert!(rows.iter().all(|row| row.kind == GameKind::Played));
}

#[test]
fn a_game_both_own_and_reference_is_kept_as_both() {
    let mut store = Store::open_in_memory().unwrap();
    save(&mut store, &stamp("mine/a.SC2Replay", 10), &replay(100), 1);
    save_reference(&mut store, "pro/a.SC2Replay", &replay(100));
    assert_eq!(store.games(OWNER).unwrap().len(), 1);
    assert_eq!(store.reference_games().unwrap().len(), 1);
}

#[test]
fn removing_a_reference_folder_keeps_games_other_folders_hold() {
    let mut store = Store::open_in_memory().unwrap();
    let separator = std::path::MAIN_SEPARATOR;
    let path = |folder: &str, file: &str| format!("{folder}{separator}{file}");
    save_reference(&mut store, &path("pro", "a.SC2Replay"), &replay(100));
    save_reference(&mut store, &path("pro", "b.SC2Replay"), &replay(200));
    save_reference(&mut store, &path("other", "b.SC2Replay"), &replay(200));
    // Shares the name's start, but is another folder.
    save_reference(&mut store, &path("pro2", "c.SC2Replay"), &replay(300));
    save(
        &mut store,
        &stamp(&path("pro", "mine.SC2Replay"), 10),
        &replay(400),
        1,
    );

    assert_eq!(store.remove_reference_folder(Path::new("pro")).unwrap(), 1);
    let left: Vec<i64> = store
        .reference_games()
        .unwrap()
        .iter()
        .map(|game| game.ended_at_unix)
        .collect();
    assert_eq!(left, vec![300, 200]);
    assert_eq!(store.games(OWNER).unwrap().len(), 1, "own games stay");
    assert!(
        store
            .needs_import(&stamp(&path("pro", "a.SC2Replay"), 10), 1)
            .unwrap()
    );
}

#[test]
fn removing_an_own_folder_keeps_reference_games_and_other_folders() {
    let mut store = Store::open_in_memory().unwrap();
    let separator = std::path::MAIN_SEPARATOR;
    let path = |folder: &str, file: &str| format!("{folder}{separator}{file}");
    save(
        &mut store,
        &stamp(&path("mine", "a.SC2Replay"), 10),
        &replay(100),
        1,
    );
    save(
        &mut store,
        &stamp(&path("mine2", "b.SC2Replay"), 10),
        &replay(200),
        1,
    );
    save_reference(&mut store, &path("mine", "pro.SC2Replay"), &replay(300));

    assert_eq!(store.remove_own_folder(Path::new("mine")).unwrap(), 1);
    let left: Vec<i64> = store
        .games(OWNER)
        .unwrap()
        .iter()
        .map(|game| game.ended_at_unix)
        .collect();
    assert_eq!(left, vec![200]);
    assert_eq!(
        store.reference_games().unwrap().len(),
        1,
        "reference games stay"
    );
    assert!(
        store
            .needs_import(&stamp(&path("mine", "a.SC2Replay"), 10), 1)
            .unwrap()
    );
}

#[test]
fn upgrade_to_version_5_keeps_games_as_own() {
    let mut store = Store::open_in_memory().unwrap();
    let id = save(&mut store, &stamp("a.SC2Replay", 10), &replay(100), 1);
    store
        .connection
        .execute_batch(&format!("{UNDO_VERSION_5} PRAGMA user_version = 4;"))
        .unwrap();
    schema::migrate(&store.connection).unwrap();
    assert_eq!(
        store.game_file(id).unwrap().unwrap().source,
        GameSource::Own(OWNER)
    );
}

#[test]
fn player_names_are_the_accounts_names() {
    let mut store = Store::open_in_memory().unwrap();
    save(&mut store, &stamp("a.SC2Replay", 10), &replay(100), 1);
    save(&mut store, &stamp("b.SC2Replay", 10), &replay(200), 1);
    assert_eq!(store.player_names(OWNER).unwrap(), vec!["p2".to_owned()]);
}

#[test]
fn removed_settings_are_gone() {
    let store = Store::open_in_memory().unwrap();
    store.set_setting("a", "1").unwrap();
    store.remove_setting("a").unwrap();
    store.remove_setting("never set").unwrap();
    assert_eq!(store.setting("a").unwrap(), None);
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
fn minutes_timings_and_checkpoints_round_trip() {
    let mut store = Store::open_in_memory().unwrap();
    save(&mut store, &stamp("a.SC2Replay", 10), &replay(100), 1);
    let games = store.games(OWNER).unwrap();
    let metrics = games[0].owner_metrics.as_ref().unwrap();
    let expected = analysis(2, 12.0);
    assert_eq!(metrics.minutes, expected.minutes);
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
        .execute_batch(&format!(
            "UPDATE games SET kind = 'played'; {UNDO_VERSION_5} PRAGMA user_version = 3;"
        ))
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

#[test]
fn tags_are_listed_from_the_summary_players_view() {
    let mut store = Store::open_in_memory().unwrap();
    save(&mut store, &stamp("a.SC2Replay", 10), &replay(100), 1);
    let games = store.games(OWNER).unwrap();
    assert_eq!(
        tag_view(&games[0].tags),
        [(false, "Early pool"), (true, "Stargate")]
    );
    assert_eq!(games[0].tags[1].tag.at, GameLoop(3000));
    assert_eq!(games[0].tags[1].tag.detail, "p2");

    save_reference(&mut store, "pro.SC2Replay", &replay(200));
    let rows = store.reference_player_games().unwrap();
    assert_eq!(
        tag_view(&rows[0].tags),
        [(true, "Early pool"), (false, "Stargate")],
        "player 1's view"
    );
    assert_eq!(
        tag_view(&rows[1].tags),
        [(false, "Early pool"), (true, "Stargate")],
        "player 2's view"
    );
}

/// Two games against OPPONENT: a win as "p1", then a newer loss as "Renamed".
fn store_with_two_opponent_games() -> Store {
    let mut store = Store::open_in_memory().unwrap();
    save(&mut store, &stamp("a.SC2Replay", 10), &replay(100), 1);
    let mut newer = replay(200);
    newer.players[0].name = "Renamed".into();
    newer.players[0].result = GameResult::Win;
    newer.players[1].result = GameResult::Loss;
    save(&mut store, &stamp("b.SC2Replay", 10), &newer, 1);
    store
}

#[test]
fn opponents_sum_up_games_names_and_openings() {
    let store = store_with_two_opponent_games();
    let opponents = store.opponents(GameModes::WithTeamGames).unwrap();
    assert_eq!(opponents.len(), 1, "the owner is not their own opponent");
    let opponent = &opponents[0];
    assert_eq!(opponent.toon, OPPONENT);
    assert_eq!(opponent.name, "Renamed");
    assert_eq!(opponent.other_names, ["p1"]);
    assert_eq!(opponent.races, [Race::Zerg]);
    assert_eq!((opponent.games, opponent.wins, opponent.losses), (2, 1, 1));
    assert_eq!(opponent.last_played_unix, 200);
    assert_eq!(opponent.common_tags, [("Early pool".to_string(), 2)]);
    assert!(opponent.note.is_empty() && opponent.labels.is_empty());
}

#[test]
fn notes_and_labels_survive_reimports() {
    let mut store = store_with_two_opponent_games();
    store
        .set_opponent_note(OPPONENT, "  Cannon rushes on small maps ", 500)
        .unwrap();
    let labels = ["cheeser", " ", "Cheeser", "proxy"].map(String::from);
    store.set_opponent_labels(OPPONENT, &labels).unwrap();
    // Re-importing rewrites the game rows.
    save(&mut store, &stamp("a.SC2Replay", 11), &replay(100), 2);

    let opponent = &store.opponents(GameModes::WithTeamGames).unwrap()[0];
    assert_eq!(opponent.note, "Cannon rushes on small maps");
    assert_eq!(opponent.labels, ["cheeser", "proxy"]);
    assert_eq!(
        store.opponent_labels_in_use().unwrap(),
        ["cheeser", "proxy"]
    );

    store.set_opponent_note(OPPONENT, "", 600).unwrap();
    store.set_opponent_labels(OPPONENT, &[]).unwrap();
    let opponent = &store.opponents(GameModes::WithTeamGames).unwrap()[0];
    assert!(opponent.note.is_empty() && opponent.labels.is_empty());
}

#[test]
fn opponents_are_found_by_any_name_they_used() {
    let store = store_with_two_opponent_games();
    let found = |name: &str, regions: &[u8]| {
        store
            .opponents_named(name, regions, GameModes::WithTeamGames)
            .unwrap()
            .len()
    };
    assert_eq!(found("renamed", &[2]), 1, "case is ignored");
    assert_eq!(found("p1", &[2]), 1, "an earlier name");
    assert_eq!(found("<CLAN>Renamed", &[2]), 1);
    assert_eq!(found("[CLAN] Renamed", &[2]), 1);
    assert_eq!(found("Renamed", &[1]), 0, "another region");
    assert_eq!(found("Someone", &[2]), 0);
    assert_eq!(found("", &[2]), 0);
}

#[test]
fn opponent_games_carry_their_openings() {
    let store = store_with_two_opponent_games();
    let games = store
        .opponent_games(OPPONENT, GameModes::WithTeamGames)
        .unwrap();
    assert_eq!(
        games
            .iter()
            .map(|game| (game.ended_at_unix, game.name.as_str(), game.owner_result))
            .collect::<Vec<_>>(),
        [
            (200, "Renamed", GameResult::Loss),
            (100, "p1", GameResult::Win)
        ]
    );
    assert_eq!(games[0].matchup, "PvZ");
    assert_eq!(games[0].tags[0].name, "Early pool");
    assert!(
        store
            .opponent_games(OWNER, GameModes::WithTeamGames)
            .unwrap()
            .is_empty()
    );
}

const TEAMMATE: ToonHandle = ToonHandle {
    region: 2,
    realm: 1,
    id: 3,
};
const TEAM_ONLY_OPPONENT: ToonHandle = ToonHandle {
    region: 2,
    realm: 1,
    id: 4,
};

/// A 2v2: the owner and a teammate (team 1) against OPPONENT and TEAM_ONLY_OPPONENT (team 0).
fn team_game(ended_at_unix: i64) -> Replay {
    let mut game = replay(ended_at_unix);
    let mut teammate = player(3, TEAMMATE, Race::Terran, GameResult::Win);
    teammate.team = 1;
    let mut other = player(4, TEAM_ONLY_OPPONENT, Race::Zerg, GameResult::Loss);
    other.team = 0;
    game.players.extend([teammate, other]);
    game
}

#[test]
fn without_team_games_opponents_count_only_1v1s() {
    let mut store = store_with_two_opponent_games();
    save(&mut store, &stamp("team.SC2Replay", 10), &team_game(300), 1);

    let with_team = store.opponents(GameModes::WithTeamGames).unwrap();
    let toons: Vec<ToonHandle> = with_team.iter().map(|opponent| opponent.toon).collect();
    assert_eq!(
        toons,
        [OPPONENT, TEAM_ONLY_OPPONENT],
        "teammates are not opponents"
    );
    assert_eq!(with_team[0].games, 3);

    let one_vs_one = store.opponents(GameModes::OneVsOneOnly).unwrap();
    assert_eq!(one_vs_one.len(), 1, "met only in a team game");
    assert_eq!(
        (one_vs_one[0].games, one_vs_one[0].last_played_unix),
        (2, 200)
    );
    assert_eq!(
        store
            .opponent_games(OPPONENT, GameModes::OneVsOneOnly)
            .unwrap()
            .len(),
        2
    );
    let found = |name: &str| {
        store
            .opponents_named(name, &[2], GameModes::OneVsOneOnly)
            .unwrap()
            .len()
    };
    assert_eq!((found("Renamed"), found("p4")), (1, 0));
}

fn live_build(
    ended_at_unix: i64,
    duration_seconds: f64,
    matchup: &str,
    build_id: &str,
) -> LiveBuild {
    LiveBuild {
        ended_at_unix,
        duration_seconds,
        matchup: matchup.into(),
        build_id: build_id.into(),
    }
}

#[test]
fn live_builds_match_the_replay_by_matchup_length_and_end() {
    let mut store = Store::open_in_memory().unwrap();
    // 600 s long, saved at 1000.
    let game = save(&mut store, &stamp("a.SC2Replay", 10), &replay(1000), 1);
    assert_eq!(
        store.planned_build(game, "PvZ").unwrap(),
        PlannedBuild::Unknown
    );

    for record in [
        live_build(990, 640.0, "PvZ", "PvZ/too-long.toml"),
        live_build(990, 598.0, "PvT", "PvT/other-matchup.toml"),
        live_build(300, 600.0, "PvZ", "PvZ/an-earlier-game.toml"),
        live_build(950, 597.0, "PvZ", "PvZ/further-off.toml"),
        live_build(980, 597.0, "PvZ", "PvZ/blink.toml"),
    ] {
        store.record_live_build(&record).unwrap();
    }
    assert_eq!(
        store.planned_build(game, "PvZ").unwrap(),
        PlannedBuild::Live("PvZ/blink.toml".into())
    );
}

#[test]
fn a_live_build_against_random_matches_the_race_they_rolled() {
    let mut store = Store::open_in_memory().unwrap();
    let game = save(&mut store, &stamp("a.SC2Replay", 10), &replay(1000), 1);
    for record in [
        live_build(1000, 600.0, "TvR", "TvR/other-side.toml"),
        live_build(995, 600.0, "PvR", "PvR/safe.toml"),
    ] {
        store.record_live_build(&record).unwrap();
    }
    assert_eq!(
        store.planned_build(game, "PvZ").unwrap(),
        PlannedBuild::Live("PvR/safe.toml".into())
    );
}

#[test]
fn a_picked_build_wins_over_live_and_survives_reimports() {
    let mut store = Store::open_in_memory().unwrap();
    let game = save(&mut store, &stamp("a.SC2Replay", 10), &replay(1000), 1);
    store
        .record_live_build(&live_build(1000, 600.0, "PvZ", "PvZ/blink.toml"))
        .unwrap();
    store
        .pick_game_build(game, Some("PvZ/glaives.toml"))
        .unwrap();
    store
        .pick_game_build(game, Some("PvZ/stalkers.toml"))
        .unwrap();
    // Re-importing rewrites the game rows, with a new id.
    let game = save(&mut store, &stamp("a.SC2Replay", 11), &replay(1000), 2);
    assert_eq!(
        store.planned_build(game, "PvZ").unwrap(),
        PlannedBuild::Picked("PvZ/stalkers.toml".into())
    );
    assert!(store.pick_game_build(9999, Some("PvZ/blink.toml")).is_err());
}

#[test]
fn picking_no_plan_wins_over_live() {
    let mut store = Store::open_in_memory().unwrap();
    let game = save(&mut store, &stamp("a.SC2Replay", 10), &replay(1000), 1);
    store
        .record_live_build(&live_build(1000, 600.0, "PvZ", "PvZ/blink.toml"))
        .unwrap();
    store
        .pick_game_build(game, Some("PvZ/stalkers.toml"))
        .unwrap();
    store.pick_game_build(game, None).unwrap();
    assert_eq!(
        store.planned_build(game, "PvZ").unwrap(),
        PlannedBuild::NoPlan
    );
}

#[test]
fn owner_rating_is_listed_for_one_versus_one_only() {
    let mut store = Store::open_in_memory().unwrap();
    let rated = |ended_at_unix| {
        let mut replay = replay(ended_at_unix);
        for player in &mut replay.players {
            player.mmr = Some(4000 + u32::from(player.player_id));
        }
        replay
    };
    save(&mut store, &stamp("solo.SC2Replay", 10), &rated(100), 1);
    let mut team_game = rated(200);
    team_game.players.push(Player {
        team: 1,
        ..player(
            3,
            ToonHandle { id: 3, ..OPPONENT },
            Race::Terran,
            GameResult::Win,
        )
    });
    save(&mut store, &stamp("team.SC2Replay", 10), &team_game, 1);

    let ratings: Vec<_> = store
        .games(OWNER)
        .unwrap()
        .iter()
        .map(|game| game.owner_mmr)
        .collect();
    // Newest first.
    assert_eq!(ratings, [None, Some(4002)]);
}

#[test]
fn opponents_carry_their_latest_known_rating() {
    let mut store = Store::open_in_memory().unwrap();
    let rated = |ended_at_unix, mmr| {
        let mut game = replay(ended_at_unix);
        game.players[0].mmr = mmr;
        game
    };
    save(
        &mut store,
        &stamp("a.SC2Replay", 10),
        &rated(100, Some(3500)),
        1,
    );
    save(
        &mut store,
        &stamp("b.SC2Replay", 10),
        &rated(200, Some(3600)),
        1,
    );
    // The newest game has no rating, so the one before it counts.
    save(&mut store, &stamp("c.SC2Replay", 10), &rated(300, None), 1);
    let opponent = &store.opponents(GameModes::WithTeamGames).unwrap()[0];
    assert_eq!(opponent.mmr, Some(3600));
}

fn opening_query<'a>(source: GameSource, matchup: &'a str, tag: &'a str) -> OpeningQuery<'a> {
    OpeningQuery {
        source,
        matchup,
        tag,
        map: None,
        opponent_tag: None,
        min_duration: None,
        player_name: None,
        since_unix: None,
        requires_win: false,
    }
}

#[test]
fn opening_games_are_the_owners_own_with_their_build() {
    let mut store = Store::open_in_memory().unwrap();
    save(&mut store, &stamp("a.SC2Replay", 10), &replay(100), 1);
    let games = store
        .opening_games(&opening_query(GameSource::Own(OWNER), "PvZ", "Stargate"))
        .unwrap();
    assert_eq!(games.len(), 1);
    assert_eq!(
        (games[0].player_id, games[0].opponent.as_deref()),
        (2, Some("p1"))
    );
    let items: Vec<_> = games[0]
        .items
        .iter()
        .map(|item| (item.name, item.supply))
        .collect();
    assert_eq!(items, [("Gateway", 14)]);
    // The opponent's opening is not the owner's.
    let theirs = opening_query(GameSource::Own(OWNER), "ZvP", "Early pool");
    assert!(store.opening_games(&theirs).unwrap().is_empty());
}

#[test]
fn opening_games_of_reference_games_are_any_players() {
    let mut store = Store::open_in_memory().unwrap();
    save_reference(&mut store, "pro/a.SC2Replay", &replay(100));
    let query = opening_query(GameSource::Reference, "ZvP", "Early pool");
    let games = store.opening_games(&query).unwrap();
    assert_eq!(
        games.iter().map(|game| game.player_id).collect::<Vec<_>>(),
        [1]
    );
    let elsewhere = OpeningQuery {
        map: Some("Other LE"),
        ..query
    };
    assert!(store.opening_games(&elsewhere).unwrap().is_empty());
    // Reference games are not the owner's.
    let own = opening_query(GameSource::Own(OWNER), "ZvP", "Early pool");
    assert!(store.opening_games(&own).unwrap().is_empty());
}

#[test]
fn opening_games_keep_only_games_matching_the_filters() {
    let mut store = Store::open_in_memory().unwrap();
    save_reference(&mut store, "pro/a.SC2Replay", &replay(100));
    let query = opening_query(GameSource::Reference, "PvZ", "Stargate");
    let count = |query: OpeningQuery<'_>| store.opening_games(&query).unwrap().len();
    // The game: p2 (Protoss, Stargate) beat p1 (Zerg, Early pool), ended at 100, 10 minutes long.
    let matching = OpeningQuery {
        opponent_tag: Some("Early pool"),
        min_duration: Some(GameLoop(13440)),
        player_name: Some("p2"),
        since_unix: Some(100),
        requires_win: true,
        ..query
    };
    assert_eq!(count(matching), 1);
    let missing = [
        OpeningQuery {
            opponent_tag: Some("Stargate"),
            ..query
        },
        OpeningQuery {
            min_duration: Some(GameLoop(13441)),
            ..query
        },
        OpeningQuery {
            player_name: Some("p1"),
            ..query
        },
        OpeningQuery {
            since_unix: Some(101),
            ..query
        },
    ];
    for query in missing {
        assert_eq!(count(query), 0, "{query:?}");
    }
    let losers = OpeningQuery {
        requires_win: true,
        ..opening_query(GameSource::Reference, "ZvP", "Early pool")
    };
    assert_eq!(count(losers), 0);
}

#[test]
fn build_games_are_the_ones_picked_or_recorded_live_with_it() {
    let mut store = Store::open_in_memory().unwrap();
    let live = save(&mut store, &stamp("live.SC2Replay", 10), &replay(1000), 1);
    let picked = save(&mut store, &stamp("picked.SC2Replay", 10), &replay(5000), 1);
    let repicked = save(
        &mut store,
        &stamp("repicked.SC2Replay", 10),
        &replay(9000),
        1,
    );
    save(&mut store, &stamp("other.SC2Replay", 10), &replay(20000), 1);
    store
        .record_live_build(&live_build(1000, 600.0, "PvZ", "PvZ/blink.toml"))
        .unwrap();
    store
        .record_live_build(&live_build(9000, 600.0, "PvZ", "PvZ/blink.toml"))
        .unwrap();
    store
        .pick_game_build(picked, Some("PvZ/blink.toml"))
        .unwrap();
    // Recorded live with it, but the user says it was another build.
    store
        .pick_game_build(repicked, Some("PvZ/glaives.toml"))
        .unwrap();

    let games = store.build_games("PvZ/blink.toml").unwrap();
    let found: Vec<(i64, GameResult, Option<&str>)> = games
        .iter()
        .map(|game| (game.game_id, game.owner_result, game.opponent.as_deref()))
        .collect();
    assert_eq!(
        found,
        [
            (picked, GameResult::Win, Some("p1")),
            (live, GameResult::Win, Some("p1"))
        ]
    );
    assert_eq!(games[0].matchup, "PvZ");
    assert_eq!(store.build_games("PvZ/glaives.toml").unwrap().len(), 1);
}
