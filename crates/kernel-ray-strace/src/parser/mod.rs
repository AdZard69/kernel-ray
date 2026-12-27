//! Streaming `strace` trace parsers.

pub mod line;
pub mod primitives;
pub mod stream;

pub use line::{parse_trace_line, ParsedLine};
pub use stream::{parse_trace_directory, ParsedTraceStream};
