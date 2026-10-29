//! Validation issues and the semantic validator trait (spec/02 §4 step 6).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    /// JSON pointer into the output (`/questions/2/options`); empty for the root.
    pub path: String,
    pub message: String,
}

impl Issue {
    pub fn new(path: impl Into<String>, message: impl Into<String>) -> Issue {
        Issue {
            path: path.into(),
            message: message.into(),
        }
    }

    /// `<path>: <message>` as in the retry message (spec/02 §5).
    pub fn line(&self) -> String {
        let path = if self.path.is_empty() {
            "/"
        } else {
            &self.path
        };
        format!("{path}: {}", self.message)
    }
}

/// Role-specific checks after schema validation (spec/05 README). Implemented in
/// `qboot-core` per role; an empty list means valid.
pub trait SemanticValidator<T>: Send + Sync {
    fn validate(&self, value: &T) -> Vec<Issue>;
}

/// For roles without semantic checks.
pub struct NoValidation;

impl<T> SemanticValidator<T> for NoValidation {
    fn validate(&self, _: &T) -> Vec<Issue> {
        Vec::new()
    }
}
