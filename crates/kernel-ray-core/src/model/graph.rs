use serde::{Deserialize, Serialize};

use super::EpistemicTag;

/// Entity-level node kinds in the execution graph (syscalls live on edges, not nodes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Shell,
    Process,
    Executable,
    File,
    Directory,
    Pipe,
    Socket,
    StandardStream,
    Signal,
    ExternalDaemon,
}

/// Relationship label between two entities in the execution graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationKind {
    Creates,
    Executes,
    Opens,
    Reads,
    Writes,
    Closes,
    CommunicatesWith,
    Signals,
    Exits,
}

/// Node in the aggregated entity execution graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub kind: EntityKind,
    pub label: String,
    pub pid: Option<u32>,
    pub epistemic: EpistemicTag,
}

/// Aggregated relationship edge collapsing repeated syscalls between two entities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphEdge {
    pub id: String,
    pub source: String,
    pub target: String,
    pub relation: RelationKind,
    pub syscall_count: u64,
    pub first_event_id: u64,
    pub last_event_id: u64,
    pub total_duration_ns: u64,
    pub error_count: u64,
    pub sample_syscalls: Vec<String>,
    pub epistemic: EpistemicTag,
}

#[cfg(test)]
mod tests {
    use super::{EntityKind, EpistemicTag, GraphEdge, GraphNode, RelationKind};

    #[test]
    fn constructs_entity_node_and_aggregated_edge() {
        let proc_node = GraphNode {
            id: "proc:42".to_string(),
            kind: EntityKind::Process,
            label: "ls (42)".to_string(),
            pid: Some(42),
            epistemic: EpistemicTag::Inferred,
        };
        let edge = GraphEdge {
            id: "proc:42->file:/etc/ld.so.cache:reads".to_string(),
            source: proc_node.id.clone(),
            target: "file:/etc/ld.so.cache".to_string(),
            relation: RelationKind::Reads,
            syscall_count: 3,
            first_event_id: 10,
            last_event_id: 14,
            total_duration_ns: 45_000,
            error_count: 0,
            sample_syscalls: vec!["read".to_string()],
            epistemic: EpistemicTag::Inferred,
        };

        assert_eq!(edge.syscall_count, 3);
        assert_eq!(proc_node.kind, EntityKind::Process);
    }
}
