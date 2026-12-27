use kernel_ray_core::model::FdAnnotation;
use winnow::ascii::{digit1, space1};
use winnow::combinator::{delimited, separated_pair};
use winnow::error::ContextError;
use winnow::prelude::*;

/// Parses a leading `-ttt` Unix timestamp (`seconds.microseconds`) and returns `(ts_ns, remainder)`.
#[must_use]
pub fn split_timestamp(input: &str) -> Option<(i64, &str)> {
    let mut stream = input.trim_start();
    let (secs_str, frac_str) = separated_pair(digit1::<&str, ContextError>, '.', digit1)
        .parse_next(&mut stream)
        .ok()?;
    space1::<&str, ContextError>.parse_next(&mut stream).ok()?;

    let secs: i64 = secs_str.parse().ok()?;
    let frac_ns = parse_fraction_to_nanos(frac_str)?;
    let ts_ns = secs.checked_mul(1_000_000_000)?.checked_add(frac_ns)?;
    Some((ts_ns, stream))
}

/// Strips a trailing `strace -T` duration tag like ` <0.000039>` from a line, returning `(body, Some(ns))`.
#[must_use]
pub fn split_trailing_duration(input: &str) -> (&str, Option<u64>) {
    let trimmed = input.trim_end();
    let Some(open_idx) = trimmed.rfind(" <") else {
        return (trimmed, None);
    };
    if !trimmed.ends_with('>') {
        return (trimmed, None);
    }

    let candidate = &trimmed[open_idx + 1..];
    if let Ok(ns) = parse_duration_tag.parse(candidate) {
        (trimmed[..open_idx].trim_end(), Some(ns))
    } else {
        (trimmed, None)
    }
}

fn parse_duration_tag(input: &mut &str) -> ModalResult<u64> {
    let (secs_str, frac_str): (&str, &str) =
        delimited('<', separated_pair(digit1, '.', digit1), '>').parse_next(input)?;

    let secs: u64 = secs_str
        .parse()
        .map_err(|_| winnow::error::ErrMode::Backtrack(ContextError::new()))?;
    let frac_ns = parse_fraction_to_u64_nanos(frac_str)
        .ok_or_else(|| winnow::error::ErrMode::Backtrack(ContextError::new()))?;

    secs.checked_mul(1_000_000_000)
        .and_then(|base| base.checked_add(frac_ns))
        .ok_or_else(|| winnow::error::ErrMode::Backtrack(ContextError::new()))
}

fn parse_fraction_to_nanos(frac: &str) -> Option<i64> {
    parse_fraction_to_u64_nanos(frac).and_then(|v| i64::try_from(v).ok())
}

fn parse_fraction_to_u64_nanos(frac: &str) -> Option<u64> {
    if frac.is_empty() || frac.len() > 9 {
        return None;
    }
    let val: u64 = frac.parse().ok()?;
    let scale = 10_u64.pow(u32::try_from(9 - frac.len()).ok()?);
    val.checked_mul(scale)
}

/// Parses a single standalone `-yy` FD token such as `3</etc/ld.so.cache>`, `AT_FDCWD</home/user>`,
/// or `1</dev/null<char 1:3>>`.
#[must_use]
pub fn parse_fd_token(token: &str) -> Option<FdAnnotation> {
    let trimmed = token.trim();
    let lt_idx = trimmed.find('<')?;
    if !trimmed.ends_with('>') || lt_idx == 0 {
        return None;
    }

    let prefix = &trimmed[..lt_idx];
    let target = &trimmed[lt_idx + 1..trimmed.len() - 1];
    if target.is_empty() {
        return None;
    }

    if let Ok(fd) = prefix.parse::<i32>() {
        Some(FdAnnotation::numeric(fd, target))
    } else if is_symbolic_fd_name(prefix) {
        Some(FdAnnotation::symbolic(prefix, target))
    } else {
        None
    }
}

/// Scans an arbitrary argument substring (outside quoted strings) for all angle-balanced `-yy` annotations.
#[must_use]
pub fn extract_fd_annotations(text: &str) -> Vec<FdAnnotation> {
    let bytes = text.as_bytes();
    let mut annotations = Vec::new();
    let mut i = 0;
    let mut in_quotes = false;
    let mut escaped = false;

    while i < bytes.len() {
        let b = bytes[i];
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

        if b == b'"' {
            in_quotes = true;
            i += 1;
            continue;
        }

        if b == b'<' {
            let prefix_start = find_prefix_start(bytes, i);
            if prefix_start < i {
                if let Some(close_idx) = find_matching_angle(bytes, i) {
                    let candidate = &text[prefix_start..=close_idx];
                    if let Some(ann) = parse_fd_token(candidate) {
                        annotations.push(ann);
                        i = close_idx + 1;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }

    annotations
}

fn find_prefix_start(bytes: &[u8], lt_idx: usize) -> usize {
    let mut start = lt_idx;
    while start > 0 {
        let prev = bytes[start - 1];
        if prev.is_ascii_alphanumeric() || prev == b'_' || prev == b'-' {
            start -= 1;
        } else {
            break;
        }
    }
    start
}

fn find_matching_angle(bytes: &[u8], open_idx: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (offset, &b) in bytes[open_idx..].iter().enumerate() {
        if b == b'<' {
            depth += 1;
        } else if b == b'>' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(open_idx + offset);
            }
        }
    }
    None
}

fn is_symbolic_fd_name(prefix: &str) -> bool {
    prefix == "AT_FDCWD"
        || (!prefix.is_empty()
            && prefix
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_'))
}

#[cfg(test)]
mod tests {
    use kernel_ray_core::model::FdTargetKind;

    use super::{extract_fd_annotations, parse_fd_token, split_timestamp, split_trailing_duration};

    #[test]
    fn splits_timestamp_and_duration_with_nanosecond_precision() {
        let line = "1798373853.856586 openat(AT_FDCWD</home/demo>, \"/etc/ld.so.cache\", O_RDONLY) = 3</etc/ld.so.cache> <0.000039>";
        let (ts_ns, rest) = split_timestamp(line).expect("timestamp");
        assert_eq!(ts_ns, 1_798_373_853_856_586_000);
        let (body, dur_ns) = split_trailing_duration(rest);
        assert_eq!(dur_ns, Some(39_000));
        assert!(body.ends_with("= 3</etc/ld.so.cache>"));
    }

    #[test]
    fn parses_nested_angle_brackets_and_pipe_arrays() {
        let nested = parse_fd_token("1</dev/null<char 1:3>>").expect("nested fd");
        assert_eq!(nested.fd, Some(1));
        assert_eq!(nested.target, "/dev/null<char 1:3>");
        assert_eq!(nested.kind, FdTargetKind::Device);

        let pipe_arr = extract_fd_annotations(
            "[3<pipe:[73101]>, 4<pipe:[73101]>], \"ignored<1>\", AT_FDCWD</tmp>",
        );
        assert_eq!(pipe_arr.len(), 3);
        assert_eq!(pipe_arr[0].fd, Some(3));
        assert_eq!(pipe_arr[0].kind, FdTargetKind::Pipe);
        assert_eq!(pipe_arr[1].fd, Some(4));
        assert_eq!(pipe_arr[2].symbolic.as_deref(), Some("AT_FDCWD"));
    }
}
