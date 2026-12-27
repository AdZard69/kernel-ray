use kernel_ray_core::model::{FdAnnotation, ProcessExitStatus, SyscallArg, SyscallReturn};

use super::primitives::{
    extract_fd_annotations, parse_fd_token, split_timestamp, split_trailing_duration,
};

/// Structured representation of a single parsed line inside an `strace -ff` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedLine {
    Syscall {
        timestamp_ns: i64,
        name: String,
        raw_args: String,
        args: Vec<SyscallArg>,
        return_value: SyscallReturn,
        fd_annotations: Vec<FdAnnotation>,
        duration_ns: Option<u64>,
    },
    Unfinished {
        timestamp_ns: i64,
        name: String,
        raw_args: String,
    },
    Resumed {
        timestamp_ns: i64,
        name: String,
        raw_args_tail: String,
        return_value: SyscallReturn,
        duration_ns: Option<u64>,
    },
    Signal {
        timestamp_ns: i64,
        signal: String,
        detail: String,
    },
    Exit {
        timestamp_ns: i64,
        status: ProcessExitStatus,
    },
}

/// Parses a single `strace -ff -ttt -T -yy` trace line into a [`ParsedLine`].
///
/// # Errors
/// Returns a short diagnostic string describing why the line could not be recognized.
pub fn parse_trace_line(line: &str) -> Result<ParsedLine, String> {
    let (timestamp_ns, rest) =
        split_timestamp(line).ok_or_else(|| "missing leading -ttt timestamp".to_string())?;
    let trimmed = rest.trim();

    if trimmed.starts_with("--- ") && trimmed.ends_with(" ---") {
        return parse_signal_line(timestamp_ns, trimmed);
    }
    if trimmed.starts_with("+++ ") && trimmed.ends_with(" +++") {
        return parse_exit_line(timestamp_ns, trimmed);
    }
    if trimmed.starts_with("<... ") {
        return parse_resumed_line(timestamp_ns, trimmed);
    }

    parse_syscall_or_unfinished(timestamp_ns, trimmed)
}

fn parse_signal_line(timestamp_ns: i64, body: &str) -> Result<ParsedLine, String> {
    let inner = body
        .strip_prefix("--- ")
        .and_then(|s| s.strip_suffix(" ---"))
        .ok_or_else(|| "malformed signal wrapper".to_string())?
        .trim();

    let signal = if let Some(rest) = inner.strip_prefix("stopped by ") {
        rest.split_whitespace().next().unwrap_or("SIGNAL")
    } else {
        inner.split_whitespace().next().unwrap_or("SIGNAL")
    };

    Ok(ParsedLine::Signal {
        timestamp_ns,
        signal: signal.to_string(),
        detail: inner.to_string(),
    })
}

fn parse_exit_line(timestamp_ns: i64, body: &str) -> Result<ParsedLine, String> {
    let inner = body
        .strip_prefix("+++ ")
        .and_then(|s| s.strip_suffix(" +++"))
        .ok_or_else(|| "malformed exit wrapper".to_string())?
        .trim();

    let status = if let Some(code_str) = inner.strip_prefix("exited with ") {
        let code = code_str
            .trim()
            .parse::<i32>()
            .map_err(|_| format!("invalid exit status `{code_str}`"))?;
        ProcessExitStatus::Exited(code)
    } else if let Some(sig_rest) = inner.strip_prefix("killed by ") {
        let signal = sig_rest
            .split_whitespace()
            .next()
            .unwrap_or("UNKNOWN")
            .to_string();
        ProcessExitStatus::Killed { signal }
    } else if inner.contains("detached") {
        ProcessExitStatus::Detached
    } else {
        return Err(format!("unrecognized exit line `{inner}`"));
    };

    Ok(ParsedLine::Exit {
        timestamp_ns,
        status,
    })
}

fn parse_resumed_line(timestamp_ns: i64, body: &str) -> Result<ParsedLine, String> {
    let after_prefix = body
        .strip_prefix("<... ")
        .ok_or_else(|| "missing `<... ` prefix".to_string())?;
    let resumed_tag = " resumed>";
    let tag_idx = after_prefix
        .find(resumed_tag)
        .ok_or_else(|| "missing ` resumed>` marker".to_string())?;

    let name = after_prefix[..tag_idx].trim();
    if !is_valid_syscall_name(name) {
        return Err(format!("invalid resumed syscall name `{name}`"));
    }

    let tail = &after_prefix[tag_idx + resumed_tag.len()..];
    let (without_dur, duration_ns) = split_trailing_duration(tail);

    let (raw_args_tail, ret_str) = split_call_close_and_return(without_dur)
        .ok_or_else(|| "missing `) = <return>` on resumed syscall".to_string())?;
    let return_value = parse_return_value(ret_str);

    Ok(ParsedLine::Resumed {
        timestamp_ns,
        name: name.to_string(),
        raw_args_tail: raw_args_tail.trim().to_string(),
        return_value,
        duration_ns,
    })
}

fn parse_syscall_or_unfinished(timestamp_ns: i64, body: &str) -> Result<ParsedLine, String> {
    let open_idx = body
        .find('(')
        .ok_or_else(|| "expected syscall opening `(`".to_string())?;
    let name = body[..open_idx].trim();
    if !is_valid_syscall_name(name) {
        return Err(format!("invalid syscall name `{name}`"));
    }

    let after_open = &body[open_idx + 1..];
    if let Some(unfinished_prefix) = after_open.strip_suffix("<unfinished ...>") {
        let raw_args = unfinished_prefix
            .trim_end()
            .trim_end_matches(',')
            .trim()
            .to_string();
        return Ok(ParsedLine::Unfinished {
            timestamp_ns,
            name: name.to_string(),
            raw_args,
        });
    }

    let (without_dur, duration_ns) = split_trailing_duration(after_open);
    let (raw_args, ret_str) = split_call_close_and_return(without_dur)
        .ok_or_else(|| format!("missing `) = <return>` on syscall `{name}`"))?;

    let args = split_top_level_args(raw_args);
    let mut fd_annotations = extract_fd_annotations(raw_args);
    let return_value = parse_return_value(ret_str);
    if let SyscallReturn::Fd(ref fd_ann) = return_value {
        fd_annotations.push(fd_ann.clone());
    }

    Ok(ParsedLine::Syscall {
        timestamp_ns,
        name: name.to_string(),
        raw_args: raw_args.to_string(),
        args,
        return_value,
        fd_annotations,
        duration_ns,
    })
}

/// Splits top-level syscall arguments respecting quoted strings, block comments, and nested brackets.
#[must_use]
pub fn split_top_level_args(raw_args: &str) -> Vec<SyscallArg> {
    let trimmed = raw_args.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let bytes = trimmed.as_bytes();
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut in_quotes = false;
    let mut escaped = false;
    let mut in_comment = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_comment {
            if b == b'*' && bytes.get(i + 1) == Some(&b'/') {
                in_comment = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if in_quotes {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_quotes = false;
            }
            i += 1;
            continue;
        }

        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            in_comment = true;
            i += 2;
            continue;
        }
        if b == b'"' {
            in_quotes = true;
            i += 1;
            continue;
        }

        match b {
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            b',' if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 => {
                push_arg(&mut out, &trimmed[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }

    push_arg(&mut out, &trimmed[start..]);
    out
}

fn push_arg(out: &mut Vec<SyscallArg>, raw_slice: &str) {
    let raw = raw_slice.trim();
    if raw.is_empty() {
        return;
    }
    let fd_annotation = parse_fd_token(raw);
    out.push(SyscallArg {
        raw: raw.to_string(),
        fd_annotation,
    });
}

/// Finds the `)` closing the syscall argument list followed by `= <ret>`, ignoring strings/comments.
fn split_call_close_and_return(body: &str) -> Option<(&str, &str)> {
    let bytes = body.as_bytes();
    let mut i = 0usize;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut in_quotes = false;
    let mut escaped = false;
    let mut in_comment = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_comment {
            if b == b'*' && bytes.get(i + 1) == Some(&b'/') {
                in_comment = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if in_quotes {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_quotes = false;
            }
            i += 1;
            continue;
        }

        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            in_comment = true;
            i += 2;
            continue;
        }
        if b == b'"' {
            in_quotes = true;
            i += 1;
            continue;
        }

        match b {
            b'(' => paren_depth += 1,
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            b')' => {
                if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 {
                    let after_paren = body[i + 1..].trim_start();
                    if let Some(ret) = after_paren.strip_prefix('=') {
                        return Some((&body[..i], ret.trim()));
                    }
                } else {
                    paren_depth = paren_depth.saturating_sub(1);
                }
            }
            _ => {}
        }
        i += 1;
    }

    None
}

/// Parses the return segment right of `= ` in an `strace` syscall line.
#[must_use]
pub fn parse_return_value(raw: &str) -> SyscallReturn {
    let trimmed = raw.trim();
    if trimmed == "?" {
        return SyscallReturn::Other("?".to_string());
    }
    if let Some(fd_ann) = parse_fd_token(trimmed) {
        return SyscallReturn::Fd(fd_ann);
    }
    if let Some(hex) = trimmed.strip_prefix("0x") {
        if !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            if let Ok(addr) = u64::from_str_radix(hex, 16) {
                return SyscallReturn::Address(addr);
            }
        }
    }
    if let Some(err_rest) = trimmed.strip_prefix("-1 ") {
        if let Some((errno, msg)) = split_errno_and_message(err_rest) {
            return SyscallReturn::Error {
                code: -1,
                errno,
                message: msg,
            };
        }
    }
    if let Ok(signed) = trimmed.parse::<i64>() {
        return SyscallReturn::Signed(signed);
    }

    SyscallReturn::Other(trimmed.to_string())
}

fn split_errno_and_message(rest: &str) -> Option<(String, String)> {
    let trimmed = rest.trim();
    let open_paren = trimmed.find(" (")?;
    let errno = trimmed[..open_paren].trim();
    if errno.is_empty() {
        return None;
    }
    let msg_part = trimmed[open_paren + 2..].trim_end();
    let message = msg_part.strip_suffix(')').unwrap_or(msg_part).to_string();
    Some((errno.to_string(), message))
}

fn is_valid_syscall_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

#[cfg(test)]
mod tests {
    use kernel_ray_core::model::{FdTargetKind, ProcessExitStatus, SyscallReturn};

    use super::{parse_trace_line, ParsedLine};

    #[test]
    fn parses_openat_with_enoent_error() {
        let line = r#"1798374914.265361 access("/etc/ld.so.preload", R_OK) = -1 ENOENT (No such file or directory) <0.000009>"#;
        let parsed = parse_trace_line(line).expect("parse access");
        match parsed {
            ParsedLine::Syscall {
                name,
                args,
                return_value,
                duration_ns,
                ..
            } => {
                assert_eq!(name, "access");
                assert_eq!(args.len(), 2);
                assert_eq!(duration_ns, Some(9_000));
                assert_eq!(
                    return_value,
                    SyscallReturn::Error {
                        code: -1,
                        errno: "ENOENT".to_string(),
                        message: "No such file or directory".to_string(),
                    }
                );
            }
            other => panic!("unexpected variant: {other:?}"),
        }
    }

    #[test]
    fn parses_dup2_with_nested_dev_null_angle_brackets() {
        let line = "1798374933.393896 dup2(4<pipe:[73101]>, 1</dev/null<char 1:3>>) = 1<pipe:[73101]> <0.000011>";
        let parsed = parse_trace_line(line).expect("parse dup2");
        match parsed {
            ParsedLine::Syscall {
                name,
                args,
                return_value,
                fd_annotations,
                ..
            } => {
                assert_eq!(name, "dup2");
                assert_eq!(args.len(), 2);
                assert_eq!(fd_annotations.len(), 3);
                match return_value {
                    SyscallReturn::Fd(fd) => {
                        assert_eq!(fd.fd, Some(1));
                        assert_eq!(fd.kind, FdTargetKind::Pipe);
                    }
                    other => panic!("expected Fd return, got {other:?}"),
                }
            }
            other => panic!("unexpected variant: {other:?}"),
        }
    }

    #[test]
    fn parses_quoted_pareneq_hex_and_exit_group_question() {
        let write_line = r#"1798374933.393896 write(1<pipe:[1]>, "a) = 99", 7) = 7 <0.000015>"#;
        let parsed = parse_trace_line(write_line).expect("parse write");
        assert!(matches!(
            parsed,
            ParsedLine::Syscall {
                return_value: SyscallReturn::Signed(7),
                ..
            }
        ));

        let brk_line = "1798373853.856194 brk(NULL)             = 0x5557e395b000 <0.000011>";
        let parsed_brk = parse_trace_line(brk_line).expect("parse brk");
        assert!(matches!(
            parsed_brk,
            ParsedLine::Syscall {
                return_value: SyscallReturn::Address(0x5557_e395_b000),
                ..
            }
        ));

        let exit_group = "1798373853.856900 exit_group(0)         = ?";
        let parsed_eg = parse_trace_line(exit_group).expect("parse exit_group");
        assert!(matches!(
            parsed_eg,
            ParsedLine::Syscall {
                duration_ns: None,
                return_value: SyscallReturn::Other(_),
                ..
            }
        ));
    }

    #[test]
    fn parses_unfinished_resumed_signal_and_exit() {
        let unf = "1798374933.350000 wait4(12279,  <unfinished ...>";
        assert!(matches!(
            parse_trace_line(unf).expect("unfinished"),
            ParsedLine::Unfinished { name, .. } if name == "wait4"
        ));

        let res = "1798374933.360000 <... wait4 resumed>[{WIFEXITED(s) && WEXITSTATUS(s) == 0}], 0, NULL) = 12279 <0.000042>";
        assert!(matches!(
            parse_trace_line(res).expect("resumed"),
            ParsedLine::Resumed {
                name,
                return_value: SyscallReturn::Signed(12279),
                duration_ns: Some(42_000),
                ..
            } if name == "wait4"
        ));

        let sig = "1798374933.401511 --- SIGCHLD {si_signo=SIGCHLD, si_code=CLD_EXITED} ---";
        assert!(matches!(
            parse_trace_line(sig).expect("signal"),
            ParsedLine::Signal { signal, .. } if signal == "SIGCHLD"
        ));

        let exited = "1798374933.401448 +++ exited with 0 +++";
        assert!(matches!(
            parse_trace_line(exited).expect("exit"),
            ParsedLine::Exit {
                status: ProcessExitStatus::Exited(0),
                ..
            }
        ));
    }
}
