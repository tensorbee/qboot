//! Errors from the project store (spec/01 §4): each has a stable `code()` and,
//! for file problems, the file and line.

use serde::{Deserialize, Serialize};

/// A problem in one file, with the 1-based line it was found on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[error("{path}:{line}: {message}")]
pub struct ParseError {
    /// Stable code, e.g. `store.parse.unknown_marker`.
    pub code: String,
    /// Path relative to the project root (or as given).
    pub path: String,
    pub line: u32,
    pub message: String,
}

impl ParseError {
    pub fn new(code: &str, path: &str, line: u32, message: impl Into<String>) -> ParseError {
        ParseError {
            code: code.into(),
            path: path.into(),
            line,
            message: message.into(),
        }
    }

    /// A `toml` deserialisation error, located by its span.
    pub fn from_toml(path: &str, text: &str, e: &toml::de::Error) -> ParseError {
        let line = e.span().map_or(1, |s| line_at(text, s.start));
        ParseError::new(
            "store.parse.toml",
            path,
            line,
            e.message().trim().to_string(),
        )
    }
}

/// 1-based line number of a byte offset.
pub fn line_at(text: &str, offset: usize) -> u32 {
    let end = offset.min(text.len());
    let line = text.as_bytes()[..end]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
        + 1;
    u32::try_from(line).unwrap_or(u32::MAX)
}

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error(transparent)]
    Parse(#[from] ParseError),
    #[error("{path}: {message}")]
    Io { path: String, message: String },
    #[error("{0} is not a qboot project (no qboot.toml)")]
    NotAProject(String),
    #[error("{0} is already a qboot project")]
    AlreadyInitialised(String),
    #[error("{0}")]
    Refused(String),
    #[error("the project is open read-only in another qboot window")]
    ReadOnly,
    #[error("the prompt needs ~{tokens} tokens but the budget is {budget}: {}", slots.iter().map(|s| format!("{} ~{}", s.name, s.tokens)).collect::<Vec<_>>().join(", "))]
    OverBudget {
        tokens: u32,
        budget: u32,
        /// Every slot, largest first.
        slots: Vec<crate::context::SlotUsage>,
    },
    #[error("{0}")]
    Model(String, &'static str),
}

impl CoreError {
    pub fn code(&self) -> &str {
        match self {
            CoreError::Parse(e) => &e.code,
            CoreError::Io { .. } => "store.io",
            CoreError::NotAProject(_) => "store.not_a_project",
            CoreError::AlreadyInitialised(_) => "store.already_initialised",
            CoreError::Refused(_) => "workflow.refused",
            CoreError::ReadOnly => "store.read_only",
            CoreError::OverBudget { .. } => "context.over_budget",
            CoreError::Model(_, code) => code,
        }
    }

    pub fn io(path: &std::path::Path, e: &std::io::Error) -> CoreError {
        CoreError::Io {
            path: path.display().to_string(),
            message: e.to_string(),
        }
    }
}
