use std::path::PathBuf;

use kernel_ray_core::correlator::correlate_session;
use kernel_ray_core::model::{CommandSummary, EpistemicTag, ExecutionPhaseKind, SessionMetadata};
use kernel_ray_core::ObservationBundle;
use kernel_ray_strace::parser::parse_trace_directory;

fn fixture_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name)
}

fn load_and_correlate_fixture(
    name: &str,
    program: &str,
) -> kernel_ray_core::correlator::CorrelatedSession {
    let dir = fixture_dir(name);
    let parsed = parse_trace_directory(&dir, "t").expect("parse fixture directory");
    assert!(
        parsed.warnings.is_empty(),
        "fixture `{name}` emitted parse warnings: {:?}",
        parsed.warnings
    );
    assert!(
        !parsed.events.is_empty(),
        "fixture `{name}` had zero events"
    );

    let bundle = ObservationBundle {
        metadata: SessionMetadata {
            session_id: format!("fixture-{name}"),
            backend: "strace".to_string(),
            command: CommandSummary {
                program: program.to_string(),
                args: vec![],
                cwd: "/home/demo".to_string(),
                exit_code: Some(0),
                terminating_signal: None,
                started_at_ns: parsed.events.first().map_or(0, |e| e.timestamp_ns),
                ended_at_ns: parsed.events.last().map(|e| e.timestamp_ns),
                stdout: vec![],
                stderr: vec![],
            },
            warnings: parsed.warnings,
            truncated: false,
        },
        raw_lines: parsed.raw_lines,
        events: parsed.events,
    };

    correlate_session(bundle)
}

#[test]
fn parses_and_correlates_ls_fixture() {
    let session = load_and_correlate_fixture("ls_tmp", "ls");
    assert_eq!(session.processes.len(), 1);
    assert!(session.processes[0]
        .executable
        .as_deref()
        .is_some_and(|e| e.ends_with("/ls")));
    assert!(session
        .phases
        .iter()
        .any(|p| p.kind == ExecutionPhaseKind::CoreExecution));
    assert!(session
        .bundle
        .events
        .iter()
        .all(|e| e.epistemic == EpistemicTag::Observed));
}

#[test]
fn parses_and_correlates_grep_fixture() {
    let session = load_and_correlate_fixture("grep_search", "grep");
    assert_eq!(session.processes.len(), 1);
    assert!(session.nodes.iter().any(|n| n.label.contains("os-release")));
}

#[test]
fn parses_and_correlates_multiprocess_python_fixture() {
    let session = load_and_correlate_fixture("python_subprocess", "python3");
    assert!(
        session.processes.len() >= 2,
        "expected parent python3 + child true, got {:?}",
        session.processes
    );
    assert!(session.processes.iter().any(|p| p.ppid.is_some()));
}
