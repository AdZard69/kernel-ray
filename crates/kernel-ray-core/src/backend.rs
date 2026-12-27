use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::{RawTraceLine, SessionMetadata, TraceEvent};
use crate::Result;

/// Parameters passed to an observation backend when launching a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservationRequest {
    pub program: String,
    pub args: Vec<String>,
    pub working_dir: Option<PathBuf>,
    pub string_limit: usize,
}

impl ObservationRequest {
    /// Creates an observation request using default capture settings.
    #[must_use]
    pub fn new(program: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            program: program.into(),
            args,
            working_dir: None,
            string_limit: 128,
        }
    }
}

/// Complete output captured from a single observation run prior to correlation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservationBundle {
    pub metadata: SessionMetadata,
    pub raw_lines: Vec<RawTraceLine>,
    pub events: Vec<TraceEvent>,
}

/// Status of an individual host readiness check performed by a backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckSeverity {
    Ok,
    Warn,
    Fail,
}

/// Single diagnostic line returned by `TraceBackend::preflight`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreflightCheck {
    pub name: String,
    pub severity: CheckSeverity,
    pub detail: String,
}

/// Host readiness summary for a tracing backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreflightReport {
    pub backend: String,
    pub checks: Vec<PreflightCheck>,
}

impl PreflightReport {
    /// Returns `true` when any check failed hard.
    #[must_use]
    pub fn has_failures(&self) -> bool {
        self.checks
            .iter()
            .any(|check| check.severity == CheckSeverity::Fail)
    }
}

/// Abstraction over replaceable Linux tracing mechanisms (`strace`, future `eBPF`, etc.).
pub trait TraceBackend {
    fn name(&self) -> &'static str;

    fn preflight(&self, target_program: Option<&str>) -> PreflightReport;

    /// Executes the requested command under tracing and emits normalized events.
    ///
    /// # Errors
    /// Returns an error if the target cannot be launched or trace collection fails.
    fn observe(&self, request: &ObservationRequest) -> Result<ObservationBundle>;
}

#[cfg(test)]
mod tests {
    use super::{CheckSeverity, ObservationRequest, PreflightCheck, PreflightReport};

    #[test]
    fn observation_request_defaults_and_preflight_failure_detection() {
        let req = ObservationRequest::new("ls", vec!["-la".to_string()]);
        assert_eq!(req.string_limit, 128);

        let report = PreflightReport {
            backend: "strace".to_string(),
            checks: vec![PreflightCheck {
                name: "strace_binary".to_string(),
                severity: CheckSeverity::Fail,
                detail: "missing".to_string(),
            }],
        };
        assert!(report.has_failures());
    }
}
