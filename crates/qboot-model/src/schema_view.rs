//! Per-call generation hints. Canonical validation remains authoritative.
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SchemaView {
    ClassificationLiteral,
    CriticRefusal,
}
impl SchemaView {
    pub(crate) fn canonical(self) -> &'static str {
        match self {
            Self::ClassificationLiteral => "feature_assurance_findings",
            Self::CriticRefusal => "feature_critic_correction",
        }
    }
    pub(crate) fn schema(self) -> &'static str {
        match self {
            Self::ClassificationLiteral => "feature_classification_literal_findings",
            Self::CriticRefusal => "feature_critic_refusal",
        }
    }
}
