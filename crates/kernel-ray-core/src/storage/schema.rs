use rusqlite::Connection;

use crate::{CoreError, Result};

/// Schema version recorded in `PRAGMA user_version` for future migrations.
pub const SCHEMA_VERSION: i32 = 1;

const DDL: &str = r"
CREATE TABLE IF NOT EXISTS sessions (
    session_id TEXT PRIMARY KEY,
    backend TEXT NOT NULL,
    program TEXT NOT NULL,
    args_json TEXT NOT NULL,
    cwd TEXT NOT NULL,
    exit_code INTEGER,
    terminating_signal TEXT,
    started_at_ns INTEGER NOT NULL,
    ended_at_ns INTEGER,
    stdout BLOB NOT NULL,
    stderr BLOB NOT NULL,
    truncated INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS warnings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL REFERENCES sessions(session_id) ON DELETE CASCADE,
    tid INTEGER NOT NULL,
    line_number INTEGER NOT NULL,
    raw TEXT NOT NULL,
    reason TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS raw_lines (
    session_id TEXT NOT NULL REFERENCES sessions(session_id) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    tid INTEGER NOT NULL,
    line_number INTEGER NOT NULL,
    raw TEXT NOT NULL,
    status_json TEXT NOT NULL,
    PRIMARY KEY (session_id, seq)
);

CREATE TABLE IF NOT EXISTS events (
    session_id TEXT NOT NULL REFERENCES sessions(session_id) ON DELETE CASCADE,
    id INTEGER NOT NULL,
    tid INTEGER NOT NULL,
    pid INTEGER,
    timestamp_ns INTEGER NOT NULL,
    duration_ns INTEGER,
    event_type TEXT NOT NULL,
    syscall_name TEXT,
    kind_json TEXT NOT NULL,
    epistemic TEXT NOT NULL,
    raw_line_seq INTEGER NOT NULL,
    PRIMARY KEY (session_id, id)
);

CREATE INDEX IF NOT EXISTS idx_events_session_ts ON events(session_id, timestamp_ns);
CREATE INDEX IF NOT EXISTS idx_events_session_pid ON events(session_id, pid);
CREATE INDEX IF NOT EXISTS idx_events_session_syscall ON events(session_id, syscall_name);

CREATE TABLE IF NOT EXISTS processes (
    session_id TEXT NOT NULL REFERENCES sessions(session_id) ON DELETE CASCADE,
    pid INTEGER NOT NULL,
    ppid INTEGER,
    executable TEXT,
    argv_json TEXT NOT NULL,
    start_ns INTEGER NOT NULL,
    end_ns INTEGER,
    exit_status_json TEXT,
    tids_json TEXT NOT NULL,
    epistemic TEXT NOT NULL,
    PRIMARY KEY (session_id, pid)
);

CREATE TABLE IF NOT EXISTS fds (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL REFERENCES sessions(session_id) ON DELETE CASCADE,
    pid INTEGER NOT NULL,
    fd INTEGER NOT NULL,
    target TEXT NOT NULL,
    kind TEXT NOT NULL,
    opened_at_event_id INTEGER,
    closed_at_event_id INTEGER,
    close_on_exec INTEGER NOT NULL,
    epistemic TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS phases (
    session_id TEXT NOT NULL REFERENCES sessions(session_id) ON DELETE CASCADE,
    id INTEGER NOT NULL,
    pid INTEGER NOT NULL,
    kind TEXT NOT NULL,
    start_event_id INTEGER NOT NULL,
    end_event_id INTEGER NOT NULL,
    event_count INTEGER NOT NULL,
    epistemic TEXT NOT NULL,
    PRIMARY KEY (session_id, id)
);

CREATE TABLE IF NOT EXISTS graph_nodes (
    session_id TEXT NOT NULL REFERENCES sessions(session_id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    kind TEXT NOT NULL,
    label TEXT NOT NULL,
    pid INTEGER,
    epistemic TEXT NOT NULL,
    PRIMARY KEY (session_id, id)
);

CREATE TABLE IF NOT EXISTS graph_edges (
    session_id TEXT NOT NULL REFERENCES sessions(session_id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    source TEXT NOT NULL,
    target TEXT NOT NULL,
    relation TEXT NOT NULL,
    syscall_count INTEGER NOT NULL,
    first_event_id INTEGER NOT NULL,
    last_event_id INTEGER NOT NULL,
    total_duration_ns INTEGER NOT NULL,
    error_count INTEGER NOT NULL,
    sample_syscalls_json TEXT NOT NULL,
    epistemic TEXT NOT NULL,
    PRIMARY KEY (session_id, id)
);
";

/// Enables WAL mode, foreign keys, and creates all `kernel-ray` tables idempotently.
///
/// # Errors
/// Returns [`CoreError::Storage`] if `SQLite` rejects pragmas or DDL statements.
pub fn initialize_database(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA foreign_keys = ON;
        ",
    )
    .map_err(|err| CoreError::Storage(err.to_string()))?;

    conn.execute_batch(DDL)
        .map_err(|err| CoreError::Storage(err.to_string()))?;

    conn.pragma_update(None, "user_version", SCHEMA_VERSION)
        .map_err(|err| CoreError::Storage(err.to_string()))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::{initialize_database, SCHEMA_VERSION};

    #[test]
    fn creates_expected_tables_and_version() {
        let conn = Connection::open_in_memory().expect("open sqlite memory db");
        initialize_database(&conn).expect("apply schema");

        let version: i32 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .expect("query user_version");
        assert_eq!(version, SCHEMA_VERSION);

        let table_count: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name IN ('sessions', 'raw_lines', 'events', 'processes', 'fds', 'phases', 'graph_nodes', 'graph_edges', 'warnings')",
                [],
                |row| row.get(0),
            )
            .expect("query sqlite_master");
        assert_eq!(table_count, 9);
    }
}
