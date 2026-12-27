use serde::{Deserialize, Serialize};

use crate::correlator::CorrelatedSession;
use crate::model::{EpistemicTag, ExecutionPhaseKind};

/// High-level Linux kernel subsystem associated with a syscall as educational context.
///
/// Attribution indicates the architectural kernel area documented for a syscall rather
/// than direct proof that a specific internal kernel function ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KernelSubsystem {
    ProcessAndScheduler,
    VfsAndFilesystem,
    VirtualMemory,
    IpcAndSignals,
    Networking,
    EventLoopAndTime,
    SystemAndSecurity,
}

impl KernelSubsystem {
    /// Human-readable display label for terminal and UI chips.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ProcessAndScheduler => "Process / Scheduler",
            Self::VfsAndFilesystem => "VFS / Filesystem",
            Self::VirtualMemory => "Memory / Virtual Memory",
            Self::IpcAndSignals => "IPC / Pipes & Signals",
            Self::Networking => "Networking / Sockets",
            Self::EventLoopAndTime => "Event Loop / Time",
            Self::SystemAndSecurity => "System / Credentials",
        }
    }
}

/// Contextual educational explanation for a single Linux system call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyscallExplanation {
    pub syscall: String,
    pub subsystem: KernelSubsystem,
    pub summary: String,
    pub man_url: String,
    pub epistemic: EpistemicTag,
}

struct Entry {
    name: &'static str,
    subsystem: KernelSubsystem,
    summary: &'static str,
    man_page: &'static str,
}

const SYSCALL_KB: &[Entry] = &[
    Entry {
        name: "execve",
        subsystem: KernelSubsystem::ProcessAndScheduler,
        summary: "Replaces the current process image with a new ELF binary or script interpreter.",
        man_page: "execve.2",
    },
    Entry {
        name: "execveat",
        subsystem: KernelSubsystem::ProcessAndScheduler,
        summary: "Executes a program relative to an open directory file descriptor.",
        man_page: "execveat.2",
    },
    Entry {
        name: "clone",
        subsystem: KernelSubsystem::ProcessAndScheduler,
        summary: "Creates a new child process or OS thread depending on CLONE_* flags.",
        man_page: "clone.2",
    },
    Entry {
        name: "clone3",
        subsystem: KernelSubsystem::ProcessAndScheduler,
        summary: "Modern extensible process/thread creation syscall used by glibc.",
        man_page: "clone.2",
    },
    Entry {
        name: "fork",
        subsystem: KernelSubsystem::ProcessAndScheduler,
        summary: "Duplicates the calling process with copy-on-write memory.",
        man_page: "fork.2",
    },
    Entry {
        name: "vfork",
        subsystem: KernelSubsystem::ProcessAndScheduler,
        summary: "Spawns a child process sharing address space briefly until execve or _exit.",
        man_page: "vfork.2",
    },
    Entry {
        name: "wait4",
        subsystem: KernelSubsystem::ProcessAndScheduler,
        summary: "Suspends the parent until a child process changes state or exits.",
        man_page: "wait4.2",
    },
    Entry {
        name: "exit_group",
        subsystem: KernelSubsystem::ProcessAndScheduler,
        summary: "Terminates all threads in the calling process with an exit code.",
        man_page: "exit_group.2",
    },
    Entry {
        name: "getpid",
        subsystem: KernelSubsystem::ProcessAndScheduler,
        summary: "Returns the process ID (TGID) of the caller.",
        man_page: "getpid.2",
    },
    Entry {
        name: "gettid",
        subsystem: KernelSubsystem::ProcessAndScheduler,
        summary: "Returns the kernel thread ID (TID) of the calling thread.",
        man_page: "gettid.2",
    },
    Entry {
        name: "openat",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Opens or creates a file/directory relative to a directory file descriptor.",
        man_page: "openat.2",
    },
    Entry {
        name: "open",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Opens a file path and returns a new file descriptor.",
        man_page: "open.2",
    },
    Entry {
        name: "read",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Reads bytes from an open file descriptor into a userspace buffer.",
        man_page: "read.2",
    },
    Entry {
        name: "pread64",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Reads bytes from a file descriptor at a given offset without moving its cursor.",
        man_page: "pread.2",
    },
    Entry {
        name: "write",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Writes bytes from a userspace buffer to a file descriptor, pipe, or terminal.",
        man_page: "write.2",
    },
    Entry {
        name: "close",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary:
            "Closes an open file descriptor so the kernel can release the underlying resource.",
        man_page: "close.2",
    },
    Entry {
        name: "getdents64",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Reads directory entries (filenames, inode types) from an open directory FD.",
        man_page: "getdents.2",
    },
    Entry {
        name: "fstat",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Queries file metadata (size, permissions, timestamps) by file descriptor.",
        man_page: "stat.2",
    },
    Entry {
        name: "newfstatat",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Queries file metadata relative to a directory FD without following if specified.",
        man_page: "stat.2",
    },
    Entry {
        name: "statx",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Extended file metadata query returning size, mode, and birth/change timestamps.",
        man_page: "statx.2",
    },
    Entry {
        name: "access",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Checks whether the process has permission to read, write, or execute a path.",
        man_page: "access.2",
    },
    Entry {
        name: "readlink",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Reads the target path stored inside a symbolic link.",
        man_page: "readlink.2",
    },
    Entry {
        name: "lgetxattr",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Reads an extended attribute (e.g., SELinux label or capabilities) on a path.",
        man_page: "getxattr.2",
    },
    Entry {
        name: "llistxattr",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Lists extended attribute names attached to a path or symlink.",
        man_page: "listxattr.2",
    },
    Entry {
        name: "dup2",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary:
            "Duplicates an open descriptor onto a target FD number (commonly redirecting stdio).",
        man_page: "dup.2",
    },
    Entry {
        name: "fcntl",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Manipulates file descriptor flags, locks, or duplicates an FD.",
        man_page: "fcntl.2",
    },
    Entry {
        name: "ioctl",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Performs device- or driver-specific control operations (such as terminal width).",
        man_page: "ioctl.2",
    },
    Entry {
        name: "mmap",
        subsystem: KernelSubsystem::VirtualMemory,
        summary:
            "Maps files (like shared libraries) or anonymous memory into virtual address space.",
        man_page: "mmap.2",
    },
    Entry {
        name: "mprotect",
        subsystem: KernelSubsystem::VirtualMemory,
        summary: "Updates read/write/execute memory page protections (e.g., RELRO hardening).",
        man_page: "mprotect.2",
    },
    Entry {
        name: "munmap",
        subsystem: KernelSubsystem::VirtualMemory,
        summary: "Unmaps a virtual memory region previously allocated with mmap.",
        man_page: "mmap.2",
    },
    Entry {
        name: "brk",
        subsystem: KernelSubsystem::VirtualMemory,
        summary: "Adjusts the process heap break boundary used by allocators for small blocks.",
        man_page: "brk.2",
    },
    Entry {
        name: "pipe2",
        subsystem: KernelSubsystem::IpcAndSignals,
        summary: "Creates a unidirectional kernel pipe pair for inter-process communication.",
        man_page: "pipe.2",
    },
    Entry {
        name: "rt_sigaction",
        subsystem: KernelSubsystem::IpcAndSignals,
        summary: "Installs or inspects a signal handler for asynchronous kernel signals.",
        man_page: "rt_sigaction.2",
    },
    Entry {
        name: "rt_sigprocmask",
        subsystem: KernelSubsystem::IpcAndSignals,
        summary: "Blocks or unblocks delivery of specified signals on the current thread.",
        man_page: "rt_sigprocmask.2",
    },
    Entry {
        name: "futex",
        subsystem: KernelSubsystem::IpcAndSignals,
        summary: "Fast userspace mutex wait/wake primitive backing threads and locks.",
        man_page: "futex.2",
    },
    Entry {
        name: "socket",
        subsystem: KernelSubsystem::Networking,
        summary: "Creates a network or Unix-domain communication socket endpoint.",
        man_page: "socket.2",
    },
    Entry {
        name: "connect",
        subsystem: KernelSubsystem::Networking,
        summary: "Initiates a connection on a socket to a remote host or local daemon socket.",
        man_page: "connect.2",
    },
    Entry {
        name: "sendto",
        subsystem: KernelSubsystem::Networking,
        summary: "Transmits bytes over a socket to a connected peer or target address.",
        man_page: "send.2",
    },
    Entry {
        name: "recvfrom",
        subsystem: KernelSubsystem::Networking,
        summary: "Receives bytes from a network or Unix socket.",
        man_page: "recv.2",
    },
    Entry {
        name: "epoll_ctl",
        subsystem: KernelSubsystem::EventLoopAndTime,
        summary: "Adds, modifies, or removes monitored file descriptors on an epoll instance.",
        man_page: "epoll_ctl.2",
    },
    Entry {
        name: "epoll_pwait2",
        subsystem: KernelSubsystem::EventLoopAndTime,
        summary: "Waits for I/O readiness across monitored descriptors with nanosecond timeout.",
        man_page: "epoll_wait.2",
    },
    Entry {
        name: "arch_prctl",
        subsystem: KernelSubsystem::SystemAndSecurity,
        summary:
            "Configures architecture-specific thread registers (e.g., x86_64 FS thread-local base).",
        man_page: "arch_prctl.2",
    },
    Entry {
        name: "getrandom",
        subsystem: KernelSubsystem::SystemAndSecurity,
        summary: "Reads cryptographic random bytes from the kernel CSPRNG.",
        man_page: "getrandom.2",
    },
    Entry {
        name: "set_tid_address",
        subsystem: KernelSubsystem::ProcessAndScheduler,
        summary: "Registers a clear-on-exit address used by libc thread cleanup.",
        man_page: "set_tid_address.2",
    },
    Entry {
        name: "rseq",
        subsystem: KernelSubsystem::ProcessAndScheduler,
        summary: "Registers a restartable sequence area for lock-free per-CPU optimizations.",
        man_page: "rseq.2",
    },
    Entry {
        name: "close_range",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Closes a range of open file descriptors in one syscall (commonly before execve).",
        man_page: "close_range.2",
    },
    Entry {
        name: "lseek",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary: "Repositions the read/write file offset of an open file descriptor.",
        man_page: "lseek.2",
    },
    Entry {
        name: "epoll_create1",
        subsystem: KernelSubsystem::EventLoopAndTime,
        summary: "Creates an epoll I/O event notification instance and returns its FD.",
        man_page: "epoll_create.2",
    },
    Entry {
        name: "prlimit64",
        subsystem: KernelSubsystem::ProcessAndScheduler,
        summary: "Queries or updates process resource limits (stack size, open files, memory).",
        man_page: "prlimit.2",
    },
    Entry {
        name: "set_robust_list",
        subsystem: KernelSubsystem::ProcessAndScheduler,
        summary: "Registers a robust futex list so the kernel can clean up locks on thread crash.",
        man_page: "set_robust_list.2",
    },
    Entry {
        name: "getuid",
        subsystem: KernelSubsystem::SystemAndSecurity,
        summary: "Returns the real user ID (UID) of the calling process.",
        man_page: "getuid.2",
    },
    Entry {
        name: "geteuid",
        subsystem: KernelSubsystem::SystemAndSecurity,
        summary: "Returns the effective user ID (EUID) used for permission checks.",
        man_page: "geteuid.2",
    },
    Entry {
        name: "uname",
        subsystem: KernelSubsystem::SystemAndSecurity,
        summary: "Retrieves kernel version, architecture, and host operating system metadata.",
        man_page: "uname.2",
    },
    Entry {
        name: "statfs",
        subsystem: KernelSubsystem::VfsAndFilesystem,
        summary:
            "Queries mounted filesystem statistics (block size, free blocks, filesystem type).",
        man_page: "statfs.2",
    },
    Entry {
        name: "clock_gettime",
        subsystem: KernelSubsystem::EventLoopAndTime,
        summary: "Reads high-resolution wall-clock or monotonic time from the kernel.",
        man_page: "clock_gettime.2",
    },
];

/// Looks up educational explanation metadata for a Linux system call name.
#[must_use]
pub fn explain_syscall(name: &str) -> SyscallExplanation {
    if let Some(entry) = SYSCALL_KB.iter().find(|item| item.name == name) {
        SyscallExplanation {
            syscall: entry.name.to_string(),
            subsystem: entry.subsystem,
            summary: entry.summary.to_string(),
            man_url: format!(
                "https://man7.org/linux/man-pages/man2/{}.html",
                entry.man_page
            ),
            epistemic: EpistemicTag::Explained,
        }
    } else {
        SyscallExplanation {
            syscall: name.to_string(),
            subsystem: KernelSubsystem::SystemAndSecurity,
            summary: "Transitions from userspace into kernel mode via syscall to request a kernel service.".to_string(),
            man_url: format!("https://man7.org/linux/man-pages/man2/{name}.2.html"),
            epistemic: EpistemicTag::Explained,
        }
    }
}

/// Explains what a folded execution phase represents for learners.
#[must_use]
pub fn explain_phase(kind: ExecutionPhaseKind, event_count: usize) -> String {
    match kind {
        ExecutionPhaseKind::SpawnAndElfLoading => format!(
            "{event_count} syscalls during dynamic linker startup: kernel loaded the ELF binary via execve, then ld-linux resolved shared libraries and mapped virtual memory before main()."
        ),
        ExecutionPhaseKind::RuntimeInit => format!(
            "{event_count} syscalls initializing the language runtime (signal masks, interpreter paths, or standard library imports)."
        ),
        ExecutionPhaseKind::CoreExecution => format!(
            "{event_count} syscalls performing the command's primary work (filesystem traversal, I/O, IPC, or subprocess orchestration)."
        ),
        ExecutionPhaseKind::Teardown => format!(
            "{event_count} syscalls flushing/closing descriptors and exiting cleanly."
        ),
    }
}

/// Builds a concise, provenance-tagged narrative walkthrough of a [`CorrelatedSession`].
#[must_use]
pub fn build_session_narrative(session: &CorrelatedSession) -> Vec<(EpistemicTag, String)> {
    let mut lines = Vec::new();
    let proc_count = session.processes.len();
    let cmd = &session.bundle.metadata.command;
    lines.push((
        EpistemicTag::Observed,
        format!(
            "Launched `{}` ({} events captured across {} process{}).",
            cmd.program,
            session.bundle.events.len(),
            proc_count,
            if proc_count == 1 { "" } else { "es" }
        ),
    ));

    let startup_count: usize = session
        .phases
        .iter()
        .filter(|p| p.kind == ExecutionPhaseKind::SpawnAndElfLoading)
        .map(|p| p.event_count)
        .sum();
    if startup_count > 0 {
        lines.push((
            EpistemicTag::Explained,
            explain_phase(ExecutionPhaseKind::SpawnAndElfLoading, startup_count),
        ));
    }

    let core_count: usize = session
        .phases
        .iter()
        .filter(|p| p.kind == ExecutionPhaseKind::CoreExecution)
        .map(|p| p.event_count)
        .sum();
    if core_count > 0 {
        lines.push((
            EpistemicTag::Explained,
            explain_phase(ExecutionPhaseKind::CoreExecution, core_count),
        ));
    }

    lines
}

#[cfg(test)]
mod tests {
    use super::{explain_syscall, KernelSubsystem};
    use crate::model::EpistemicTag;

    #[test]
    fn resolves_known_and_fallback_syscalls_with_explained_tag() {
        let open = explain_syscall("openat");
        assert_eq!(open.subsystem, KernelSubsystem::VfsAndFilesystem);
        assert_eq!(open.epistemic, EpistemicTag::Explained);
        assert!(open.man_url.contains("openat.2.html"));

        let fallback = explain_syscall("custom_syscall_xyz");
        assert_eq!(fallback.epistemic, EpistemicTag::Explained);
    }
}
