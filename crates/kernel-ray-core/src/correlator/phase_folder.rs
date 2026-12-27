use std::collections::BTreeMap;

use crate::model::{
    EpistemicTag, ExecutionPhaseKind, PhaseSegment, ProcessNode, TraceEvent, TraceEventKind,
};

/// Groups each process's events into contiguous logical phases (`Spawn & ELF Loading`,
/// `Runtime Init`, `Core Execution`, `Teardown`) so startup noise can be folded cleanly.
#[must_use]
pub fn fold_execution_phases(
    events: &[TraceEvent],
    processes: &[ProcessNode],
) -> Vec<PhaseSegment> {
    let mut by_pid: BTreeMap<u32, Vec<&TraceEvent>> = BTreeMap::new();
    for event in events {
        let pid = event.pid.unwrap_or(event.tid);
        by_pid.entry(pid).or_default().push(event);
    }

    let exec_by_pid: BTreeMap<u32, &str> = processes
        .iter()
        .filter_map(|p| p.executable.as_deref().map(|exe| (p.pid, exe)))
        .collect();

    let mut segments = Vec::new();
    let mut next_id: u64 = 1;

    for (pid, proc_events) in by_pid {
        let is_interpreter = exec_by_pid
            .get(&pid)
            .is_some_and(|exe| looks_like_interpreter(exe));
        let labels = classify_process_events(&proc_events, is_interpreter);
        coalesce_segments(pid, &proc_events, &labels, &mut next_id, &mut segments);
    }

    segments
}

fn classify_process_events(
    events: &[&TraceEvent],
    is_interpreter: bool,
) -> Vec<ExecutionPhaseKind> {
    let mut phases = Vec::with_capacity(events.len());
    let mut seen_core = false;
    let mut seen_elf_done = false;

    let first_exec_idx = events.iter().position(|e| {
        matches!(
            &e.kind,
            TraceEventKind::Syscall { name, .. } if name == "execve" || name == "execveat"
        )
    });
    let teardown_start = find_teardown_start(events);

    for (idx, event) in events.iter().enumerate() {
        if idx >= teardown_start {
            phases.push(ExecutionPhaseKind::Teardown);
            continue;
        }

        // Everything from child fork/vfork up to and including execve is spawn preparation.
        if first_exec_idx.is_some_and(|exec_idx| idx <= exec_idx) {
            phases.push(ExecutionPhaseKind::SpawnAndElfLoading);
            continue;
        }

        let phase = if seen_core {
            ExecutionPhaseKind::CoreExecution
        } else if !seen_elf_done && is_elf_loader_event(event) {
            ExecutionPhaseKind::SpawnAndElfLoading
        } else if is_interpreter && is_runtime_init_event(event) {
            seen_elf_done = true;
            ExecutionPhaseKind::RuntimeInit
        } else {
            seen_elf_done = true;
            seen_core = true;
            ExecutionPhaseKind::CoreExecution
        };
        phases.push(phase);
    }

    phases
}

fn find_teardown_start(events: &[&TraceEvent]) -> usize {
    let mut start = events.len();
    for (idx, event) in events.iter().enumerate().rev() {
        let is_teardown = match &event.kind {
            TraceEventKind::ProcessExit { .. } => true,
            TraceEventKind::Syscall { name, raw_args, .. } => {
                matches!(name.as_str(), "exit" | "exit_group" | "munmap")
                    || (name == "close"
                        && (matches!(raw_args.trim(), "0" | "1" | "2")
                            || raw_args.starts_with("0<")
                            || raw_args.starts_with("1<")
                            || raw_args.starts_with("2<")))
            }
            _ => false,
        };
        if is_teardown {
            start = idx;
        } else {
            break;
        }
    }
    start
}

fn is_elf_loader_event(event: &TraceEvent) -> bool {
    let TraceEventKind::Syscall {
        name,
        raw_args,
        fd_annotations,
        ..
    } = &event.kind
    else {
        return false;
    };

    if matches!(
        name.as_str(),
        "execve"
            | "execveat"
            | "brk"
            | "arch_prctl"
            | "set_tid_address"
            | "set_robust_list"
            | "rseq"
            | "prlimit64"
            | "mprotect"
            | "mmap"
            | "munmap"
            | "pread64"
            | "getrandom"
            | "access"
    ) {
        return true;
    }

    let touches_shared_lib_or_cache = raw_args.contains("/etc/ld.so")
        || raw_args.contains(".so")
        || raw_args.contains("/usr/lib")
        || raw_args.contains("/lib")
        || fd_annotations.iter().any(|ann| {
            ann.target.contains("/etc/ld.so")
                || ann.target.contains(".so")
                || ann.target.starts_with("/usr/lib")
                || ann.target.starts_with("/lib")
        });

    if matches!(
        name.as_str(),
        "openat" | "open" | "fstat" | "newfstatat" | "read" | "close"
    ) {
        return touches_shared_lib_or_cache;
    }

    false
}

fn is_runtime_init_event(event: &TraceEvent) -> bool {
    let TraceEventKind::Syscall { name, raw_args, .. } = &event.kind else {
        return false;
    };
    matches!(
        name.as_str(),
        "rt_sigaction"
            | "rt_sigprocmask"
            | "sigaltstack"
            | "futex"
            | "ioctl"
            | "getuid"
            | "geteuid"
            | "getgid"
            | "getegid"
            | "readlink"
            | "getcwd"
            | "getdents64"
            | "lseek"
            | "fstat"
            | "close"
            | "getrandom"
    ) || raw_args.contains("pyvenv")
        || raw_args.contains("python")
        || raw_args.contains("site-packages")
        || raw_args.contains("node_modules")
        || raw_args.contains("locale")
        || raw_args.contains("gconv")
        || raw_args.contains("zoneinfo")
        || raw_args.contains("overcommit_memory")
        || raw_args.contains("maps")
}

fn looks_like_interpreter(exe: &str) -> bool {
    let bin = exe.rsplit('/').next().unwrap_or(exe);
    bin.starts_with("python")
        || bin.starts_with("node")
        || bin == "ruby"
        || bin == "bash"
        || bin == "zsh"
}

fn coalesce_segments(
    pid: u32,
    events: &[&TraceEvent],
    labels: &[ExecutionPhaseKind],
    next_id: &mut u64,
    out: &mut Vec<PhaseSegment>,
) {
    let mut idx = 0;
    while idx < events.len() {
        let kind = labels[idx];
        let start_event_id = events[idx].id;
        let mut end_idx = idx;
        while end_idx + 1 < events.len() && labels[end_idx + 1] == kind {
            end_idx += 1;
        }
        out.push(PhaseSegment {
            id: *next_id,
            pid,
            kind,
            start_event_id,
            end_event_id: events[end_idx].id,
            event_count: end_idx - idx + 1,
            epistemic: EpistemicTag::Inferred,
        });
        *next_id += 1;
        idx = end_idx + 1;
    }
}

#[cfg(test)]
mod tests {
    use crate::model::{
        EpistemicTag, ExecutionPhaseKind, ProcessExitStatus, ProcessNode, SyscallReturn,
        TraceEvent, TraceEventKind,
    };

    use super::fold_execution_phases;

    fn mk_sys(id: u64, name: &str, raw_args: &str) -> TraceEvent {
        TraceEvent {
            id,
            tid: 1,
            pid: Some(1),
            timestamp_ns: i64::try_from(id).unwrap_or(0) * 10,
            duration_ns: Some(5),
            kind: TraceEventKind::Syscall {
                name: name.to_string(),
                raw_args: raw_args.to_string(),
                args: Vec::new(),
                return_value: SyscallReturn::Signed(0),
                fd_annotations: Vec::new(),
            },
            epistemic: EpistemicTag::Observed,
            raw_line_seq: id,
        }
    }

    #[test]
    fn folds_pre_exec_elf_loader_core_work_and_teardown_phases() {
        let events = vec![
            mk_sys(1, "close_range", "3, 4294967295, 0"),
            mk_sys(2, "execve", r#""/bin/ls", ["ls"], 0x0"#),
            mk_sys(3, "openat", r#"AT_FDCWD, "/etc/ld.so.cache", O_RDONLY"#),
            mk_sys(4, "mmap", "NULL, 8192, PROT_READ"),
            mk_sys(5, "getdents64", "3</tmp>, 0x1000, 32768"),
            mk_sys(6, "write", "1, \"a.txt\", 5"),
            mk_sys(7, "exit_group", "0"),
            TraceEvent {
                id: 8,
                tid: 1,
                pid: Some(1),
                timestamp_ns: 80,
                duration_ns: None,
                kind: TraceEventKind::ProcessExit {
                    status: ProcessExitStatus::Exited(0),
                },
                epistemic: EpistemicTag::Observed,
                raw_line_seq: 8,
            },
        ];

        let procs = vec![ProcessNode {
            pid: 1,
            ppid: None,
            executable: Some("/usr/bin/ls".to_string()),
            argv: vec!["ls".to_string()],
            start_ns: 10,
            end_ns: Some(80),
            exit_status: Some(ProcessExitStatus::Exited(0)),
            tids: vec![1],
            epistemic: EpistemicTag::Observed,
        }];

        let phases = fold_execution_phases(&events, &procs);
        assert_eq!(phases.len(), 3);
        assert_eq!(phases[0].kind, ExecutionPhaseKind::SpawnAndElfLoading);
        assert_eq!(phases[0].event_count, 4);
        assert_eq!(phases[1].kind, ExecutionPhaseKind::CoreExecution);
        assert_eq!(phases[1].event_count, 2);
        assert_eq!(phases[2].kind, ExecutionPhaseKind::Teardown);
        assert_eq!(phases[2].event_count, 2);
    }
}
