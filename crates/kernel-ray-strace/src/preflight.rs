use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use kernel_ray_core::{CheckSeverity, PreflightCheck, PreflightReport};

/// Runs host readiness checks for the `strace` observation backend.
#[must_use]
pub fn run_preflight(target_program: Option<&str>) -> PreflightReport {
    let mut checks = vec![check_strace_binary(), check_yama_ptrace_scope()];
    if let Some(program) = target_program {
        checks.push(check_target_executable(program));
    }
    PreflightReport {
        backend: "strace".to_string(),
        checks,
    }
}

/// Resolves an executable name via `PATH` or direct path.
#[must_use]
pub fn resolve_executable(program: &str) -> Option<PathBuf> {
    let path = Path::new(program);
    if path.components().count() > 1 {
        return path.is_file().then(|| path.to_path_buf());
    }
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(program);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn check_strace_binary() -> PreflightCheck {
    match Command::new("strace").arg("--version").output() {
        Ok(output) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let first_line = stdout.lines().next().unwrap_or("strace detected").trim();
            PreflightCheck {
                name: "strace_binary".to_string(),
                severity: CheckSeverity::Ok,
                detail: first_line.to_string(),
            }
        }
        Ok(output) => PreflightCheck {
            name: "strace_binary".to_string(),
            severity: CheckSeverity::Fail,
            detail: format!("`strace --version` exited with {}", output.status),
        },
        Err(err) => PreflightCheck {
            name: "strace_binary".to_string(),
            severity: CheckSeverity::Fail,
            detail: format!("unable to invoke `strace`: {err}"),
        },
    }
}

fn check_yama_ptrace_scope() -> PreflightCheck {
    let path = Path::new("/proc/sys/kernel/yama/ptrace_scope");
    let Ok(raw) = fs::read_to_string(path) else {
        return PreflightCheck {
            name: "yama_ptrace_scope".to_string(),
            severity: CheckSeverity::Ok,
            detail: "Yama ptrace_scope sysctl not present; direct child tracing permitted"
                .to_string(),
        };
    };

    match raw.trim() {
        "0" | "1" => PreflightCheck {
            name: "yama_ptrace_scope".to_string(),
            severity: CheckSeverity::Ok,
            detail: format!(
                "ptrace_scope = {} (child-process tracing allowed)",
                raw.trim()
            ),
        },
        "2" => PreflightCheck {
            name: "yama_ptrace_scope".to_string(),
            severity: CheckSeverity::Warn,
            detail:
                "ptrace_scope = 2 (admin-only); unprivileged tracing may require CAP_SYS_PTRACE"
                    .to_string(),
        },
        "3" => PreflightCheck {
            name: "yama_ptrace_scope".to_string(),
            severity: CheckSeverity::Fail,
            detail: "ptrace_scope = 3; kernel disables all ptrace attachment".to_string(),
        },
        other => PreflightCheck {
            name: "yama_ptrace_scope".to_string(),
            severity: CheckSeverity::Warn,
            detail: format!("unrecognized ptrace_scope value `{other}`"),
        },
    }
}

fn check_target_executable(program: &str) -> PreflightCheck {
    let Some(resolved) = resolve_executable(program) else {
        return PreflightCheck {
            name: "target_executable".to_string(),
            severity: CheckSeverity::Fail,
            detail: format!("executable `{program}` not found on PATH"),
        };
    };

    inspect_mode_bits(&resolved)
}

/// Checks POSIX mode bits on `resolved` for SUID/SGID flags that `ptrace` strips.
#[must_use]
pub fn inspect_mode_bits(resolved: &Path) -> PreflightCheck {
    match fs::metadata(resolved) {
        Ok(meta) => {
            let mode = meta.permissions().mode();
            let has_elevated_mode = (mode & 0o6000) != 0;
            if has_elevated_mode {
                PreflightCheck {
                    name: "target_executable".to_string(),
                    severity: CheckSeverity::Warn,
                    detail: format!(
                        "{} has SUID/SGID bits set; unprivileged ptrace suppresses privilege elevation",
                        resolved.display()
                    ),
                }
            } else {
                PreflightCheck {
                    name: "target_executable".to_string(),
                    severity: CheckSeverity::Ok,
                    detail: format!("resolved executable {}", resolved.display()),
                }
            }
        }
        Err(err) => PreflightCheck {
            name: "target_executable".to_string(),
            severity: CheckSeverity::Fail,
            detail: format!("cannot stat {}: {err}", resolved.display()),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, Permissions};
    use std::os::unix::fs::PermissionsExt;

    use kernel_ray_core::CheckSeverity;

    use super::{inspect_mode_bits, resolve_executable, run_preflight};

    #[test]
    fn resolves_standard_linux_binary_and_checks_strace() {
        assert!(resolve_executable("ls").is_some());
        let report = run_preflight(Some("ls"));
        assert!(!report.has_failures(), "checks: {:?}", report.checks);
    }

    #[test]
    fn detects_suid_warning_on_binary_mode() {
        let dir = tempfile::tempdir().expect("tempdir");
        let bin = dir.path().join("fake_suid");
        fs::write(&bin, b"").expect("write dummy");
        fs::set_permissions(&bin, Permissions::from_mode(0o4755)).expect("chmod suid");

        let check = inspect_mode_bits(&bin);
        assert_eq!(check.severity, CheckSeverity::Warn);
        assert!(check.detail.contains("SUID/SGID"));
    }
}
