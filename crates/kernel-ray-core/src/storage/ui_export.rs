use std::collections::{BTreeMap, HashSet};
use std::io::Write;

use serde::Serialize;

use crate::correlator::CorrelatedSession;
use crate::explain::{build_session_narrative, explain_syscall, SyscallExplanation};
use crate::model::{
    EpistemicTag, GraphEdge, GraphNode, PhaseSegment, ProcessNode, SessionMetadata, TraceEvent,
    TraceEventKind, TrackedFd,
};
use crate::Result;

/// Narrative item included in the exported UI session payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NarrativeItem {
    pub epistemic: EpistemicTag,
    pub text: String,
}

/// Complete self-contained session payload consumed by the `kernel-ray` visualizer UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UiSessionDocument {
    pub metadata: SessionMetadata,
    pub root_pid: Option<u32>,
    pub processes: Vec<ProcessNode>,
    pub fds: Vec<TrackedFd>,
    pub phases: Vec<PhaseSegment>,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub events: Vec<TraceEvent>,
    pub explanations: BTreeMap<String, SyscallExplanation>,
    pub narrative: Vec<NarrativeItem>,
}

/// Converts a [`CorrelatedSession`] into a [`UiSessionDocument`] with precomputed explanations.
#[must_use]
pub fn build_ui_document(session: &CorrelatedSession) -> UiSessionDocument {
    let mut seen_syscalls = HashSet::new();
    let mut explanations = BTreeMap::new();

    for event in &session.bundle.events {
        if let TraceEventKind::Syscall { name, .. } = &event.kind {
            if seen_syscalls.insert(name.as_str()) {
                explanations.insert(name.clone(), explain_syscall(name));
            }
        }
    }

    let narrative = build_session_narrative(session)
        .into_iter()
        .map(|(epistemic, text)| NarrativeItem { epistemic, text })
        .collect();

    UiSessionDocument {
        metadata: session.bundle.metadata.clone(),
        root_pid: session.root_pid,
        processes: session.processes.clone(),
        fds: session.fds.clone(),
        phases: session.phases.clone(),
        nodes: session.nodes.clone(),
        edges: session.edges.clone(),
        events: session.bundle.events.clone(),
        explanations,
        narrative,
    }
}

/// Serializes a [`CorrelatedSession`] as a [`UiSessionDocument`] JSON payload.
///
/// # Errors
/// Returns [`crate::CoreError::Json`] if serialization fails.
pub fn write_ui_json<W: Write>(session: &CorrelatedSession, writer: W) -> Result<()> {
    let doc = build_ui_document(session);
    serde_json::to_writer_pretty(writer, &doc)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::correlator::correlate_session;
    use crate::model::{
        CommandSummary, EpistemicTag, SessionMetadata, SyscallReturn, TraceEvent, TraceEventKind,
    };
    use crate::ObservationBundle;

    use super::build_ui_document;

    #[test]
    fn builds_ui_document_with_syscall_explanations_and_narrative() {
        let bundle = ObservationBundle {
            metadata: SessionMetadata {
                session_id: "ui-1".to_string(),
                backend: "strace".to_string(),
                command: CommandSummary {
                    program: "ls".to_string(),
                    args: vec![],
                    cwd: "/tmp".to_string(),
                    exit_code: Some(0),
                    terminating_signal: None,
                    started_at_ns: 10,
                    ended_at_ns: Some(20),
                    stdout: vec![],
                    stderr: vec![],
                },
                warnings: vec![],
                truncated: false,
            },
            raw_lines: vec![],
            events: vec![TraceEvent {
                id: 1,
                tid: 10,
                pid: None,
                timestamp_ns: 10,
                duration_ns: Some(100),
                kind: TraceEventKind::Syscall {
                    name: "getdents64".to_string(),
                    raw_args: "3</tmp>, 0x1000, 32768".to_string(),
                    args: vec![],
                    return_value: SyscallReturn::Signed(128),
                    fd_annotations: vec![],
                },
                epistemic: EpistemicTag::Observed,
                raw_line_seq: 1,
            }],
        };

        let correlated = correlate_session(bundle);
        let doc = build_ui_document(&correlated);
        assert!(doc.explanations.contains_key("getdents64"));
        assert!(!doc.narrative.is_empty());
    }
}
