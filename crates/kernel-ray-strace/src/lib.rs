//! `strace` observation backend and streaming trace parser for `kernel-ray`.

pub mod parser;
pub mod preflight;
pub mod runner;

pub use preflight::{inspect_mode_bits, resolve_executable, run_preflight};
pub use runner::StraceBackend;
