use serde::{Deserialize, Serialize};

/// Semantic category of an observed or tracked file descriptor target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FdTargetKind {
    File,
    Directory,
    Pipe,
    Socket,
    Device,
    AnonInode,
    StandardStream,
    Unknown,
}

impl FdTargetKind {
    /// Classifies an `-yy` annotation target string (e.g., `/etc/passwd`, `pipe:[123]`, `TCP:[...]`).
    #[must_use]
    pub fn classify(target: &str) -> Self {
        if target.starts_with("pipe:[") {
            Self::Pipe
        } else if target.starts_with("socket:[")
            || target.starts_with("TCP:[")
            || target.starts_with("UDP:[")
            || target.starts_with("UNIX:[")
            || target.starts_with("NETLINK:[")
        {
            Self::Socket
        } else if target.starts_with("anon_inode:") {
            Self::AnonInode
        } else if target.starts_with("/dev/pts/")
            || target.starts_with("/dev/tty")
            || target == "/dev/null"
            || target.starts_with("/dev/")
        {
            Self::Device
        } else if target.starts_with('/') {
            Self::File
        } else {
            Self::Unknown
        }
    }
}

/// Structured representation of a file descriptor annotation (such as `strace -yy` output).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FdAnnotation {
    /// Numeric FD when present (e.g., `3` in `3</etc/ld.so.cache>`).
    pub fd: Option<i32>,
    /// Symbolic FD name when non-numeric (e.g., `AT_FDCWD`).
    pub symbolic: Option<String>,
    /// Annotated target resource inside `<...>`.
    pub target: String,
    /// Broad classification inferred from the target string.
    pub kind: FdTargetKind,
}

impl FdAnnotation {
    /// Builds an `FdAnnotation` for a numeric descriptor.
    #[must_use]
    pub fn numeric(fd: i32, target: impl Into<String>) -> Self {
        let target = target.into();
        let kind = FdTargetKind::classify(&target);
        Self {
            fd: Some(fd),
            symbolic: None,
            target,
            kind,
        }
    }

    /// Builds an `FdAnnotation` for a symbolic descriptor like `AT_FDCWD`.
    #[must_use]
    pub fn symbolic(name: impl Into<String>, target: impl Into<String>) -> Self {
        let target = target.into();
        let name = name.into();
        let kind = if name == "AT_FDCWD" {
            FdTargetKind::Directory
        } else {
            FdTargetKind::classify(&target)
        };
        Self {
            fd: None,
            symbolic: Some(name),
            target,
            kind,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FdAnnotation, FdTargetKind};

    #[test]
    fn classifies_strace_yy_targets() {
        assert_eq!(FdTargetKind::classify("pipe:[44210]"), FdTargetKind::Pipe);
        assert_eq!(
            FdTargetKind::classify("TCP:[127.0.0.1:8080]"),
            FdTargetKind::Socket
        );
        assert_eq!(
            FdTargetKind::classify("anon_inode:[eventpoll]"),
            FdTargetKind::AnonInode
        );
        assert_eq!(FdTargetKind::classify("/dev/null"), FdTargetKind::Device);
        assert_eq!(FdTargetKind::classify("/etc/passwd"), FdTargetKind::File);

        let cwd = FdAnnotation::symbolic("AT_FDCWD", "/home/demo");
        assert_eq!(cwd.kind, FdTargetKind::Directory);
        assert_eq!(cwd.fd, None);
    }
}
