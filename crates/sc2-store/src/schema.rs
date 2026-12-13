use rusqlite::Connection;

/// Bump when the schema changes, and add the step to `migrate`.
const SCHEMA_VERSION: i32 = 8;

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

pub fn migrate(connection: &Connection) -> rusqlite::Result<()> {
    connection.pragma_update(None, "foreign_keys", true)?;
    let version: i32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version < 1 {
        connection.execute_batch(SCHEMA_V1)?;
    }
    if version < 2 {
        connection.execute_batch(SCHEMA_V2)?;
    }
    if version < 3 {
        connection.execute_batch(SCHEMA_V3)?;
    }
    if version < 4 {
        connection.execute_batch(SCHEMA_V4)?;
    }
    if version < 5 {
        connection.execute_batch(SCHEMA_V5)?;
    }
    if version < 6 {
        connection.execute_batch(SCHEMA_V6)?;
    }
    if version < 7 {
        connection.execute_batch(SCHEMA_V7)?;
    }
    if version < 8 {
        connection.execute_batch(SCHEMA_V8)?;
    }
    connection.pragma_update(None, "user_version", SCHEMA_VERSION)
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
}
