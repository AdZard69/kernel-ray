//! Streaming `strace` trace parsers.

pub mod line;
pub mod primitives;

pub use line::{parse_trace_line, ParsedLine};
