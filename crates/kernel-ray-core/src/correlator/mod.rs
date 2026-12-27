//! Execution correlator converting raw syscalls into process trees, FD tables, phases, and graphs.

pub mod fd_table;
pub mod pid_tree;

pub use fd_table::build_fd_table;
pub use pid_tree::{build_process_tree, ProcessTreeResult};
