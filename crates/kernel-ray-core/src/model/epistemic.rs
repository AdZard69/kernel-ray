use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

use crate::CoreError;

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
    /// Canonical lowercase storage identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Observed => "observed",
            Self::Inferred => "inferred",
            Self::Explained => "explained",
        }
    }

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

impl FromStr for EpistemicTag {
    type Err = CoreError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "observed" => Ok(Self::Observed),
            "inferred" => Ok(Self::Inferred),
            "explained" => Ok(Self::Explained),
            other => Err(CoreError::Storage(format!(
                "unknown epistemic tag: {other}"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::EpistemicTag;

    #[test]
    fn serializes_as_snake_case_and_formats_badge() {
        let json = serde_json::to_string(&EpistemicTag::Observed).expect("serialize tag");
        assert_eq!(json, "\"observed\"");
        assert_eq!(EpistemicTag::Inferred.to_string(), "INFERRED");
        assert_eq!(EpistemicTag::Explained.badge(), "EXPLAINED");
        assert_eq!(
            EpistemicTag::from_str("observed").expect("parse tag"),
            EpistemicTag::Observed
        );
    }
}
