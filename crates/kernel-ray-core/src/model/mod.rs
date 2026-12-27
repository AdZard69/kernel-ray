//! Data types for raw traces, normalized events, state models, and epistemic tags.

pub mod epistemic;
pub mod fd;

pub use epistemic::EpistemicTag;
pub use fd::{FdAnnotation, FdTargetKind};
