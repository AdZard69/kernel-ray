use std::io::Write;

use serde::Serialize;

use crate::correlator::CorrelatedSession;
use crate::model::{SyscallReturn, TraceEventKind};
use crate::Result;

#[derive(Serialize)]
struct ChromeTraceDocument<'a> {
    #[serde(rename = "traceEvents")]
    trace_events: Vec<ChromeTraceEvent<'a>>,
    #[serde(rename = "displayTimeUnit")]
    display_time_unit: &'static str,
}

#[derive(Serialize)]
struct ChromeTraceEvent<'a> {
    name: &'a str,
    cat: &'a str,
    ph: &'static str,
    ts: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    dur: Option<f64>,
    pid: u32,
    tid: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    args: Option<serde_json::Value>,
}

/// Exports a [`CorrelatedSession`] into Chrome Trace Event / Perfetto JSON format.
///
/// Timestamps are written relative to session start in microseconds (`ts` / `dur`).
///
/// # Errors
/// Returns [`crate::CoreError::Json`] or [`crate::CoreError::Io`] on write failure.
pub fn write_perfetto_json<W: Write>(session: &CorrelatedSession, writer: W) -> Result<()> {
    let mut trace_events = Vec::new();
    let base_ns = session
        .bundle
        .events
        .first()
        .map_or(session.bundle.metadata.command.started_at_ns, |e| {
            e.timestamp_ns
        });

    for proc_node in &session.processes {
        let label = proc_node.executable.as_deref().unwrap_or("process");
        trace_events.push(ChromeTraceEvent {
            name: "process_name",
            cat: "__metadata",
            ph: "M",
            ts: 0.0,
            dur: None,
            pid: proc_node.pid,
            tid: proc_node.pid,
            args: Some(serde_json::json!({ "name": label })),
        });
    }

    for event in &session.bundle.events {
        let pid = event.pid.unwrap_or(event.tid);
        let rel_us = nanos_to_micros(event.timestamp_ns - base_ns);
        match &event.kind {
            TraceEventKind::Syscall {
                name,
                raw_args,
                return_value,
                ..
            } => {
                let dur_us = event
                    .duration_ns
                    .map(|d| nanos_to_micros(i64::try_from(d).unwrap_or(i64::MAX)))
                    .or(Some(1.0));
                trace_events.push(ChromeTraceEvent {
                    name,
                    cat: if return_value.is_error() {
                        "syscall,error"
                    } else {
                        "syscall"
                    },
                    ph: "X",
                    ts: rel_us,
                    dur: dur_us,
                    pid,
                    tid: event.tid,
                    args: Some(serde_json::json!({
                        "raw_args": raw_args,
                        "return": format_ret_brief(return_value),
                        "epistemic": event.epistemic.as_str(),
                    })),
                });
            }
            TraceEventKind::Signal { signal, detail } => {
                trace_events.push(ChromeTraceEvent {
                    name: signal,
                    cat: "signal",
                    ph: "i",
                    ts: rel_us,
                    dur: None,
                    pid,
                    tid: event.tid,
                    args: Some(serde_json::json!({ "detail": detail })),
                });
            }
            TraceEventKind::ProcessExit { status } => {
                trace_events.push(ChromeTraceEvent {
                    name: "process_exit",
                    cat: "lifecycle",
                    ph: "i",
                    ts: rel_us,
                    dur: None,
                    pid,
                    tid: event.tid,
                    args: Some(serde_json::json!({ "status": status })),
                });
            }
            TraceEventKind::Unparsed { .. } => {}
        }
    }

    let doc = ChromeTraceDocument {
        trace_events,
        display_time_unit: "ms",
    };
    serde_json::to_writer_pretty(writer, &doc)?;
    Ok(())
}

#[allow(clippy::cast_precision_loss)]
fn nanos_to_micros(ns: i64) -> f64 {
    (ns.max(0) as f64) / 1_000.0
}

fn format_ret_brief(ret: &SyscallReturn) -> String {
    match ret {
        SyscallReturn::Signed(v) => v.to_string(),
        SyscallReturn::Address(a) => format!("0x{a:x}"),
        SyscallReturn::Fd(ann) => format!("{}<{}>", ann.fd.unwrap_or(-1), ann.target),
        SyscallReturn::Error { errno, message, .. } => format!("-1 {errno} ({message})"),
        SyscallReturn::Unfinished => "unfinished".to_string(),
        SyscallReturn::Detached => "detached".to_string(),
        SyscallReturn::Other(text) => text.clone(),
    }
}

#[cfg(test)]
mod tests {
    use crate::correlator::correlate_session;
    use crate::model::{
        CommandSummary, EpistemicTag, SessionMetadata, SyscallReturn, TraceEvent, TraceEventKind,
    };
    use crate::ObservationBundle;

    use super::write_perfetto_json;

    #[test]
    fn emits_valid_perfetto_chrome_trace_json() {
        let bundle = ObservationBundle {
            metadata: SessionMetadata {
                session_id: "perf-1".to_string(),
                backend: "strace".to_string(),
                command: CommandSummary {
                    program: "true".to_string(),
                    args: vec![],
                    cwd: "/".to_string(),
                    exit_code: Some(0),
                    terminating_signal: None,
                    started_at_ns: 1_000_000,
                    ended_at_ns: Some(2_000_000),
                    stdout: vec![],
                    stderr: vec![],
                },
                warnings: vec![],
                truncated: false,
            },
            raw_lines: vec![],
            events: vec![TraceEvent {
                id: 1,
                tid: 7,
                pid: None,
                timestamp_ns: 1_000_000,
                duration_ns: Some(50_000),
                kind: TraceEventKind::Syscall {
                    name: "execve".to_string(),
                    raw_args: r#""/bin/true", ["true"], 0x0"#.to_string(),
                    args: vec![],
                    return_value: SyscallReturn::Signed(0),
                    fd_annotations: vec![],
                },
                epistemic: EpistemicTag::Observed,
                raw_line_seq: 1,
            }],
        };

        let correlated = correlate_session(bundle);
        let mut buf = Vec::new();
        write_perfetto_json(&correlated, &mut buf).expect("write perfetto json");

        let parsed: serde_json::Value = serde_json::from_slice(&buf).expect("valid json");
        assert!(parsed["traceEvents"]
            .as_array()
            .is_some_and(|a| a.len() == 2));
        assert_eq!(parsed["traceEvents"][1]["name"], "execve");
        assert_eq!(parsed["traceEvents"][1]["dur"], 50.0);
    }
}
