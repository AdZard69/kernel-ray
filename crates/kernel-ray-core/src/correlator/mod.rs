//! Execution correlator converting raw syscalls into process trees, FD tables, phases, and graphs.

pub mod fd_table;
pub mod graph;
pub mod phase_folder;
pub mod pid_tree;

use serde::{Deserialize, Serialize};

use crate::model::{GraphEdge, GraphNode, PhaseSegment, ProcessNode, TrackedFd};
use crate::ObservationBundle;

pub use fd_table::build_fd_table;
pub use graph::{build_execution_graph, ExecutionGraph};
pub use phase_folder::fold_execution_phases;
pub use pid_tree::{build_process_tree, ProcessTreeResult};

/// Full correlated execution model derived from an [`ObservationBundle`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorrelatedSession {
    pub bundle: ObservationBundle,
    pub root_pid: Option<u32>,
    pub processes: Vec<ProcessNode>,
    pub fds: Vec<TrackedFd>,
    pub phases: Vec<PhaseSegment>,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

/// Runs the full correlation pipeline (process tree, FD table, phase folding, entity graph).
#[must_use]
pub fn correlate_session(mut bundle: ObservationBundle) -> CorrelatedSession {
    let tree = build_process_tree(&mut bundle.events);
    let fds = build_fd_table(&bundle.events, &tree);
    let phases = fold_execution_phases(&bundle.events, &tree.processes);
    let graph = build_execution_graph(&bundle.events, &tree.processes);

    CorrelatedSession {
        bundle,
        root_pid: tree.root_pid,
        processes: tree.processes,
        fds,
        phases,
        nodes: graph.nodes,
        edges: graph.edges,
    }
}
