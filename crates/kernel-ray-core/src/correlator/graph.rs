use std::collections::BTreeMap;

use crate::model::{
    EntityKind, EpistemicTag, FdAnnotation, FdTargetKind, GraphEdge, GraphNode, ProcessNode,
    RelationKind, SyscallReturn, TraceEvent, TraceEventKind,
};

/// Result of aggregating observed syscalls into entity-level graph nodes and edges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionGraph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

/// Builds an entity-only graph where repeated syscalls collapse onto weighted edges.
#[must_use]
pub fn build_execution_graph(events: &[TraceEvent], processes: &[ProcessNode]) -> ExecutionGraph {
    let mut builder = GraphBuilder::default();
    builder.seed_processes(processes);

    for event in events {
        builder.ingest_event(event);
    }

    ExecutionGraph {
        nodes: builder.nodes.into_values().collect(),
        edges: builder.edges.into_values().collect(),
    }
}

#[derive(Default)]
struct GraphBuilder {
    nodes: BTreeMap<String, GraphNode>,
    edges: BTreeMap<String, GraphEdge>,
}

impl GraphBuilder {
    fn seed_processes(&mut self, processes: &[ProcessNode]) {
        for proc_node in processes {
            let pid_id = format!("proc:{}", proc_node.pid);
            let proc_label = proc_node.executable.as_deref().map_or_else(
                || format!("pid {}", proc_node.pid),
                |exe| {
                    let short = exe.rsplit('/').next().unwrap_or(exe);
                    format!("{short} ({})", proc_node.pid)
                },
            );
            self.ensure_node(
                pid_id.clone(),
                EntityKind::Process,
                proc_label,
                Some(proc_node.pid),
                EpistemicTag::Observed,
            );

            if let Some(ppid) = proc_node.ppid {
                let parent_id = format!("proc:{ppid}");
                self.ensure_node(
                    parent_id.clone(),
                    EntityKind::Process,
                    format!("pid {ppid}"),
                    Some(ppid),
                    EpistemicTag::Inferred,
                );
                self.bump_edge(
                    &parent_id,
                    &pid_id,
                    RelationKind::Creates,
                    "clone/fork",
                    0,
                    0,
                    false,
                    EpistemicTag::Inferred,
                );
            }

            if let Some(exe) = &proc_node.executable {
                let exe_id = format!("exe:{exe}");
                self.ensure_node(
                    exe_id.clone(),
                    EntityKind::Executable,
                    exe.clone(),
                    None,
                    EpistemicTag::Observed,
                );
                self.bump_edge(
                    &pid_id,
                    &exe_id,
                    RelationKind::Executes,
                    "execve",
                    0,
                    0,
                    false,
                    EpistemicTag::Observed,
                );
            }
        }
    }

    fn ingest_event(&mut self, event: &TraceEvent) {
        let pid = event.pid.unwrap_or(event.tid);
        let proc_id = format!("proc:{pid}");
        let dur = event.duration_ns.unwrap_or(0);

        match &event.kind {
            TraceEventKind::Syscall {
                name,
                return_value,
                fd_annotations,
                ..
            } => {
                let is_err = return_value.is_error();
                let relation = classify_relation(name);
                if let Some(relation) = relation {
                    for ann in fd_annotations {
                        if let Some((target_id, kind, label)) = resource_from_annotation(ann) {
                            self.ensure_node(
                                target_id.clone(),
                                kind,
                                label,
                                None,
                                EpistemicTag::Inferred,
                            );
                            self.bump_edge(
                                &proc_id,
                                &target_id,
                                relation,
                                name,
                                event.id,
                                dur,
                                is_err,
                                EpistemicTag::Inferred,
                            );
                        }
                    }
                }
                if let SyscallReturn::Fd(ref ret_ann) = return_value {
                    if let Some((target_id, kind, label)) = resource_from_annotation(ret_ann) {
                        self.ensure_node(
                            target_id.clone(),
                            kind,
                            label,
                            None,
                            EpistemicTag::Observed,
                        );
                        self.bump_edge(
                            &proc_id,
                            &target_id,
                            RelationKind::Opens,
                            name,
                            event.id,
                            dur,
                            is_err,
                            EpistemicTag::Observed,
                        );
                    }
                }
            }
            TraceEventKind::Signal { signal, .. } => {
                let sig_id = format!("signal:{signal}");
                self.ensure_node(
                    sig_id.clone(),
                    EntityKind::Signal,
                    signal.clone(),
                    None,
                    EpistemicTag::Observed,
                );
                self.bump_edge(
                    &sig_id,
                    &proc_id,
                    RelationKind::Signals,
                    signal,
                    event.id,
                    0,
                    false,
                    EpistemicTag::Observed,
                );
            }
            TraceEventKind::ProcessExit { .. } | TraceEventKind::Unparsed { .. } => {}
        }
    }

    fn ensure_node(
        &mut self,
        id: String,
        kind: EntityKind,
        label: String,
        pid: Option<u32>,
        epistemic: EpistemicTag,
    ) {
        self.nodes.entry(id.clone()).or_insert(GraphNode {
            id,
            kind,
            label,
            pid,
            epistemic,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn bump_edge(
        &mut self,
        source: &str,
        target: &str,
        relation: RelationKind,
        syscall: &str,
        event_id: u64,
        duration_ns: u64,
        is_error: bool,
        epistemic: EpistemicTag,
    ) {
        let edge_id = format!("{source}->{target}:{relation:?}");
        let edge = self
            .edges
            .entry(edge_id.clone())
            .or_insert_with(|| GraphEdge {
                id: edge_id,
                source: source.to_string(),
                target: target.to_string(),
                relation,
                syscall_count: 0,
                first_event_id: event_id,
                last_event_id: event_id,
                total_duration_ns: 0,
                error_count: 0,
                sample_syscalls: Vec::new(),
                epistemic,
            });
        edge.syscall_count += 1;
        if edge.first_event_id == 0 || (event_id > 0 && event_id < edge.first_event_id) {
            edge.first_event_id = event_id;
        }
        if event_id > edge.last_event_id {
            edge.last_event_id = event_id;
        }
        edge.total_duration_ns += duration_ns;
        if is_error {
            edge.error_count += 1;
        }
        if !edge.sample_syscalls.iter().any(|s| s == syscall) && edge.sample_syscalls.len() < 4 {
            edge.sample_syscalls.push(syscall.to_string());
        }
    }
}

fn classify_relation(syscall: &str) -> Option<RelationKind> {
    match syscall {
        "open" | "openat" | "openat2" | "creat" | "pipe" | "pipe2" | "socket" => {
            Some(RelationKind::Opens)
        }
        "read" | "pread64" | "readv" | "getdents64" | "recvfrom" | "recvmsg" => {
            Some(RelationKind::Reads)
        }
        "write" | "pwrite64" | "writev" | "sendto" | "sendmsg" => Some(RelationKind::Writes),
        "close" => Some(RelationKind::Closes),
        "connect" | "bind" | "listen" | "accept" | "accept4" => {
            Some(RelationKind::CommunicatesWith)
        }
        _ => None,
    }
}

fn resource_from_annotation(ann: &FdAnnotation) -> Option<(String, EntityKind, String)> {
    if ann.symbolic.as_deref() == Some("AT_FDCWD") {
        return None;
    }
    let kind = if is_external_daemon_socket(&ann.target) {
        EntityKind::ExternalDaemon
    } else {
        match ann.kind {
            FdTargetKind::Directory => EntityKind::Directory,
            FdTargetKind::Pipe => EntityKind::Pipe,
            FdTargetKind::Socket => EntityKind::Socket,
            FdTargetKind::StandardStream => EntityKind::StandardStream,
            FdTargetKind::File | FdTargetKind::Device | FdTargetKind::AnonInode => EntityKind::File,
            FdTargetKind::Unknown => return None,
        }
    };
    let id = format!("res:{}", ann.target);
    Some((id, kind, ann.target.clone()))
}

fn is_external_daemon_socket(target: &str) -> bool {
    target.contains("docker.sock")
        || target.contains("podman.sock")
        || target.contains("/run/systemd/")
        || target.contains("/run/dbus/")
        || target.contains("/var/run/dbus/")
}

#[cfg(test)]
mod tests {
    use crate::model::{
        EpistemicTag, FdAnnotation, ProcessNode, SyscallReturn, TraceEvent, TraceEventKind,
    };

    use super::build_execution_graph;

    #[test]
    fn collapses_repeated_reads_into_one_weighted_edge() {
        let procs = vec![ProcessNode {
            pid: 50,
            ppid: None,
            executable: Some("/usr/bin/cat".to_string()),
            argv: vec!["cat".to_string()],
            start_ns: 0,
            end_ns: Some(100),
            exit_status: None,
            tids: vec![50],
            epistemic: EpistemicTag::Observed,
        }];

        let mut events = Vec::new();
        for id in 1..=5 {
            events.push(TraceEvent {
                id,
                tid: 50,
                pid: Some(50),
                timestamp_ns: i64::try_from(id).unwrap_or(0) * 10,
                duration_ns: Some(20),
                kind: TraceEventKind::Syscall {
                    name: "read".to_string(),
                    raw_args: "3</etc/hosts>, \"...\", 4096".to_string(),
                    args: Vec::new(),
                    return_value: SyscallReturn::Signed(100),
                    fd_annotations: vec![FdAnnotation::numeric(3, "/etc/hosts")],
                },
                epistemic: EpistemicTag::Observed,
                raw_line_seq: id,
            });
        }

        let graph = build_execution_graph(&events, &procs);
        let read_edge = graph
            .edges
            .iter()
            .find(|e| e.target == "res:/etc/hosts")
            .expect("hosts read edge");
        assert_eq!(read_edge.syscall_count, 5);
        assert_eq!(read_edge.total_duration_ns, 100);
    }
}
