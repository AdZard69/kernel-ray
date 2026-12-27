use std::collections::{HashMap, HashSet};

use crate::model::{
    EpistemicTag, FdAnnotation, FdTargetKind, SyscallArg, SyscallReturn, TraceEvent,
    TraceEventKind, TrackedFd,
};

use super::pid_tree::ProcessTreeResult;

/// Reconstructed per-process file descriptor lifetimes across opens, pipes, dups, forks, and execs.
#[must_use]
pub fn build_fd_table(events: &[TraceEvent], tree: &ProcessTreeResult) -> Vec<TrackedFd> {
    let mut tracker = FdTracker::default();
    if let Some(root_pid) = tree.root_pid {
        tracker.seed_stdio(root_pid);
    }

    for event in events {
        let pid = event.pid.unwrap_or(event.tid);
        if !tracker.initialized_pids.contains(&pid) {
            if let Some(&parent_pid) = tree.cloned_fd_parents.get(&pid) {
                tracker.inherit_open_fds(parent_pid, pid);
            } else {
                tracker.seed_stdio(pid);
            }
        }

        if let TraceEventKind::Syscall {
            name,
            raw_args,
            args,
            return_value,
            fd_annotations,
        } = &event.kind
        {
            tracker.apply_syscall(
                pid,
                event.id,
                name,
                raw_args,
                args,
                return_value,
                fd_annotations,
            );
        }
    }

    tracker.history
}

#[derive(Default)]
struct FdTracker {
    initialized_pids: HashSet<u32>,
    /// Active `(pid, fd) -> index in history`.
    active: HashMap<(u32, i32), usize>,
    history: Vec<TrackedFd>,
}

impl FdTracker {
    fn seed_stdio(&mut self, pid: u32) {
        self.initialized_pids.insert(pid);
        for (fd, label) in [(0, "stdin"), (1, "stdout"), (2, "stderr")] {
            self.open_fd(
                pid,
                fd,
                label.to_string(),
                FdTargetKind::StandardStream,
                None,
                false,
                EpistemicTag::Inferred,
            );
        }
    }

    fn inherit_open_fds(&mut self, parent_pid: u32, child_pid: u32) {
        self.initialized_pids.insert(child_pid);
        let inherited: Vec<TrackedFd> = self
            .active
            .iter()
            .filter(|((p, _), _)| *p == parent_pid)
            .map(|(_, &idx)| self.history[idx].clone())
            .collect();

        for entry in inherited {
            self.open_fd(
                child_pid,
                entry.fd,
                entry.target,
                entry.kind,
                entry.opened_at_event_id,
                entry.close_on_exec,
                EpistemicTag::Inferred,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_syscall(
        &mut self,
        pid: u32,
        event_id: u64,
        name: &str,
        raw_args: &str,
        args: &[SyscallArg],
        return_value: &SyscallReturn,
        fd_annotations: &[FdAnnotation],
    ) {
        self.refresh_from_annotations(pid, fd_annotations);

        match name {
            "open" | "openat" | "openat2" | "creat" => {
                self.handle_open_file(pid, event_id, name, raw_args, args, return_value);
            }
            "socket" | "accept" | "accept4" | "epoll_create1" | "eventfd2" | "timerfd_create"
            | "memfd_create" => {
                self.handle_open_kernel_fd(pid, event_id, name, raw_args, return_value);
            }
            "pipe" | "pipe2" => {
                self.handle_pipe(pid, event_id, raw_args, return_value, fd_annotations);
            }
            "dup" | "dup2" | "dup3" => {
                self.handle_dup(pid, event_id, name, raw_args, args, return_value);
            }
            "fcntl" => self.handle_fcntl(pid, event_id, args, return_value),
            "close" => {
                if matches!(return_value, SyscallReturn::Signed(0)) {
                    if let Some(fd) = args.first().and_then(|a| parse_leading_fd(&a.raw)) {
                        self.close_fd(pid, fd, event_id);
                    }
                }
            }
            "execve" | "execveat" => {
                if matches!(return_value, SyscallReturn::Signed(0)) {
                    self.close_cloexec_fds(pid, event_id);
                }
            }
            _ => {}
        }
    }

    fn handle_open_file(
        &mut self,
        pid: u32,
        event_id: u64,
        name: &str,
        raw_args: &str,
        args: &[SyscallArg],
        return_value: &SyscallReturn,
    ) {
        let Some((fd, target, kind)) = extract_returned_fd(return_value) else {
            return;
        };
        let resolved_target = if target.is_empty() {
            fallback_path_arg(name, args).unwrap_or_else(|| format!("fd:{fd}"))
        } else {
            target
        };
        let cloexec = raw_args.contains("O_CLOEXEC") || name == "creat";
        self.open_fd(
            pid,
            fd,
            resolved_target,
            kind,
            Some(event_id),
            cloexec,
            EpistemicTag::Observed,
        );
    }

    fn handle_open_kernel_fd(
        &mut self,
        pid: u32,
        event_id: u64,
        name: &str,
        raw_args: &str,
        return_value: &SyscallReturn,
    ) {
        let Some((fd, target, kind)) = extract_returned_fd(return_value) else {
            return;
        };
        let resolved_target = if target.is_empty() {
            format!("{name}:{fd}")
        } else {
            target
        };
        let resolved_kind = if kind == FdTargetKind::Unknown && name.starts_with("sock") {
            FdTargetKind::Socket
        } else {
            kind
        };
        let cloexec = raw_args.contains("_CLOEXEC");
        self.open_fd(
            pid,
            fd,
            resolved_target,
            resolved_kind,
            Some(event_id),
            cloexec,
            EpistemicTag::Observed,
        );
    }

    fn handle_pipe(
        &mut self,
        pid: u32,
        event_id: u64,
        raw_args: &str,
        return_value: &SyscallReturn,
        fd_annotations: &[FdAnnotation],
    ) {
        if !matches!(return_value, SyscallReturn::Signed(0)) {
            return;
        }
        let cloexec = raw_args.contains("O_CLOEXEC");
        for ann in fd_annotations {
            if let Some(fd) = ann.fd {
                self.open_fd(
                    pid,
                    fd,
                    ann.target.clone(),
                    FdTargetKind::Pipe,
                    Some(event_id),
                    cloexec,
                    EpistemicTag::Observed,
                );
            }
        }
    }

    fn handle_dup(
        &mut self,
        pid: u32,
        event_id: u64,
        name: &str,
        raw_args: &str,
        args: &[SyscallArg],
        return_value: &SyscallReturn,
    ) {
        let Some((new_fd, ret_target, ret_kind)) = extract_returned_fd(return_value) else {
            return;
        };
        let old_fd = args.first().and_then(|a| parse_leading_fd(&a.raw));
        let inherited = old_fd.and_then(|ofd| {
            self.active
                .get(&(pid, ofd))
                .map(|&idx| (self.history[idx].target.clone(), self.history[idx].kind))
        });
        let (target, kind) = if !ret_target.is_empty() {
            (ret_target, ret_kind)
        } else if let Some(prev) = inherited {
            prev
        } else {
            (format!("dup:{new_fd}"), FdTargetKind::Unknown)
        };
        let cloexec = name == "dup3" && raw_args.contains("O_CLOEXEC");
        self.open_fd(
            pid,
            new_fd,
            target,
            kind,
            Some(event_id),
            cloexec,
            EpistemicTag::Inferred,
        );
    }

    fn handle_fcntl(
        &mut self,
        pid: u32,
        event_id: u64,
        args: &[SyscallArg],
        return_value: &SyscallReturn,
    ) {
        let Some(cmd) = args.get(1).map(|a| a.raw.trim()) else {
            return;
        };
        let Some(old_fd) = args.first().and_then(|a| parse_leading_fd(&a.raw)) else {
            return;
        };

        if cmd == "F_SETFD" && args.get(2).is_some_and(|a| a.raw.contains("FD_CLOEXEC")) {
            if let Some(&idx) = self.active.get(&(pid, old_fd)) {
                self.history[idx].close_on_exec = true;
            }
        } else if cmd == "F_DUPFD" || cmd == "F_DUPFD_CLOEXEC" {
            if let Some((new_fd, ret_target, ret_kind)) = extract_returned_fd(return_value) {
                let (target, kind) = if !ret_target.is_empty() {
                    (ret_target, ret_kind)
                } else if let Some(&idx) = self.active.get(&(pid, old_fd)) {
                    (self.history[idx].target.clone(), self.history[idx].kind)
                } else {
                    (format!("dup:{new_fd}"), FdTargetKind::Unknown)
                };
                self.open_fd(
                    pid,
                    new_fd,
                    target,
                    kind,
                    Some(event_id),
                    cmd == "F_DUPFD_CLOEXEC",
                    EpistemicTag::Inferred,
                );
            }
        }
    }

    fn refresh_from_annotations(&mut self, pid: u32, annotations: &[FdAnnotation]) {
        for ann in annotations {
            let Some(fd) = ann.fd else {
                continue;
            };
            if let Some(&idx) = self.active.get(&(pid, fd)) {
                if self.history[idx].kind == FdTargetKind::StandardStream
                    || self.history[idx].kind == FdTargetKind::Unknown
                {
                    self.history[idx].target.clone_from(&ann.target);
                    self.history[idx].kind = ann.kind;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn open_fd(
        &mut self,
        pid: u32,
        fd: i32,
        target: String,
        kind: FdTargetKind,
        opened_at_event_id: Option<u64>,
        close_on_exec: bool,
        epistemic: EpistemicTag,
    ) {
        if let Some(prev_idx) = self.active.remove(&(pid, fd)) {
            if self.history[prev_idx].closed_at_event_id.is_none() {
                self.history[prev_idx].closed_at_event_id = opened_at_event_id;
            }
        }

        let idx = self.history.len();
        self.history.push(TrackedFd {
            pid,
            fd,
            target,
            kind,
            opened_at_event_id,
            closed_at_event_id: None,
            close_on_exec,
            epistemic,
        });
        self.active.insert((pid, fd), idx);
    }

    fn close_fd(&mut self, pid: u32, fd: i32, event_id: u64) {
        if let Some(idx) = self.active.remove(&(pid, fd)) {
            self.history[idx].closed_at_event_id = Some(event_id);
        }
    }

    fn close_cloexec_fds(&mut self, pid: u32, event_id: u64) {
        let to_close: Vec<i32> = self
            .active
            .iter()
            .filter_map(|((p, fd), &idx)| {
                (*p == pid && self.history[idx].close_on_exec).then_some(*fd)
            })
            .collect();
        for fd in to_close {
            self.close_fd(pid, fd, event_id);
        }
    }
}

fn extract_returned_fd(ret: &SyscallReturn) -> Option<(i32, String, FdTargetKind)> {
    match ret {
        SyscallReturn::Fd(ann) => ann.fd.map(|fd| (fd, ann.target.clone(), ann.kind)),
        SyscallReturn::Signed(val) if *val >= 0 => i32::try_from(*val)
            .ok()
            .map(|fd| (fd, String::new(), FdTargetKind::Unknown)),
        _ => None,
    }
}

fn fallback_path_arg(name: &str, args: &[SyscallArg]) -> Option<String> {
    let idx = usize::from(name == "openat" || name == "openat2");
    let raw = args.get(idx)?.raw.trim();
    raw.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .map(ToString::to_string)
}

fn parse_leading_fd(raw: &str) -> Option<i32> {
    let trimmed = raw.trim();
    let prefix = trimmed.split('<').next().unwrap_or(trimmed);
    prefix.parse::<i32>().ok()
}

#[cfg(test)]
mod tests {
    use crate::correlator::build_process_tree;
    use crate::model::{
        EpistemicTag, FdAnnotation, FdTargetKind, SyscallArg, SyscallReturn, TraceEvent,
        TraceEventKind,
    };

    use super::build_fd_table;

    #[test]
    fn tracks_pipe2_inheritance_dup2_close_and_cloexec_on_execve() {
        let mut events = vec![
            TraceEvent {
                id: 1,
                tid: 10,
                pid: None,
                timestamp_ns: 10,
                duration_ns: Some(10),
                kind: TraceEventKind::Syscall {
                    name: "pipe2".to_string(),
                    raw_args: "[3<pipe:[99]>, 4<pipe:[99]>], O_CLOEXEC".to_string(),
                    args: vec![],
                    return_value: SyscallReturn::Signed(0),
                    fd_annotations: vec![
                        FdAnnotation::numeric(3, "pipe:[99]"),
                        FdAnnotation::numeric(4, "pipe:[99]"),
                    ],
                },
                epistemic: EpistemicTag::Observed,
                raw_line_seq: 1,
            },
            TraceEvent {
                id: 2,
                tid: 10,
                pid: None,
                timestamp_ns: 20,
                duration_ns: Some(10),
                kind: TraceEventKind::Syscall {
                    name: "vfork".to_string(),
                    raw_args: String::new(),
                    args: vec![],
                    return_value: SyscallReturn::Signed(11),
                    fd_annotations: vec![],
                },
                epistemic: EpistemicTag::Observed,
                raw_line_seq: 2,
            },
            TraceEvent {
                id: 3,
                tid: 11,
                pid: None,
                timestamp_ns: 25,
                duration_ns: Some(10),
                kind: TraceEventKind::Syscall {
                    name: "dup2".to_string(),
                    raw_args: "4<pipe:[99]>, 1</dev/null<char 1:3>>".to_string(),
                    args: vec![
                        SyscallArg {
                            raw: "4<pipe:[99]>".to_string(),
                            fd_annotation: Some(FdAnnotation::numeric(4, "pipe:[99]")),
                        },
                        SyscallArg {
                            raw: "1</dev/null<char 1:3>>".to_string(),
                            fd_annotation: None,
                        },
                    ],
                    return_value: SyscallReturn::Fd(FdAnnotation::numeric(1, "pipe:[99]")),
                    fd_annotations: vec![],
                },
                epistemic: EpistemicTag::Observed,
                raw_line_seq: 3,
            },
            TraceEvent {
                id: 4,
                tid: 11,
                pid: None,
                timestamp_ns: 30,
                duration_ns: Some(10),
                kind: TraceEventKind::Syscall {
                    name: "execve".to_string(),
                    raw_args: r#""/bin/ls", ["ls"], 0x0"#.to_string(),
                    args: vec![],
                    return_value: SyscallReturn::Signed(0),
                    fd_annotations: vec![],
                },
                epistemic: EpistemicTag::Observed,
                raw_line_seq: 4,
            },
        ];

        let tree = build_process_tree(&mut events);
        let fds = build_fd_table(&events, &tree);

        let child_fd3 = fds
            .iter()
            .find(|f| f.pid == 11 && f.fd == 3)
            .expect("child inherited fd 3");
        assert_eq!(child_fd3.closed_at_event_id, Some(4));

        let child_fd1 = fds
            .iter()
            .find(|f| f.pid == 11 && f.fd == 1 && f.kind == FdTargetKind::Pipe)
            .expect("child dup2 fd 1");
        assert_eq!(child_fd1.closed_at_event_id, None);
    }
}
