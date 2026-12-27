use std::io::Read;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use kernel_ray_core::model::{CommandSummary, SessionMetadata};
use kernel_ray_core::{
    CheckSeverity, CoreError, ObservationBundle, ObservationRequest, PreflightReport, Result,
    TraceBackend,
};

use crate::parser::parse_trace_directory;
use crate::preflight::run_preflight;

static SESSION_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Observation backend backed by `strace -ff -ttt -T -yy`.
#[derive(Debug, Default, Clone, Copy)]
pub struct StraceBackend;

impl StraceBackend {
    /// Creates a new [`StraceBackend`] instance.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl TraceBackend for StraceBackend {
    fn name(&self) -> &'static str {
        "strace"
    }

    fn preflight(&self, target_program: Option<&str>) -> PreflightReport {
        run_preflight(target_program)
    }

    fn observe(&self, request: &ObservationRequest) -> Result<ObservationBundle> {
        let report = self.preflight(Some(&request.program));
        if report.has_failures() {
            let failures: Vec<String> = report
                .checks
                .into_iter()
                .filter(|c| c.severity == CheckSeverity::Fail)
                .map(|c| format!("{}: {}", c.name, c.detail))
                .collect();
            return Err(CoreError::Backend(failures.join("; ")));
        }

        let trace_dir = tempfile::tempdir()?;
        let trace_prefix = trace_dir.path().join("t");
        let cwd = match &request.working_dir {
            Some(dir) => dir.clone(),
            None => std::env::current_dir()?,
        };

        let mut cmd = Command::new("strace");
        cmd.args([
            "-ff",
            "-ttt",
            "-T",
            "-yy",
            "-s",
            &request.string_limit.to_string(),
        ])
        .arg("-o")
        .arg(&trace_prefix)
        .arg("--")
        .arg(&request.program)
        .args(&request.args)
        .current_dir(&cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);

        let started_at_ns = unix_now_ns();
        let mut child = cmd
            .spawn()
            .map_err(|err| CoreError::Backend(format!("failed to spawn strace: {err}")))?;

        let mut child_stdout = child
            .stdout
            .take()
            .ok_or_else(|| CoreError::Backend("missing piped stdout handle".to_string()))?;
        let mut child_stderr = child
            .stderr
            .take()
            .ok_or_else(|| CoreError::Backend("missing piped stderr handle".to_string()))?;

        let (stdout, stderr) = thread::scope(|scope| {
            let out_handle = scope.spawn(move || {
                let mut buf = Vec::new();
                child_stdout.read_to_end(&mut buf)?;
                Ok::<Vec<u8>, std::io::Error>(buf)
            });
            let err_handle = scope.spawn(move || {
                let mut buf = Vec::new();
                child_stderr.read_to_end(&mut buf)?;
                Ok::<Vec<u8>, std::io::Error>(buf)
            });

            let out_res = out_handle
                .join()
                .map_err(|_| CoreError::Backend("stdout reader thread panicked".to_string()))?;
            let err_res = err_handle
                .join()
                .map_err(|_| CoreError::Backend("stderr reader thread panicked".to_string()))?;
            Ok::<(Vec<u8>, Vec<u8>), CoreError>((out_res?, err_res?))
        })?;

        let status = child.wait()?;
        let ended_at_ns = unix_now_ns();

        let parsed = parse_trace_directory(trace_dir.path(), "t")?;
        if parsed.events.is_empty() {
            let err_text = String::from_utf8_lossy(&stderr);
            return Err(CoreError::Backend(format!(
                "strace captured zero trace events (status={status}): {}",
                err_text.trim()
            )));
        }

        let terminating_signal = status.signal().map(|sig| format!("SIG{sig}"));
        let session_id = next_session_id(started_at_ns);

        Ok(ObservationBundle {
            metadata: SessionMetadata {
                session_id,
                backend: self.name().to_string(),
                command: CommandSummary {
                    program: request.program.clone(),
                    args: request.args.clone(),
                    cwd: cwd.display().to_string(),
                    exit_code: status.code(),
                    terminating_signal,
                    started_at_ns,
                    ended_at_ns: Some(ended_at_ns),
                    stdout,
                    stderr,
                },
                warnings: parsed.warnings,
                truncated: false,
            },
            raw_lines: parsed.raw_lines,
            events: parsed.events,
        })
    }
}

fn unix_now_ns() -> i64 {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(dur.as_nanos()).unwrap_or(i64::MAX)
}

fn next_session_id(ts_ns: i64) -> String {
    let seq = SESSION_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("kray-{ts_ns}-{seq}")
}

#[cfg(test)]
mod tests {
    use kernel_ray_core::{ObservationRequest, TraceBackend};

    use super::StraceBackend;

    #[test]
    fn observes_ls_with_isolated_stdout_and_zero_parse_warnings() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("alpha.txt"), b"hello").expect("write test file");

        let backend = StraceBackend::new();
        let mut req = ObservationRequest::new("ls", vec!["-la".to_string()]);
        req.working_dir = Some(dir.path().to_path_buf());

        let bundle = backend.observe(&req).expect("observe ls -la");
        assert_eq!(bundle.metadata.command.exit_code, Some(0));
        assert!(
            bundle.metadata.warnings.is_empty(),
            "unexpected parse warnings: {:?}",
            bundle.metadata.warnings
        );
        assert!(!bundle.events.is_empty());

        let stdout_text = String::from_utf8_lossy(&bundle.metadata.command.stdout);
        assert!(stdout_text.contains("alpha.txt"));
        assert!(!stdout_text.contains("execve("));
    }

    #[test]
    fn fails_cleanly_for_missing_executable() {
        let backend = StraceBackend::new();
        let req = ObservationRequest::new("definitely_nonexistent_kray_cmd_999", vec![]);
        let err = backend.observe(&req).expect_err("must reject missing cmd");
        assert!(err.to_string().contains("not found"));
    }
}
