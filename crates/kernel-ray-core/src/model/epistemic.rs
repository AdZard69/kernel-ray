use serde::{Deserialize, Serialize};
use std::fmt;

/// Classifies the provenance of every datum surfaced by `kernel-ray`.
///
/// Keeping observed kernel events strictly separated from correlator inferences
/// and educational explanations guarantees learners never mistake heuristic links
/// or textbook summaries for directly captured kernel facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpistemicTag {
    /// Directly recorded by the observation backend (e.g., an `strace` line).
    Observed,
    /// Derived by correlating multiple observed events (e.g., FD lineage, phases).
    Inferred,
    /// Contextual human explanation or kernel subsystem documentation.
    Explained,
}

impl EpistemicTag {
    /// Short uppercase badge label suitable for CLI and UI tags.
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Observed => "OBSERVED",
            Self::Inferred => "INFERRED",
            Self::Explained => "EXPLAINED",
        }
    }
}

impl fmt::Display for EpistemicTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.badge())
    }
}

#[cfg(test)]
mod tests {
    use super::EpistemicTag;

    #[test]
    fn serializes_as_snake_case_and_formats_badge() {
        let json = serde_json::to_string(&EpistemicTag::Observed).expect("serialize tag");
        assert_eq!(json, "\"observed\"");
        assert_eq!(EpistemicTag::Inferred.to_string(), "INFERRED");
        assert_eq!(EpistemicTag::Explained.badge(), "EXPLAINED");
    }
}
