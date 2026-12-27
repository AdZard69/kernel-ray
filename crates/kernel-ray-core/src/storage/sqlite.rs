use std::path::Path;
use std::str::FromStr;

use rusqlite::{params, Connection, OptionalExtension, Transaction};

use crate::correlator::CorrelatedSession;
use crate::model::{
    CommandSummary, EntityKind, EpistemicTag, ExecutionPhaseKind, FdTargetKind, GraphEdge,
    GraphNode, ParseStatus, ParseWarning, PhaseSegment, ProcessExitStatus, ProcessNode,
    RawTraceLine, RelationKind, SessionMetadata, TraceEvent, TraceEventKind, TrackedFd,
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
        let conn = Connection::open(path).storage_err()?;
        initialize_database(&conn)?;
        Ok(Self { conn })
    }

    /// Opens an existing `SQLite` session database without creating a new empty file.
    ///
    /// # Errors
    /// Returns [`CoreError::Storage`] if the file does not exist or cannot be opened.
    pub fn open_existing(path: impl AsRef<Path>) -> Result<Self> {
        let path_ref = path.as_ref();
        if !path_ref.is_file() {
            return Err(CoreError::Storage(format!(
                "session database not found: {} (record one first with `kray --out {} <cmd>`)",
                path_ref.display(),
                path_ref.display()
            )));
        }
        Self::open(path_ref)
    }

    /// Opens an in-memory `SQLite` session store, useful for tests and ephemeral runs.
    ///
    /// # Errors
    /// Returns [`CoreError::Storage`] if schema initialization fails.
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory().storage_err()?;
        initialize_database(&conn)?;
        Ok(Self { conn })
    }

    /// Persists an observed session, raw trace lines, warnings, and events in one transaction.
    ///
    /// # Errors
    /// Returns [`CoreError::Storage`] or [`CoreError::Json`] if persistence fails.
    pub fn save_observation(&mut self, bundle: &ObservationBundle) -> Result<()> {
        let tx = self.conn.transaction().storage_err()?;
        write_observation_tx(&tx, bundle)?;
        tx.commit().storage_err()?;
        Ok(())
    }

    /// Persists a full correlated session (raw lines, events, process tree, FDs, phases, graph).
    ///
    /// # Errors
    /// Returns [`CoreError::Storage`] or [`CoreError::Json`] if persistence fails.
    pub fn save_correlated(&mut self, correlated: &CorrelatedSession) -> Result<()> {
        let tx = self.conn.transaction().storage_err()?;
        write_observation_tx(&tx, &correlated.bundle)?;
        let sid = &correlated.bundle.metadata.session_id;
        write_processes_tx(&tx, sid, &correlated.processes)?;
        write_fds_tx(&tx, sid, &correlated.fds)?;
        write_phases_tx(&tx, sid, &correlated.phases)?;
        write_graph_tx(&tx, sid, &correlated.nodes, &correlated.edges)?;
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

    /// Loads a full [`CorrelatedSession`] by `session_id`, or `None` if absent.
    ///
    /// # Errors
    /// Returns [`CoreError::Storage`] or [`CoreError::Json`] if querying or decoding fails.
    pub fn load_correlated(&self, session_id: &str) -> Result<Option<CorrelatedSession>> {
        let Some(bundle) = self.load_observation(session_id)? else {
            return Ok(None);
        };
        let processes = self.load_processes(session_id)?;
        let fds = self.load_fds(session_id)?;
        let phases = self.load_phases(session_id)?;
        let (nodes, edges) = self.load_graph(session_id)?;
        let root_pid = processes.iter().find(|p| p.ppid.is_none()).map(|p| p.pid);

        Ok(Some(CorrelatedSession {
            bundle,
            root_pid,
            processes,
            fds,
            phases,
            nodes,
            edges,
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

    fn load_processes(&self, session_id: &str) -> Result<Vec<ProcessNode>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT pid, ppid, executable, argv_json, start_ns, end_ns, exit_status_json, tids_json, epistemic
                 FROM processes WHERE session_id = ?1 ORDER BY start_ns ASC, pid ASC",
            )
            .storage_err()?;
        let rows = stmt
            .query_map([session_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, Option<i64>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, String>(8)?,
                ))
            })
            .storage_err()?;

        let mut out = Vec::new();
        for item in rows {
            let (
                pid,
                parent_pid,
                executable,
                argv_json,
                start_ns,
                end_ns,
                exit_json,
                tids_json,
                ep,
            ) = item.storage_err()?;
            let exit_status: Option<ProcessExitStatus> =
                exit_json.as_deref().map(serde_json::from_str).transpose()?;
            out.push(ProcessNode {
                pid: i64_to_u32(pid)?,
                ppid: parent_pid.map(i64_to_u32).transpose()?,
                executable,
                argv: serde_json::from_str(&argv_json)?,
                start_ns,
                end_ns,
                exit_status,
                tids: serde_json::from_str(&tids_json)?,
                epistemic: EpistemicTag::from_str(&ep)?,
            });
        }
        Ok(out)
    }

    fn load_fds(&self, session_id: &str) -> Result<Vec<TrackedFd>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT pid, fd, target, kind, opened_at_event_id, closed_at_event_id, close_on_exec, epistemic
                 FROM fds WHERE session_id = ?1 ORDER BY id ASC",
            )
            .storage_err()?;
        let rows = stmt
            .query_map([session_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i32>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<i64>>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, i32>(6)?,
                    row.get::<_, String>(7)?,
                ))
            })
            .storage_err()?;

        let mut out = Vec::new();
        for item in rows {
            let (pid, fd, target, kind_json, opened_id, closed_id, cloexec, ep) =
                item.storage_err()?;
            let kind: FdTargetKind = serde_json::from_str(&kind_json)?;
            out.push(TrackedFd {
                pid: i64_to_u32(pid)?,
                fd,
                target,
                kind,
                opened_at_event_id: opened_id.map(i64_to_u64).transpose()?,
                closed_at_event_id: closed_id.map(i64_to_u64).transpose()?,
                close_on_exec: cloexec != 0,
                epistemic: EpistemicTag::from_str(&ep)?,
            });
        }
        Ok(out)
    }

    fn load_phases(&self, session_id: &str) -> Result<Vec<PhaseSegment>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, pid, kind, start_event_id, end_event_id, event_count, epistemic
                 FROM phases WHERE session_id = ?1 ORDER BY id ASC",
            )
            .storage_err()?;
        let rows = stmt
            .query_map([session_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, String>(6)?,
                ))
            })
            .storage_err()?;

        let mut out = Vec::new();
        for item in rows {
            let (id, pid, kind_json, start_id, end_id, count, ep) = item.storage_err()?;
            let kind: ExecutionPhaseKind = serde_json::from_str(&kind_json)?;
            out.push(PhaseSegment {
                id: i64_to_u64(id)?,
                pid: i64_to_u32(pid)?,
                kind,
                start_event_id: i64_to_u64(start_id)?,
                end_event_id: i64_to_u64(end_id)?,
                event_count: usize::try_from(i64_to_u64(count)?)
                    .map_err(|_| CoreError::Storage("phase event count overflow".to_string()))?,
                epistemic: EpistemicTag::from_str(&ep)?,
            });
        }
        Ok(out)
    }

    fn load_graph(&self, session_id: &str) -> Result<(Vec<GraphNode>, Vec<GraphEdge>)> {
        let mut node_stmt = self
            .conn
            .prepare(
                "SELECT id, kind, label, pid, epistemic
                 FROM graph_nodes WHERE session_id = ?1 ORDER BY id ASC",
            )
            .storage_err()?;
        let node_rows = node_stmt
            .query_map([session_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })
            .storage_err()?;

        let mut nodes = Vec::new();
        for item in node_rows {
            let (id, kind_json, label, pid, ep) = item.storage_err()?;
            let kind: EntityKind = serde_json::from_str(&kind_json)?;
            nodes.push(GraphNode {
                id,
                kind,
                label,
                pid: pid.map(i64_to_u32).transpose()?,
                epistemic: EpistemicTag::from_str(&ep)?,
            });
        }

        let mut edge_stmt = self
            .conn
            .prepare(
                "SELECT id, source, target, relation, syscall_count, first_event_id, last_event_id,
                        total_duration_ns, error_count, sample_syscalls_json, epistemic
                 FROM graph_edges WHERE session_id = ?1 ORDER BY id ASC",
            )
            .storage_err()?;
        let edge_rows = edge_stmt
            .query_map([session_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, String>(9)?,
                    row.get::<_, String>(10)?,
                ))
            })
            .storage_err()?;

        let mut edges = Vec::new();
        for item in edge_rows {
            let (
                id,
                source,
                target,
                relation_json,
                syscall_count,
                first_id,
                last_id,
                total_dur,
                err_count,
                samples_json,
                ep,
            ) = item.storage_err()?;
            let relation: RelationKind = serde_json::from_str(&relation_json)?;
            edges.push(GraphEdge {
                id,
                source,
                target,
                relation,
                syscall_count: i64_to_u64(syscall_count)?,
                first_event_id: i64_to_u64(first_id)?,
                last_event_id: i64_to_u64(last_id)?,
                total_duration_ns: i64_to_u64(total_dur)?,
                error_count: i64_to_u64(err_count)?,
                sample_syscalls: serde_json::from_str(&samples_json)?,
                epistemic: EpistemicTag::from_str(&ep)?,
            });
        }

        Ok((nodes, edges))
    }
}

fn write_observation_tx(tx: &Transaction<'_>, bundle: &ObservationBundle) -> Result<()> {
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

    let mut raw_stmt = tx
        .prepare(
            "INSERT INTO raw_lines (session_id, seq, tid, line_number, raw, status_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )
        .storage_err()?;
    for line in &bundle.raw_lines {
        raw_stmt
            .execute(params![
                meta.session_id,
                u64_to_i64(line.seq)?,
                i64::from(line.tid),
                u64_to_i64(line.line_number)?,
                line.raw,
                serde_json::to_string(&line.status)?,
            ])
            .storage_err()?;
    }

    let mut ev_stmt = tx
        .prepare(
            "INSERT INTO events (
                session_id, id, tid, pid, timestamp_ns, duration_ns,
                event_type, syscall_name, kind_json, epistemic, raw_line_seq
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )
        .storage_err()?;
    for event in &bundle.events {
        ev_stmt
            .execute(params![
                meta.session_id,
                u64_to_i64(event.id)?,
                i64::from(event.tid),
                event.pid.map(i64::from),
                event.timestamp_ns,
                event.duration_ns.map(u64_to_i64).transpose()?,
                event_type_label(&event.kind),
                event.syscall_name(),
                serde_json::to_string(&event.kind)?,
                event.epistemic.as_str(),
                u64_to_i64(event.raw_line_seq)?,
            ])
            .storage_err()?;
    }

    Ok(())
}

fn write_processes_tx(tx: &Transaction<'_>, sid: &str, processes: &[ProcessNode]) -> Result<()> {
    let mut stmt = tx
        .prepare(
            "INSERT INTO processes (
                session_id, pid, ppid, executable, argv_json, start_ns,
                end_ns, exit_status_json, tids_json, epistemic
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )
        .storage_err()?;
    for proc_node in processes {
        let exit_json = proc_node
            .exit_status
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        stmt.execute(params![
            sid,
            i64::from(proc_node.pid),
            proc_node.ppid.map(i64::from),
            proc_node.executable,
            serde_json::to_string(&proc_node.argv)?,
            proc_node.start_ns,
            proc_node.end_ns,
            exit_json,
            serde_json::to_string(&proc_node.tids)?,
            proc_node.epistemic.as_str(),
        ])
        .storage_err()?;
    }
    Ok(())
}

fn write_fds_tx(tx: &Transaction<'_>, sid: &str, fds: &[TrackedFd]) -> Result<()> {
    let mut stmt = tx
        .prepare(
            "INSERT INTO fds (
                session_id, pid, fd, target, kind, opened_at_event_id,
                closed_at_event_id, close_on_exec, epistemic
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )
        .storage_err()?;
    for fd in fds {
        stmt.execute(params![
            sid,
            i64::from(fd.pid),
            fd.fd,
            fd.target,
            serde_json::to_string(&fd.kind)?,
            fd.opened_at_event_id.map(u64_to_i64).transpose()?,
            fd.closed_at_event_id.map(u64_to_i64).transpose()?,
            i32::from(fd.close_on_exec),
            fd.epistemic.as_str(),
        ])
        .storage_err()?;
    }
    Ok(())
}

fn write_phases_tx(tx: &Transaction<'_>, sid: &str, phases: &[PhaseSegment]) -> Result<()> {
    let mut stmt = tx
        .prepare(
            "INSERT INTO phases (
                session_id, id, pid, kind, start_event_id, end_event_id, event_count, epistemic
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )
        .storage_err()?;
    for phase in phases {
        let count_i64 = i64::try_from(phase.event_count)
            .map_err(|_| CoreError::Storage("phase event count overflow".to_string()))?;
        stmt.execute(params![
            sid,
            u64_to_i64(phase.id)?,
            i64::from(phase.pid),
            serde_json::to_string(&phase.kind)?,
            u64_to_i64(phase.start_event_id)?,
            u64_to_i64(phase.end_event_id)?,
            count_i64,
            phase.epistemic.as_str(),
        ])
        .storage_err()?;
    }
    Ok(())
}

fn write_graph_tx(
    tx: &Transaction<'_>,
    sid: &str,
    nodes: &[GraphNode],
    edges: &[GraphEdge],
) -> Result<()> {
    let mut node_stmt = tx
        .prepare(
            "INSERT INTO graph_nodes (session_id, id, kind, label, pid, epistemic)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )
        .storage_err()?;
    for node in nodes {
        node_stmt
            .execute(params![
                sid,
                node.id,
                serde_json::to_string(&node.kind)?,
                node.label,
                node.pid.map(i64::from),
                node.epistemic.as_str(),
            ])
            .storage_err()?;
    }

    let mut edge_stmt = tx
        .prepare(
            "INSERT INTO graph_edges (
                session_id, id, source, target, relation, syscall_count,
                first_event_id, last_event_id, total_duration_ns, error_count,
                sample_syscalls_json, epistemic
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        )
        .storage_err()?;
    for edge in edges {
        edge_stmt
            .execute(params![
                sid,
                edge.id,
                edge.source,
                edge.target,
                serde_json::to_string(&edge.relation)?,
                u64_to_i64(edge.syscall_count)?,
                u64_to_i64(edge.first_event_id)?,
                u64_to_i64(edge.last_event_id)?,
                u64_to_i64(edge.total_duration_ns)?,
                u64_to_i64(edge.error_count)?,
                serde_json::to_string(&edge.sample_syscalls)?,
                edge.epistemic.as_str(),
            ])
            .storage_err()?;
    }

    Ok(())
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
    use crate::correlator::correlate_session;
    use crate::model::{
        CommandSummary, EpistemicTag, FdAnnotation, ParseStatus, ParseWarning, RawTraceLine,
        SessionMetadata, SyscallReturn, TraceEvent, TraceEventKind,
    };
    use crate::ObservationBundle;

    #[test]
    fn saves_and_reloads_correlated_session_verbatim() {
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
                raw: "1000.000000 openat(AT_FDCWD, \"/tmp\", O_RDONLY) = 3</tmp> <0.000010>"
                    .to_string(),
                status: ParseStatus::Parsed,
            }],
            events: vec![TraceEvent {
                id: 1,
                tid: 99,
                pid: None,
                timestamp_ns: 1_000_000_000_000,
                duration_ns: Some(10_000),
                kind: TraceEventKind::Syscall {
                    name: "openat".to_string(),
                    raw_args: "AT_FDCWD, \"/tmp\", O_RDONLY".to_string(),
                    args: Vec::new(),
                    return_value: SyscallReturn::Fd(FdAnnotation::numeric(3, "/tmp")),
                    fd_annotations: vec![FdAnnotation::numeric(3, "/tmp")],
                },
                epistemic: EpistemicTag::Observed,
                raw_line_seq: 1,
            }],
        };

        let correlated = correlate_session(bundle);
        store.save_correlated(&correlated).expect("save correlated");
        assert_eq!(
            store.latest_session_id().expect("latest"),
            Some("test-sess-01".to_string())
        );

        let loaded = store
            .load_correlated("test-sess-01")
            .expect("load correlated")
            .expect("session exists");
        assert_eq!(loaded, correlated);
    }

    #[test]
    fn open_existing_rejects_missing_file_without_creating_it() {
        let missing = std::env::temp_dir().join("kray_missing_session_check_9999.kray.db");
        let _ = std::fs::remove_file(&missing);
        let err = match SessionStore::open_existing(&missing) {
            Ok(_) => panic!("expected error for missing file"),
            Err(err) => err,
        };
        assert!(err.to_string().contains("session database not found"));
        assert!(!missing.exists());
    }
}
