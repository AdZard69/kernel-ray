//! Execution correlator converting raw syscalls into process trees, FD tables, phases, and graphs.

pub mod pid_tree;

pub use pid_tree::{build_process_tree, ProcessTreeResult};
