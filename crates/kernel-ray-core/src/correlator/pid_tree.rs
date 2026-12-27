use std::collections::{BTreeMap, HashMap};

use crate::model::{
    EpistemicTag, ProcessExitStatus, ProcessNode, SyscallArg, SyscallReturn, TraceEvent,
    TraceEventKind,
};

/// Reconstructed process tree and per-TID to TGID (PID) mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessTreeResult {
    pub root_pid: Option<u32>,
    pub processes: Vec<ProcessNode>,
    pub tid_to_pid: HashMap<u32, u32>,
    /// Maps `child_pid -> parent_pid` for processes created without `CLONE_FILES`.
    pub cloned_fd_parents: HashMap<u32, u32>,
    /// Maps `child_pid -> parent_pid` for tasks sharing their parent's FD table (`CLONE_FILES`).
    pub shared_fd_pids: HashMap<u32, u32>,
}

#[derive(Default)]
struct TreeState {
    root_pid: Option<u32>,
    processes: BTreeMap<u32, ProcessNode>,
    tid_to_pid: HashMap<u32, u32>,
    cloned_fd_parents: HashMap<u32, u32>,
    shared_fd_pids: HashMap<u32, u32>,
    pending_parent_link: HashMap<u32, (u32, bool)>,
}

/// Correlates process creation, thread cloning, `execve` replacements, and exits.
///
/// Updates each [`TraceEvent::pid`] in-place with the resolved Linux TGID.
pub fn build_process_tree(events: &mut [TraceEvent]) -> ProcessTreeResult {
    let mut state = TreeState::default();

    for event in events.iter_mut() {
        let pid = state.resolve_or_register_pid(event.tid, event.timestamp_ns);
        event.pid = Some(pid);
        state.apply_event(pid, event);
    }

    ProcessTreeResult {
        root_pid: state.root_pid,
        processes: state.processes.into_values().collect(),
        tid_to_pid: state.tid_to_pid,
        cloned_fd_parents: state.cloned_fd_parents,
        shared_fd_pids: state.shared_fd_pids,
    }
}

impl TreeState {
    fn resolve_or_register_pid(&mut self, tid: u32, timestamp_ns: i64) -> u32 {
        if let Some(&existing) = self.tid_to_pid.get(&tid) {
            return existing;
        }

        let (ppid, share_files) = self
            .pending_parent_link
            .remove(&tid)
            .map_or((None, false), |(p, sf)| (Some(p), sf));

        if self.root_pid.is_none() {
            self.root_pid = Some(tid);
        }
        if let Some(parent_pid) = ppid {
            if share_files {
                self.shared_fd_pids.insert(tid, parent_pid);
            } else {
                self.cloned_fd_parents.insert(tid, parent_pid);
            }
        }

        self.tid_to_pid.insert(tid, tid);
        self.processes.entry(tid).or_insert_with(|| ProcessNode {
            pid: tid,
            ppid,
            executable: None,
            argv: Vec::new(),
            start_ns: timestamp_ns,
            end_ns: None,
            exit_status: None,
            tids: vec![tid],
            epistemic: EpistemicTag::Observed,
        });
        tid
    }

    fn apply_event(&mut self, pid: u32, event: &TraceEvent) {
        match &event.kind {
            TraceEventKind::Syscall {
                name,
                raw_args,
                args,
                return_value,
                ..
            } => self.apply_syscall(pid, event.timestamp_ns, name, raw_args, args, return_value),
            TraceEventKind::ProcessExit { status } if event.tid == pid => {
                if let Some(proc_node) = self.processes.get_mut(&pid) {
                    proc_node.end_ns = Some(event.timestamp_ns);
                    proc_node.exit_status = Some(status.clone());
                }
            }
            _ => {}
        }
    }

    fn apply_syscall(
        &mut self,
        pid: u32,
        timestamp_ns: i64,
        name: &str,
        raw_args: &str,
        args: &[SyscallArg],
        return_value: &SyscallReturn,
    ) {
        if name == "execve" || name == "execveat" {
            if let Some((exec_path, cmd_args)) = parse_exec_details(name, args) {
                if let Some(proc_node) = self.processes.get_mut(&pid) {
                    proc_node.executable = Some(exec_path);
                    proc_node.argv = cmd_args;
                }
            }
        } else if matches!(name, "clone" | "clone3" | "fork" | "vfork") {
            self.record_spawn(pid, raw_args, return_value);
        } else if name == "exit_group" {
            if let Some(proc_node) = self.processes.get_mut(&pid) {
                proc_node.end_ns = Some(timestamp_ns);
                if let Some(first_arg) = args.first() {
                    if let Ok(code) = first_arg.raw.trim().parse::<i32>() {
                        proc_node.exit_status = Some(ProcessExitStatus::Exited(code));
                    }
                }
            }
        }
    }

    fn record_spawn(&mut self, pid: u32, raw_args: &str, return_value: &SyscallReturn) {
        let SyscallReturn::Signed(child_tid_signed) = *return_value else {
            return;
        };
        let Ok(child_tid) = u32::try_from(child_tid_signed) else {
            return;
        };
        if child_tid == 0 {
            return;
        }

        if raw_args.contains("CLONE_THREAD") {
            self.tid_to_pid.insert(child_tid, pid);
            if let Some(proc_node) = self.processes.get_mut(&pid) {
                if !proc_node.tids.contains(&child_tid) {
                    proc_node.tids.push(child_tid);
                }
            }
        } else {
            let shares_files = raw_args.contains("CLONE_FILES");
            self.pending_parent_link
                .insert(child_tid, (pid, shares_files));
            if let Some(existing_child) = self.processes.get_mut(&child_tid) {
                existing_child.ppid = Some(pid);
                existing_child.epistemic = EpistemicTag::Inferred;
            }
        }
    }
}

fn parse_exec_details(name: &str, params: &[SyscallArg]) -> Option<(String, Vec<String>)> {
    let path_idx = usize::from(name == "execveat");
    let argv_idx = path_idx + 1;
    let raw_path = params.get(path_idx)?.raw.trim();
    let exec_path = unquote_strace_string(raw_path)?;
    let cmd_args = params
        .get(argv_idx)
        .map_or_default(|arg| parse_strace_string_array(&arg.raw));
    Some((exec_path, cmd_args))
}

fn unquote_strace_string(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let inner = trimmed.strip_prefix('"')?.strip_suffix('"')?;
    Some(inner.replace("\\\"", "\"").replace("\\\\", "\\"))
}

fn parse_strace_string_array(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    let bytes = inner.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let start = i;
            i += 1;
            let mut escaped = false;
            while i < bytes.len() {
                if escaped {
                    escaped = false;
                } else if bytes[i] == b'\\' {
                    escaped = true;
                } else if bytes[i] == b'"' {
                    if let Some(s) = unquote_strace_string(&inner[start..=i]) {
                        items.push(s);
                    }
                    i += 1;
                    break;
                }
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use crate::model::{
        EpistemicTag, ProcessExitStatus, SyscallArg, SyscallReturn, TraceEvent, TraceEventKind,
    };

    use super::build_process_tree;

    fn syscall_ev(id: u64, tid: u32, ts: i64, name: &str, raw_args: &str, ret: i64) -> TraceEvent {
        TraceEvent {
            id,
            tid,
            pid: None,
            timestamp_ns: ts,
            duration_ns: Some(10_000),
            kind: TraceEventKind::Syscall {
                name: name.to_string(),
                raw_args: raw_args.to_string(),
                args: raw_args
                    .split(',')
                    .map(|s| SyscallArg {
                        raw: s.trim().to_string(),
                        fd_annotation: None,
                    })
                    .collect(),
                return_value: SyscallReturn::Signed(ret),
                fd_annotations: Vec::new(),
            },
            epistemic: EpistemicTag::Observed,
            raw_line_seq: id,
        }
    }

    #[test]
    fn distinguishes_clone3_threads_from_child_processes() {
        let mut events = vec![
            TraceEvent {
                id: 1,
                tid: 100,
                pid: None,
                timestamp_ns: 10,
                duration_ns: Some(50),
                kind: TraceEventKind::Syscall {
                    name: "execve".to_string(),
                    raw_args: r#""/usr/bin/python3", ["python3", "app.py"], 0x0"#.to_string(),
                    args: vec![
                        SyscallArg {
                            raw: r#""/usr/bin/python3""#.to_string(),
                            fd_annotation: None,
                        },
                        SyscallArg {
                            raw: r#"["python3", "app.py"]"#.to_string(),
                            fd_annotation: None,
                        },
                    ],
                    return_value: SyscallReturn::Signed(0),
                    fd_annotations: Vec::new(),
                },
                epistemic: EpistemicTag::Observed,
                raw_line_seq: 1,
            },
            syscall_ev(
                2,
                100,
                20,
                "clone3",
                "{flags=CLONE_VM|CLONE_THREAD|CLONE_FILES}",
                101,
            ),
            syscall_ev(3, 101, 25, "gettid", "", 101),
            syscall_ev(4, 100, 30, "vfork", "", 200),
            syscall_ev(5, 200, 35, "getpid", "", 200),
            TraceEvent {
                id: 6,
                tid: 200,
                pid: None,
                timestamp_ns: 40,
                duration_ns: None,
                kind: TraceEventKind::ProcessExit {
                    status: ProcessExitStatus::Exited(0),
                },
                epistemic: EpistemicTag::Observed,
                raw_line_seq: 6,
            },
        ];

        let tree = build_process_tree(&mut events);
        assert_eq!(tree.root_pid, Some(100));
        assert_eq!(tree.processes.len(), 2);

        let parent = &tree.processes[0];
        assert_eq!(parent.pid, 100);
        assert_eq!(parent.executable.as_deref(), Some("/usr/bin/python3"));
        assert_eq!(parent.argv, vec!["python3", "app.py"]);
        assert_eq!(parent.tids, vec![100, 101]);

        let child = &tree.processes[1];
        assert_eq!(child.pid, 200);
        assert_eq!(child.ppid, Some(100));
        assert_eq!(child.exit_status, Some(ProcessExitStatus::Exited(0)));

        assert_eq!(events[2].pid, Some(100));
        assert_eq!(events[4].pid, Some(200));
    }
}
