use serde::{Deserialize, Serialize};

use super::{EpistemicTag, FdAnnotation};

/// Parsing outcome for a single raw line read from an observation backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParseStatus {
    Parsed,
    Unfinished,
    Resumed,
    Signal,
    Exit,
    Unparsed { reason: String },
}

/// Raw line captured verbatim from a tracing stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawTraceLine {
    pub seq: u64,
    pub tid: u32,
    pub line_number: u64,
    pub raw: String,
    pub status: ParseStatus,
}

/// A parsed syscall argument preserving both raw text and optional `-yy` FD metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyscallArg {
    pub raw: String,
    pub fd_annotation: Option<FdAnnotation>,
}

/// Return value extracted from a syscall trace line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum SyscallReturn {
    Signed(i64),
    Address(u64),
    Fd(FdAnnotation),
    Error {
        code: i64,
        errno: String,
        message: String,
    },
    Unfinished,
    Detached,
    Other(String),
}

impl SyscallReturn {
    /// Returns `true` when the syscall ended with a kernel errno.
    #[must_use]
    pub const fn is_error(&self) -> bool {
        matches!(self, Self::Error { .. })
    }
}

/// How a traced thread or process terminated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum ProcessExitStatus {
    Exited(i32),
    Killed { signal: String },
    Detached,
}

/// Normalized variant of a captured trace event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event_type", rename_all = "snake_case")]
pub enum TraceEventKind {
    Syscall {
        name: String,
        raw_args: String,
        args: Vec<SyscallArg>,
        return_value: SyscallReturn,
        fd_annotations: Vec<FdAnnotation>,
    },
    Signal {
        signal: String,
        detail: String,
    },
    ProcessExit {
        status: ProcessExitStatus,
    },
    Unparsed {
        raw: String,
        reason: String,
    },
}

/// Timestamped, provenance-tagged event normalized from a backend trace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceEvent {
    pub id: u64,
    pub tid: u32,
    /// Thread group ID (Linux PID) assigned by the correlator; `None` before correlation.
    pub pid: Option<u32>,
    pub timestamp_ns: i64,
    pub duration_ns: Option<u64>,
    pub kind: TraceEventKind,
    pub epistemic: EpistemicTag,
    pub raw_line_seq: u64,
}

impl TraceEvent {
    /// Convenience accessor for syscall name when this event is a syscall.
    #[must_use]
    pub fn syscall_name(&self) -> Option<&str> {
        match &self.kind {
            TraceEventKind::Syscall { name, .. } => Some(name.as_str()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{EpistemicTag, SyscallArg, SyscallReturn, TraceEvent, TraceEventKind};
    use crate::model::FdAnnotation;

    #[test]
    fn syscall_event_exposes_name_and_error_state() {
        let err_ret = SyscallReturn::Error {
            code: -1,
            errno: "ENOENT".to_string(),
            message: "No such file or directory".to_string(),
        };
        assert!(err_ret.is_error());

        let ev = TraceEvent {
            id: 1,
            tid: 42,
            pid: Some(42),
            timestamp_ns: 1_798_373_853_856_586_000,
            duration_ns: Some(39_000),
            kind: TraceEventKind::Syscall {
                name: "openat".to_string(),
                raw_args: "AT_FDCWD</home/demo>, \"/etc/ld.so.cache\", O_RDONLY|O_CLOEXEC"
                    .to_string(),
                args: vec![SyscallArg {
                    raw: "AT_FDCWD</home/demo>".to_string(),
                    fd_annotation: Some(FdAnnotation::symbolic("AT_FDCWD", "/home/demo")),
                }],
                return_value: err_ret,
                fd_annotations: vec![],
            },
            epistemic: EpistemicTag::Observed,
            raw_line_seq: 1,
        };

        assert_eq!(ev.syscall_name(), Some("openat"));
        assert_eq!(ev.epistemic, EpistemicTag::Observed);
    }
}
