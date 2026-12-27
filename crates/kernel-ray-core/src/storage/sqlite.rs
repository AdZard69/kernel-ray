use std::path::Path;
use std::str::FromStr;

use rusqlite::{params, Connection, OptionalExtension};

use crate::model::{
    CommandSummary, EpistemicTag, ParseStatus, ParseWarning, RawTraceLine, SessionMetadata,
    TraceEvent, TraceEventKind,
};
use crate::{CoreError, ObservationBundle, Result};

use super::schema::initialize_database;

/// Embedded `SQLite` store for persisting and replaying `kernel-ray` sessions.
pub struct SessionStore {
    conn: Connection,
}

impl SessionStore {
    /// Opens (or creates) a `SQLite` session database at `path` and ensures schema readiness.
    ///
    /// # Errors
    /// Returns [`CoreError::Storage`] if opening or schema initialization fails.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        if let Some(parent) = path.as_ref().parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path).map_err(|err| CoreError::Storage(err.to_string()))?;
        initialize_database(&conn)?;
        Ok(Self { conn })
    }

    /// Opens an in-memory `SQLite` session store, useful for tests and ephemeral runs.
    ///
    /// # Errors
    /// Returns [`CoreError::Storage`] if schema initialization fails.
    pub fn open_in_memory() -> Result<Self> {
        let conn =
            Connection::open_in_memory().map_err(|err| CoreError::Storage(err.to_string()))?;
        initialize_database(&conn)?;
        Ok(Self { conn })
    }

    /// Persists an observed session, raw trace lines, warnings, and events in one transaction.
    ///
    /// # Errors
    /// Returns [`CoreError::Storage`] or [`CoreError::Json`] if persistence fails.
    pub fn save_observation(&mut self, bundle: &ObservationBundle) -> Result<()> {
        let tx = self
            .conn
            .transaction()
            .map_err(|err| CoreError::Storage(err.to_string()))?;

        let meta = &bundle.metadata;
        let args_json = serde_json::to_string(&meta.command.args)?;
        tx.execute(
            "INSERT OR REPLACE INTO sessions (
                session_id, backend, program, args_json, cwd, exit_code,
                terminating_signal, started_at_ns, ended_at_ns, stdout, stderr, truncated
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                meta.session_id,
                meta.backend,
                meta.command.program,
                args_json,
                meta.command.cwd,
                meta.command.exit_code,
                meta.command.terminating_signal,
                meta.command.started_at_ns,
                meta.command.ended_at_ns,
                meta.command.stdout,
                meta.command.stderr,
                i32::from(meta.truncated),
            ],
        )
        .storage_err()?;

        {
            let mut warn_stmt = tx
                .prepare(
                    "INSERT INTO warnings (session_id, tid, line_number, raw, reason)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )
                .storage_err()?;
            for warning in &meta.warnings {
                warn_stmt
                    .execute(params![
                        meta.session_id,
                        i64::from(warning.tid),
                        u64_to_i64(warning.line_number)?,
                        warning.raw,
                        warning.reason,
                    ])
                    .storage_err()?;
            }
        }

        {
            let mut raw_stmt = tx
                .prepare(
                    "INSERT INTO raw_lines (session_id, seq, tid, line_number, raw, status_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                )
                .storage_err()?;
            for line in &bundle.raw_lines {
                let status_json = serde_json::to_string(&line.status)?;
                raw_stmt
                    .execute(params![
                        meta.session_id,
                        u64_to_i64(line.seq)?,
                        i64::from(line.tid),
                        u64_to_i64(line.line_number)?,
                        line.raw,
                        status_json,
                    ])
                    .storage_err()?;
            }
        }

        {
            let mut ev_stmt = tx
                .prepare(
                    "INSERT INTO events (
                        session_id, id, tid, pid, timestamp_ns, duration_ns,
                        event_type, syscall_name, kind_json, epistemic, raw_line_seq
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                )
                .storage_err()?;
            for event in &bundle.events {
                let kind_json = serde_json::to_string(&event.kind)?;
                let duration = event.duration_ns.map(u64_to_i64).transpose()?;
                ev_stmt
                    .execute(params![
                        meta.session_id,
                        u64_to_i64(event.id)?,
                        i64::from(event.tid),
                        event.pid.map(i64::from),
                        event.timestamp_ns,
                        duration,
                        event_type_label(&event.kind),
                        event.syscall_name(),
                        kind_json,
                        event.epistemic.as_str(),
                        u64_to_i64(event.raw_line_seq)?,
                    ])
                    .storage_err()?;
            }
        }

        tx.commit().storage_err()?;
        Ok(())
    }

    /// Loads a stored [`ObservationBundle`] by `session_id`, or `None` if absent.
    ///
    /// # Errors
    /// Returns [`CoreError::Storage`] or [`CoreError::Json`] if querying or decoding fails.
    pub fn load_observation(&self, session_id: &str) -> Result<Option<ObservationBundle>> {
        let row = self
            .conn
            .query_row(
                "SELECT backend, program, args_json, cwd, exit_code, terminating_signal,
                        started_at_ns, ended_at_ns, stdout, stderr, truncated
                 FROM sessions WHERE session_id = ?1",
                [session_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, Option<i32>>(4)?,
                        row.get::<_, Option<String>>(5)?,
                        row.get::<_, i64>(6)?,
                        row.get::<_, Option<i64>>(7)?,
                        row.get::<_, Vec<u8>>(8)?,
                        row.get::<_, Vec<u8>>(9)?,
                        row.get::<_, i32>(10)?,
                    ))
                },
            )
            .optional()
            .storage_err()?;

        let Some((
            backend,
            program,
            args_json,
            cwd,
            exit_code,
            terminating_signal,
            started_at_ns,
            ended_at_ns,
            stdout,
            stderr,
            truncated,
        )) = row
        else {
            return Ok(None);
        };

        let warnings = self.load_warnings(session_id)?;
        let raw_lines = self.load_raw_lines(session_id)?;
        let events = self.load_events(session_id)?;

        Ok(Some(ObservationBundle {
            metadata: SessionMetadata {
                session_id: session_id.to_string(),
                backend,
                command: CommandSummary {
                    program,
                    args: serde_json::from_str(&args_json)?,
                    cwd,
                    exit_code,
                    terminating_signal,
                    started_at_ns,
                    ended_at_ns,
                    stdout,
                    stderr,
                },
                warnings,
                truncated: truncated != 0,
            },
            raw_lines,
            events,
        }))
    }

    /// Returns the most recent `session_id` stored in this database, if any.
    ///
    /// # Errors
    /// Returns [`CoreError::Storage`] on query failure.
    pub fn latest_session_id(&self) -> Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT session_id FROM sessions ORDER BY started_at_ns DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .storage_err()
    }

    fn load_warnings(&self, session_id: &str) -> Result<Vec<ParseWarning>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT tid, line_number, raw, reason
                 FROM warnings WHERE session_id = ?1 ORDER BY id ASC",
            )
            .storage_err()?;
        let rows = stmt
            .query_map([session_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .storage_err()?;

        let mut out = Vec::new();
        for item in rows {
            let (tid, line_number, raw, reason) = item.storage_err()?;
            out.push(ParseWarning {
                tid: i64_to_u32(tid)?,
                line_number: i64_to_u64(line_number)?,
                raw,
                reason,
            });
        }
        Ok(out)
    }

    fn load_raw_lines(&self, session_id: &str) -> Result<Vec<RawTraceLine>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT seq, tid, line_number, raw, status_json
                 FROM raw_lines WHERE session_id = ?1 ORDER BY seq ASC",
            )
            .storage_err()?;
        let rows = stmt
            .query_map([session_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })
            .storage_err()?;

        let mut out = Vec::new();
        for item in rows {
            let (seq, tid, line_number, raw, status_json) = item.storage_err()?;
            let status: ParseStatus = serde_json::from_str(&status_json)?;
            out.push(RawTraceLine {
                seq: i64_to_u64(seq)?,
                tid: i64_to_u32(tid)?,
                line_number: i64_to_u64(line_number)?,
                raw,
                status,
            });
        }
        Ok(out)
    }

    fn load_events(&self, session_id: &str) -> Result<Vec<TraceEvent>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, tid, pid, timestamp_ns, duration_ns, kind_json, epistemic, raw_line_seq
                 FROM events WHERE session_id = ?1 ORDER BY id ASC",
            )
            .storage_err()?;
        let rows = stmt
            .query_map([session_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, Option<i64>>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, i64>(7)?,
                ))
            })
            .storage_err()?;

        let mut out = Vec::new();
        for item in rows {
            let (id, tid, pid, timestamp_ns, duration_ns, kind_json, epistemic_str, raw_line_seq) =
                item.storage_err()?;
            out.push(TraceEvent {
                id: i64_to_u64(id)?,
                tid: i64_to_u32(tid)?,
                pid: pid.map(i64_to_u32).transpose()?,
                timestamp_ns,
                duration_ns: duration_ns.map(i64_to_u64).transpose()?,
                kind: serde_json::from_str(&kind_json)?,
                epistemic: EpistemicTag::from_str(&epistemic_str)?,
                raw_line_seq: i64_to_u64(raw_line_seq)?,
            });
        }
        Ok(out)
    }
}

const fn event_type_label(kind: &TraceEventKind) -> &'static str {
    match kind {
        TraceEventKind::Syscall { .. } => "syscall",
        TraceEventKind::Signal { .. } => "signal",
        TraceEventKind::ProcessExit { .. } => "process_exit",
        TraceEventKind::Unparsed { .. } => "unparsed",
    }
}

trait SqliteResultExt<T> {
    fn storage_err(self) -> Result<T>;
}

impl<T> SqliteResultExt<T> for std::result::Result<T, rusqlite::Error> {
    fn storage_err(self) -> Result<T> {
        self.map_err(|err| CoreError::Storage(err.to_string()))
    }
}

fn u64_to_i64(val: u64) -> Result<i64> {
    i64::try_from(val).map_err(|_| CoreError::Storage(format!("integer overflow: {val}")))
}

fn i64_to_u64(val: i64) -> Result<u64> {
    u64::try_from(val).map_err(|_| CoreError::Storage(format!("negative integer: {val}")))
}

fn i64_to_u32(val: i64) -> Result<u32> {
    u32::try_from(val).map_err(|_| CoreError::Storage(format!("invalid u32: {val}")))
}

#[cfg(test)]
mod tests {
    use super::SessionStore;
    use crate::model::{
        CommandSummary, EpistemicTag, ParseStatus, ParseWarning, RawTraceLine, SessionMetadata,
        SyscallReturn, TraceEvent, TraceEventKind,
    };
    use crate::ObservationBundle;

    #[test]
    fn saves_and_reloads_observation_bundle_verbatim() {
        let mut store = SessionStore::open_in_memory().expect("open memory store");
        let bundle = ObservationBundle {
            metadata: SessionMetadata {
                session_id: "test-sess-01".to_string(),
                backend: "strace".to_string(),
                command: CommandSummary {
                    program: "ls".to_string(),
                    args: vec!["-la".to_string()],
                    cwd: "/tmp".to_string(),
                    exit_code: Some(0),
                    terminating_signal: None,
                    started_at_ns: 1_000,
                    ended_at_ns: Some(2_500),
                    stdout: b"hello\n".to_vec(),
                    stderr: Vec::new(),
                },
                warnings: vec![ParseWarning {
                    tid: 99,
                    line_number: 5,
                    raw: "???".to_string(),
                    reason: "sample warning".to_string(),
                }],
                truncated: false,
            },
            raw_lines: vec![RawTraceLine {
                seq: 1,
                tid: 99,
                line_number: 1,
                raw: "1000.000000 getpid() = 99 <0.000010>".to_string(),
                status: ParseStatus::Parsed,
            }],
            events: vec![TraceEvent {
                id: 1,
                tid: 99,
                pid: Some(99),
                timestamp_ns: 1_000_000_000_000,
                duration_ns: Some(10_000),
                kind: TraceEventKind::Syscall {
                    name: "getpid".to_string(),
                    raw_args: String::new(),
                    args: Vec::new(),
                    return_value: SyscallReturn::Signed(99),
                    fd_annotations: Vec::new(),
                },
                epistemic: EpistemicTag::Observed,
                raw_line_seq: 1,
            }],
        };

        store.save_observation(&bundle).expect("save bundle");
        assert_eq!(
            store.latest_session_id().expect("latest"),
            Some("test-sess-01".to_string())
        );

        let loaded = store
            .load_observation("test-sess-01")
            .expect("load bundle")
            .expect("bundle exists");
        assert_eq!(loaded, bundle);
    }
}
