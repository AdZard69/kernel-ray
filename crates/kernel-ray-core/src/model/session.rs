use serde::{Deserialize, Serialize};

use super::{EpistemicTag, FdTargetKind, ProcessExitStatus};

/// Logical phase classification used to fold startup/teardown noise from core execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionPhaseKind {
    SpawnAndElfLoading,
    RuntimeInit,
    CoreExecution,
    Teardown,
}

impl ExecutionPhaseKind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SpawnAndElfLoading => "Spawn & ELF Loading",
            Self::RuntimeInit => "Runtime Init",
            Self::CoreExecution => "Core Execution",
            Self::Teardown => "Teardown",
        }
    }
}

/// Contiguous slice of events within a single process grouped into a logical phase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseSegment {
    pub id: u64,
    pub pid: u32,
    pub kind: ExecutionPhaseKind,
    pub start_event_id: u64,
    pub end_event_id: u64,
    pub event_count: usize,
    pub epistemic: EpistemicTag,
}

/// Reconstructed process node in the session's execution tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessNode {
    pub pid: u32,
    pub ppid: Option<u32>,
    pub executable: Option<String>,
    pub argv: Vec<String>,
    pub start_ns: i64,
    pub end_ns: Option<i64>,
    pub exit_status: Option<ProcessExitStatus>,
    pub tids: Vec<u32>,
    pub epistemic: EpistemicTag,
}

/// Tracked lifetime of a single file descriptor inside a process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackedFd {
    pub pid: u32,
    pub fd: i32,
    pub target: String,
    pub kind: FdTargetKind,
    pub opened_at_event_id: Option<u64>,
    pub closed_at_event_id: Option<u64>,
    pub close_on_exec: bool,
    pub epistemic: EpistemicTag,
}

/// Non-fatal parser or backend warning attached to a session so gaps stay explicit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParseWarning {
    pub tid: u32,
    pub line_number: u64,
    pub raw: String,
    pub reason: String,
}

/// Captured command execution summary (arguments, exit outcome, and stdio streams).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandSummary {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub exit_code: Option<i32>,
    pub terminating_signal: Option<String>,
    pub started_at_ns: i64,
    pub ended_at_ns: Option<i64>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Top-level metadata describing one recorded `kernel-ray` observation session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionMetadata {
    pub session_id: String,
    pub backend: String,
    pub command: CommandSummary,
    pub warnings: Vec<ParseWarning>,
    pub truncated: bool,
}

#[cfg(test)]
mod tests {
    use super::{CommandSummary, ExecutionPhaseKind, SessionMetadata};

    #[test]
    fn phase_labels_and_session_roundtrip() {
        assert_eq!(
            ExecutionPhaseKind::SpawnAndElfLoading.label(),
            "Spawn & ELF Loading"
        );
        let meta = SessionMetadata {
            session_id: "sess-1".to_string(),
            backend: "strace".to_string(),
            command: CommandSummary {
                program: "ls".to_string(),
                args: vec!["-la".to_string()],
                cwd: "/tmp".to_string(),
                exit_code: Some(0),
                terminating_signal: None,
                started_at_ns: 100,
                ended_at_ns: Some(200),
                stdout: b"file.txt\n".to_vec(),
                stderr: Vec::new(),
            },
            warnings: Vec::new(),
            truncated: false,
        };
        let encoded = serde_json::to_string(&meta).expect("serialize session metadata");
        let decoded: SessionMetadata =
            serde_json::from_str(&encoded).expect("deserialize session metadata");
        assert_eq!(meta, decoded);
    }
}
