use rusqlite::Connection;

/// One step per schema version, in order: step `n` (from 0) upgrades to version `n + 1`.
/// Add a step here when the schema changes.
const MIGRATIONS: &[&str] = &[
    SCHEMA_V1, SCHEMA_V2, SCHEMA_V3, SCHEMA_V4, SCHEMA_V5, SCHEMA_V6, SCHEMA_V7, SCHEMA_V8,
    SCHEMA_V9, SCHEMA_V10, SCHEMA_V11, SCHEMA_V12, SCHEMA_V13, SCHEMA_V14, SCHEMA_V15, SCHEMA_V16,
];

#[cfg(test)]
const SCHEMA_VERSION: i32 = MIGRATIONS.len() as i32;

const SCHEMA_V1: &str = "
CREATE TABLE games (
    id               INTEGER PRIMARY KEY,
    -- Identifies the game regardless of file name, so copies are stored once.
    game_key         TEXT NOT NULL UNIQUE,
    owner_toon       TEXT NOT NULL,
    kind             TEXT NOT NULL,
    map              TEXT NOT NULL,
    ended_at_unix    INTEGER NOT NULL,
    duration_loops   INTEGER NOT NULL,
    game_build       INTEGER NOT NULL,
    analysis_version INTEGER NOT NULL
);
CREATE INDEX games_by_owner ON games (owner_toon, ended_at_unix);

CREATE TABLE players (
    game_id   INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    player_id INTEGER NOT NULL,
    name      TEXT NOT NULL,
    clan_tag  TEXT,
    race      TEXT NOT NULL,
    result    TEXT NOT NULL,
    team      INTEGER NOT NULL,
    toon      TEXT NOT NULL,
    is_human  INTEGER NOT NULL,
    -- From that player's point of view, e.g. PvZ.
    matchup   TEXT NOT NULL,
    PRIMARY KEY (game_id, player_id)
);
CREATE INDEX players_by_toon ON players (toon);

CREATE TABLE player_metrics (
    game_id                INTEGER NOT NULL,
    player_id              INTEGER NOT NULL,
    supply_blocked_seconds REAL NOT NULL,
    supply_block_count     INTEGER NOT NULL,
    chrono_casts           INTEGER,
    chrono_available       REAL,
    chrono_wasted          REAL,
    probe_idle_seconds     REAL,
    probe_nexus_seconds    REAL,
    PRIMARY KEY (game_id, player_id),
    FOREIGN KEY (game_id, player_id) REFERENCES players (game_id, player_id) ON DELETE CASCADE
);

CREATE TABLE player_workers (
    game_id   INTEGER NOT NULL,
    player_id INTEGER NOT NULL,
    at_loop   INTEGER NOT NULL,
    workers   INTEGER NOT NULL,
    PRIMARY KEY (game_id, player_id, at_loop),
    FOREIGN KEY (game_id, player_id) REFERENCES players (game_id, player_id) ON DELETE CASCADE
);

-- Every replay file seen, so unchanged files are not parsed again.
CREATE TABLE files (
    path             TEXT PRIMARY KEY,
    size             INTEGER NOT NULL,
    modified_unix    INTEGER NOT NULL,
    game_id          INTEGER REFERENCES games (id) ON DELETE SET NULL,
    error            TEXT,
    analysis_version INTEGER NOT NULL
);
";

/// App preferences as key/value text, e.g. the build picked for a matchup.
const SCHEMA_V2: &str = "
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
";

/// Economy and key timings per player; checkpoints gain income and replace `player_workers`.
/// Existing rows are refilled by re-importing, which the analysis version bump that came
/// with this triggers.
const SCHEMA_V3: &str = "
ALTER TABLE player_metrics ADD COLUMN average_unspent REAL;
ALTER TABLE player_metrics ADD COLUMN average_income REAL;
ALTER TABLE player_metrics ADD COLUMN spending_quotient REAL;
ALTER TABLE player_metrics ADD COLUMN second_base_loop INTEGER;
ALTER TABLE player_metrics ADD COLUMN third_base_loop INTEGER;
ALTER TABLE player_metrics ADD COLUMN first_gas_loop INTEGER;
ALTER TABLE player_metrics ADD COLUMN cybernetics_core_loop INTEGER;

CREATE TABLE player_checkpoints (
    game_id   INTEGER NOT NULL,
    player_id INTEGER NOT NULL,
    at_loop   INTEGER NOT NULL,
    workers   INTEGER NOT NULL,
    -- Minerals + gas per minute.
    income    INTEGER NOT NULL,
    PRIMARY KEY (game_id, player_id, at_loop),
    FOREIGN KEY (game_id, player_id) REFERENCES players (game_id, player_id) ON DELETE CASCADE
);
DROP TABLE player_workers;
";

/// Games against the AI get their own kind; reclassifies those already stored.
const SCHEMA_V4: &str = "
UPDATE games SET kind = 'vs_ai'
WHERE kind = 'played' AND EXISTS (
    SELECT 1 FROM players opponent
    JOIN players owner ON owner.game_id = opponent.game_id AND owner.toon = games.owner_toon
    WHERE opponent.game_id = games.id AND opponent.team <> owner.team AND opponent.is_human = 0
);
";

/// Reference games (e.g. pro replay packs) are kept apart from the owners' own games;
/// they have no owner, so their `owner_toon` is empty.
const SCHEMA_V5: &str = "
ALTER TABLE games ADD COLUMN source TEXT NOT NULL DEFAULT 'own';
CREATE INDEX games_by_source ON games (source, ended_at_unix);
";

/// Opening tags found by analysis, one per tag name and player. Filled by re-importing,
/// which the analysis version bump that came with this triggers.
const SCHEMA_V6: &str = "
CREATE TABLE player_tags (
    game_id   INTEGER NOT NULL,
    player_id INTEGER NOT NULL,
    tag       TEXT NOT NULL,
    at_loop   INTEGER NOT NULL,
    detail    TEXT NOT NULL,
    PRIMARY KEY (game_id, player_id, tag),
    FOREIGN KEY (game_id, player_id) REFERENCES players (game_id, player_id) ON DELETE CASCADE
);
";

/// The owners' notes and labels on opponents, by account so re-imports keep them.
const SCHEMA_V7: &str = "
CREATE TABLE opponent_notes (
    toon         TEXT PRIMARY KEY,
    note         TEXT NOT NULL,
    updated_unix INTEGER NOT NULL
);
CREATE TABLE opponent_labels (
    toon  TEXT NOT NULL,
    label TEXT NOT NULL,
    PRIMARY KEY (toon, label)
);
";

/// Zerg inject uptime. Filled by re-importing, which the analysis version bump that came
/// with this triggers.
const SCHEMA_V8: &str = "
ALTER TABLE player_metrics ADD COLUMN inject_count INTEGER;
ALTER TABLE player_metrics ADD COLUMN inject_seconds REAL;
ALTER TABLE player_metrics ADD COLUMN inject_possible_seconds REAL;
";

/// The build that ran in live games, matched to replays when a game page opens (the replay
/// may be imported before the live record exists); and the build picked for a game, by
/// game key so re-imports keep it.
const SCHEMA_V9: &str = "
CREATE TABLE live_builds (
    ended_at_unix    INTEGER NOT NULL,
    duration_seconds REAL NOT NULL,
    matchup          TEXT NOT NULL,
    build_id         TEXT NOT NULL
);
CREATE INDEX live_builds_by_time ON live_builds (ended_at_unix);
CREATE TABLE game_builds (
    game_key TEXT PRIMARY KEY,
    build_id TEXT NOT NULL
);
";

/// Time-based figures by game minute, so any time range can be worked out; they replace the
/// whole-game columns. Filled by re-importing, which the analysis version bump that came with
/// this triggers.
const SCHEMA_V10: &str = "
CREATE TABLE player_minutes (
    game_id                 INTEGER NOT NULL,
    player_id               INTEGER NOT NULL,
    minute                  INTEGER NOT NULL,
    supply_blocked_seconds  REAL NOT NULL,
    supply_blocks           INTEGER NOT NULL,
    workers                 INTEGER NOT NULL,
    snapshots               INTEGER NOT NULL,
    unspent_total           REAL NOT NULL,
    income_total            REAL NOT NULL,
    chrono_casts            INTEGER,
    chrono_available        REAL,
    chrono_wasted           REAL,
    probe_idle_seconds      REAL,
    probe_possible_seconds  REAL,
    injects                 INTEGER,
    inject_seconds          REAL,
    inject_possible_seconds REAL,
    larva_idle_seconds      REAL,
    larva_possible_seconds  REAL,
    PRIMARY KEY (game_id, player_id, minute),
    FOREIGN KEY (game_id, player_id) REFERENCES players (game_id, player_id) ON DELETE CASCADE
);
ALTER TABLE player_metrics DROP COLUMN supply_blocked_seconds;
ALTER TABLE player_metrics DROP COLUMN supply_block_count;
ALTER TABLE player_metrics DROP COLUMN chrono_casts;
ALTER TABLE player_metrics DROP COLUMN chrono_available;
ALTER TABLE player_metrics DROP COLUMN chrono_wasted;
ALTER TABLE player_metrics DROP COLUMN probe_idle_seconds;
ALTER TABLE player_metrics DROP COLUMN probe_nexus_seconds;
ALTER TABLE player_metrics DROP COLUMN average_unspent;
ALTER TABLE player_metrics DROP COLUMN average_income;
ALTER TABLE player_metrics DROP COLUMN spending_quotient;
ALTER TABLE player_metrics DROP COLUMN inject_count;
ALTER TABLE player_metrics DROP COLUMN inject_seconds;
ALTER TABLE player_metrics DROP COLUMN inject_possible_seconds;
";

/// APM and army trades per minute; first fight and upgrade starts per game. Filled by the
/// re-import the analysis version bump that came with this triggers.
const SCHEMA_V11: &str = "
ALTER TABLE player_minutes ADD COLUMN actions INTEGER NOT NULL DEFAULT 0;
ALTER TABLE player_minutes ADD COLUMN army_lost INTEGER NOT NULL DEFAULT 0;
ALTER TABLE player_minutes ADD COLUMN army_killed INTEGER NOT NULL DEFAULT 0;
ALTER TABLE player_metrics ADD COLUMN first_fight_loop INTEGER;
ALTER TABLE player_metrics ADD COLUMN first_upgrade_loop INTEGER;
ALTER TABLE player_metrics ADD COLUMN second_level_upgrade_loop INTEGER;
";

/// Each player's matchmaking rating going into the game, from the replay's metadata. Filled by
/// the re-import the analysis version bump that came with this triggers.
const SCHEMA_V12: &str = "
ALTER TABLE players ADD COLUMN mmr INTEGER;
";

/// Each player's opening build, workers left out, for timing one opening over many games. Filled
/// by the re-import the analysis version bump that came with this triggers.
const SCHEMA_V13: &str = "
CREATE TABLE player_build_items (
    game_id       INTEGER NOT NULL,
    player_id     INTEGER NOT NULL,
    position      INTEGER NOT NULL,
    name          TEXT NOT NULL,
    start_seconds REAL NOT NULL,
    is_estimated  INTEGER NOT NULL,
    is_research   INTEGER NOT NULL,
    supply        INTEGER NOT NULL,
    PRIMARY KEY (game_id, player_id, position),
    FOREIGN KEY (game_id, player_id) REFERENCES players (game_id, player_id) ON DELETE CASCADE
);
";

/// A game's picked build may be none: no plan, chosen on its page. SQLite cannot drop NOT NULL
/// in place, so the table is rebuilt.
const SCHEMA_V14: &str = "
CREATE TABLE game_builds_v14 (
    game_key TEXT PRIMARY KEY,
    build_id TEXT
);
INSERT INTO game_builds_v14 (game_key, build_id) SELECT game_key, build_id FROM game_builds;
DROP TABLE game_builds;
ALTER TABLE game_builds_v14 RENAME TO game_builds;
";

/// OBS recordings the app made of live games, matched to replays like `live_builds`.
const SCHEMA_V15: &str = "
CREATE TABLE recordings (
    path             TEXT NOT NULL,
    started_at_unix  INTEGER NOT NULL,
    ended_at_unix    INTEGER NOT NULL,
    duration_seconds REAL NOT NULL
);
CREATE INDEX recordings_by_time ON recordings (ended_at_unix);
";

/// Filled by the re-import the analysis version bump that came with this triggers.
const SCHEMA_V16: &str = "
ALTER TABLE player_metrics ADD COLUMN fourth_base_loop INTEGER;
";

/// Runs the steps the database has not had, in one transaction so a failing step leaves
/// it as it was. The version is recorded per step, so it always names the last step run.
pub fn migrate(connection: &Connection) -> rusqlite::Result<()> {
    // Has no effect inside a transaction, so it is set first.
    connection.pragma_update(None, "foreign_keys", true)?;
    let transaction = connection.unchecked_transaction()?;
    let version: i32 = transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
    for (step_version, step) in (1..).zip(MIGRATIONS) {
        if step_version > version {
            transaction.execute_batch(step)?;
            transaction.pragma_update(None, "user_version", step_version)?;
        }
    }
    transaction.commit()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_a_version_2_database() {
        let connection = Connection::open_in_memory().unwrap();
        connection.execute_batch(SCHEMA_V1).unwrap();
        connection.execute_batch(SCHEMA_V2).unwrap();
        connection.pragma_update(None, "user_version", 2).unwrap();
        migrate(&connection).unwrap();
        let version: i32 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
        let has_old_table: bool = connection
            .query_row(
                "SELECT count(*) > 0 FROM sqlite_master WHERE name = 'player_workers'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!has_old_table);
    }

    #[test]
    fn a_failing_step_leaves_the_database_unchanged() {
        let connection = Connection::open_in_memory().unwrap();
        connection.execute_batch(SCHEMA_V1).unwrap();
        connection.pragma_update(None, "user_version", 1).unwrap();
        // Step 3 adds this column too, so it fails after step 2 has run.
        connection
            .execute_batch("ALTER TABLE player_metrics ADD COLUMN average_unspent REAL;")
            .unwrap();
        assert!(migrate(&connection).is_err());
        let version: i32 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 1);
        let has_settings_table: bool = connection
            .query_row(
                "SELECT count(*) > 0 FROM sqlite_master WHERE name = 'settings'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!has_settings_table);
    }
}
