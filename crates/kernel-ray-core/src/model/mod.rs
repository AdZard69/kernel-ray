//! Data types for raw traces, normalized events, state models, and epistemic tags.

pub mod epistemic;
pub mod event;
pub mod fd;

pub use epistemic::EpistemicTag;
pub use event::{
    ParseStatus, ProcessExitStatus, RawTraceLine, SyscallArg, SyscallReturn, TraceEvent,
    TraceEventKind,
};
pub use fd::{FdAnnotation, FdTargetKind};
