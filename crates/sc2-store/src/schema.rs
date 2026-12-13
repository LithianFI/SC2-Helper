use rusqlite::Connection;

/// Bump when the schema changes, and add the step to `migrate`.
const SCHEMA_VERSION: i32 = 2;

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

pub fn migrate(connection: &Connection) -> rusqlite::Result<()> {
    connection.pragma_update(None, "foreign_keys", true)?;
    let version: i32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version < 1 {
        connection.execute_batch(SCHEMA_V1)?;
    }
    if version < 2 {
        connection.execute_batch(SCHEMA_V2)?;
    }
    connection.pragma_update(None, "user_version", SCHEMA_VERSION)
}
