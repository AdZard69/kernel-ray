//! Core event model, execution correlator, explanation layer, and storage for `kernel-ray`.

pub mod backend;
pub mod correlator;
pub mod error;
pub mod explain;
pub mod model;
pub mod storage;

pub use backend::{
    CheckSeverity, ObservationBundle, ObservationRequest, PreflightCheck, PreflightReport,
    TraceBackend,
};
pub use error::{CoreError, Result};
