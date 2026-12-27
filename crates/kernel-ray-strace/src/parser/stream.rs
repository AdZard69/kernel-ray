use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use kernel_ray_core::model::{
    EpistemicTag, ParseStatus, ParseWarning, RawTraceLine, SyscallReturn, TraceEvent,
    TraceEventKind,
};
use kernel_ray_core::Result;

use super::line::{parse_trace_line, split_top_level_args, ParsedLine};
use super::primitives::extract_fd_annotations;

/// Result of streaming and parsing a directory of `strace -ff` trace files.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ParsedTraceStream {
    pub raw_lines: Vec<RawTraceLine>,
    pub events: Vec<TraceEvent>,
    pub warnings: Vec<ParseWarning>,
}

struct PendingUnfinished {
    name: String,
    timestamp_ns: i64,
    raw_args: String,
    raw_line_seq: u64,
}

struct TidParseState<'a> {
    tid: u32,
    pending_stack: Vec<PendingUnfinished>,
    last_ts_ns: i64,
    out: &'a mut ParsedTraceStream,
}

/// Discovers `<prefix>.<tid>` trace files in `dir` and streams them into normalized events.
///
/// # Errors
/// Returns [`kernel_ray_core::CoreError::Io`] if directory traversal or file reads fail.
pub fn parse_trace_directory(dir: &Path, prefix: &str) -> Result<ParsedTraceStream> {
    let mut files = discover_tid_files(dir, prefix)?;
    files.sort_by_key(|(tid, _)| *tid);

    let mut out = ParsedTraceStream::default();
    let mut next_seq: u64 = 1;

    for (tid, path) in files {
        parse_tid_file(tid, &path, &mut next_seq, &mut out)?;
    }

    out.events
        .sort_by_key(|ev| (ev.timestamp_ns, ev.raw_line_seq));
    for (idx, event) in out.events.iter_mut().enumerate() {
        event.id = u64::try_from(idx + 1).unwrap_or(u64::MAX);
    }

    Ok(out)
}

fn discover_tid_files(dir: &Path, prefix: &str) -> Result<Vec<(u32, PathBuf)>> {
    let expected_prefix = format!("{prefix}.");
    let mut discovered = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if let Some(tid_str) = name.strip_prefix(&expected_prefix) {
            if let Ok(tid) = tid_str.parse::<u32>() {
                discovered.push((tid, path));
            }
        }
    }
    Ok(discovered)
}

fn parse_tid_file(
    tid: u32,
    path: &Path,
    next_seq: &mut u64,
    out: &mut ParsedTraceStream,
) -> Result<()> {
    let file = File::open(path)?;
    let reader = BufReader::new(file);
    let mut state = TidParseState {
        tid,
        pending_stack: Vec::new(),
        last_ts_ns: 0,
        out,
    };

    for (idx, line_res) in reader.lines().enumerate() {
        let raw = line_res?;
        if raw.trim().is_empty() {
            continue;
        }

        let line_number = u64::try_from(idx + 1).unwrap_or(u64::MAX);
        let seq = *next_seq;
        *next_seq += 1;
        state.process_line(seq, line_number, raw);
    }

    state.flush_unfinished();
    Ok(())
}

impl TidParseState<'_> {
    fn process_line(&mut self, seq: u64, line_number: u64, raw: String) {
        match parse_trace_line(&raw) {
            Ok(parsed) => self.record_parsed(seq, line_number, raw, parsed),
            Err(reason) => self.record_unparsed(seq, line_number, raw, reason),
        }
    }

    fn record_parsed(&mut self, seq: u64, line_number: u64, raw: String, parsed: ParsedLine) {
        match parsed {
            ParsedLine::Syscall {
                timestamp_ns,
                name,
                raw_args,
                args,
                return_value,
                fd_annotations,
                duration_ns,
            } => {
                self.last_ts_ns = timestamp_ns;
                self.push_raw(seq, line_number, raw, ParseStatus::Parsed);
                self.push_event(
                    seq,
                    timestamp_ns,
                    duration_ns,
                    TraceEventKind::Syscall {
                        name,
                        raw_args,
                        args,
                        return_value,
                        fd_annotations,
                    },
                );
            }
            ParsedLine::Unfinished {
                timestamp_ns,
                name,
                raw_args,
            } => {
                self.last_ts_ns = timestamp_ns;
                self.push_raw(seq, line_number, raw, ParseStatus::Unfinished);
                self.pending_stack.push(PendingUnfinished {
                    name,
                    timestamp_ns,
                    raw_args,
                    raw_line_seq: seq,
                });
            }
            ParsedLine::Resumed {
                timestamp_ns,
                name,
                raw_args_tail,
                return_value,
                duration_ns,
            } => {
                self.last_ts_ns = timestamp_ns;
                self.push_raw(seq, line_number, raw, ParseStatus::Resumed);
                self.record_resumed(
                    seq,
                    line_number,
                    timestamp_ns,
                    name,
                    raw_args_tail,
                    return_value,
                    duration_ns,
                );
            }
            ParsedLine::Signal {
                timestamp_ns,
                signal,
                detail,
            } => {
                self.last_ts_ns = timestamp_ns;
                self.push_raw(seq, line_number, raw, ParseStatus::Signal);
                self.push_event(
                    seq,
                    timestamp_ns,
                    None,
                    TraceEventKind::Signal { signal, detail },
                );
            }
            ParsedLine::Exit {
                timestamp_ns,
                status,
            } => {
                self.last_ts_ns = timestamp_ns;
                self.push_raw(seq, line_number, raw, ParseStatus::Exit);
                self.push_event(
                    seq,
                    timestamp_ns,
                    None,
                    TraceEventKind::ProcessExit { status },
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn record_resumed(
        &mut self,
        seq: u64,
        line_number: u64,
        timestamp_ns: i64,
        name: String,
        raw_args_tail: String,
        return_value: SyscallReturn,
        duration_ns: Option<u64>,
    ) {
        let matched_idx = self.pending_stack.iter().rposition(|p| p.name == name);
        let (start_ts, combined_args, line_seq) = if let Some(pos) = matched_idx {
            let pending = self.pending_stack.remove(pos);
            let joined = join_args(&pending.raw_args, &raw_args_tail);
            (pending.timestamp_ns, joined, pending.raw_line_seq)
        } else {
            self.out.warnings.push(ParseWarning {
                tid: self.tid,
                line_number,
                raw: format!("<... {name} resumed>"),
                reason: "resumed syscall without matching unfinished entry".to_string(),
            });
            (timestamp_ns, raw_args_tail, seq)
        };

        let args = split_top_level_args(&combined_args);
        let mut fd_annotations = extract_fd_annotations(&combined_args);
        if let SyscallReturn::Fd(ref fd_ann) = return_value {
            fd_annotations.push(fd_ann.clone());
        }

        self.push_event(
            line_seq,
            start_ts,
            duration_ns,
            TraceEventKind::Syscall {
                name,
                raw_args: combined_args,
                args,
                return_value,
                fd_annotations,
            },
        );
    }

    fn record_unparsed(&mut self, seq: u64, line_number: u64, raw: String, reason: String) {
        self.push_raw(
            seq,
            line_number,
            raw.clone(),
            ParseStatus::Unparsed {
                reason: reason.clone(),
            },
        );
        self.out.warnings.push(ParseWarning {
            tid: self.tid,
            line_number,
            raw: raw.clone(),
            reason: reason.clone(),
        });
        self.push_event(
            seq,
            self.last_ts_ns,
            None,
            TraceEventKind::Unparsed { raw, reason },
        );
    }

    fn flush_unfinished(&mut self) {
        let pending = std::mem::take(&mut self.pending_stack);
        for leftover in pending {
            let args = split_top_level_args(&leftover.raw_args);
            let fd_annotations = extract_fd_annotations(&leftover.raw_args);
            self.push_event(
                leftover.raw_line_seq,
                leftover.timestamp_ns,
                None,
                TraceEventKind::Syscall {
                    name: leftover.name,
                    raw_args: leftover.raw_args,
                    args,
                    return_value: SyscallReturn::Unfinished,
                    fd_annotations,
                },
            );
        }
    }

    fn push_raw(&mut self, seq: u64, line_number: u64, raw: String, status: ParseStatus) {
        self.out.raw_lines.push(RawTraceLine {
            seq,
            tid: self.tid,
            line_number,
            raw,
            status,
        });
    }

    fn push_event(
        &mut self,
        raw_line_seq: u64,
        timestamp_ns: i64,
        duration_ns: Option<u64>,
        kind: TraceEventKind,
    ) {
        self.out.events.push(TraceEvent {
            id: 0,
            tid: self.tid,
            pid: None,
            timestamp_ns,
            duration_ns,
            kind,
            epistemic: EpistemicTag::Observed,
            raw_line_seq,
        });
    }
}

fn join_args(prefix: &str, tail: &str) -> String {
    let p = prefix.trim();
    let t = tail.trim();
    if p.is_empty() {
        t.to_string()
    } else if t.is_empty() {
        p.to_string()
    } else if t.starts_with(',') {
        format!("{p}{t}")
    } else {
        format!("{p}, {t}")
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use kernel_ray_core::model::{SyscallReturn, TraceEventKind};

    use super::parse_trace_directory;

    #[test]
    fn merges_multiple_tid_files_chronologically_and_stitches_unfinished() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(
            dir.path().join("t.100"),
            "\
1000.000010 execve(\"/bin/sh\", [\"sh\"], 0x0) = 0 <0.000100>
1000.000200 wait4(101,  <unfinished ...>
1000.000500 <... wait4 resumed>[{WIFEXITED(s)}], 0, NULL) = 101 <0.000300>
1000.000600 +++ exited with 0 +++
",
        )
        .expect("write t.100");
        fs::write(
            dir.path().join("t.101"),
            "\
1000.000250 getpid() = 101 <0.000005>
1000.000450 +++ exited with 0 +++
",
        )
        .expect("write t.101");

        let parsed = parse_trace_directory(dir.path(), "t").expect("parse trace dir");
        assert!(
            parsed.warnings.is_empty(),
            "warnings: {:?}",
            parsed.warnings
        );
        assert_eq!(parsed.events.len(), 5);
        assert_eq!(parsed.events[0].tid, 100);
        assert_eq!(parsed.events[1].tid, 100);
        assert_eq!(parsed.events[2].tid, 101);
        assert_eq!(parsed.events[3].tid, 101);
        assert_eq!(parsed.events[4].tid, 100);

        match &parsed.events[1].kind {
            TraceEventKind::Syscall {
                name,
                args,
                return_value,
                ..
            } => {
                assert_eq!(name, "wait4");
                assert_eq!(args.len(), 4);
                assert_eq!(*return_value, SyscallReturn::Signed(101));
            }
            other => panic!("expected syscall, got {other:?}"),
        }
    }

    #[test]
    fn emits_explicit_warning_for_unrecognized_line() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("t.55"), "corrupted garbage line\n").expect("write t.55");
        let parsed = parse_trace_directory(dir.path(), "t").expect("parse dir");
        assert_eq!(parsed.warnings.len(), 1);
        assert!(matches!(
            parsed.events[0].kind,
            TraceEventKind::Unparsed { .. }
        ));
    }
}
