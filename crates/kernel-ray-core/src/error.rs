use thiserror::Error;

/// Unified error type for `kernel-ray-core` operations.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("backend failure: {0}")]
    Backend(String),

    #[error("storage error: {0}")]
    Storage(String),

    #[error("invalid trace data: {0}")]
    InvalidTrace(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;
