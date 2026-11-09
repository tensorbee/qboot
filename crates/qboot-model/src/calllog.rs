//! One JSON file per model call (spec/01 §7): the full request, raw streamed
//! text, reasoning, parsed output, validation errors, retries, timings and usage.
//! The audit trail, and the source for recorded test scenarios (spec/13 §3).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::client::{AttemptBudget, Usage};
use crate::validate::Issue;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallStatus {
    Ok,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttemptLog {
    pub attempt: u8,
    /// The exact request body sent for this attempt.
    pub request: Value,
    pub raw: String,
    pub reasoning: String,
    /// `None` when the attempt produced valid output.
    pub error_code: Option<String>,
    pub error: Option<String>,
    pub issues: Vec<Issue>,
    pub first_token_ms: Option<u64>,
    pub total_ms: u64,
    pub usage: Option<Usage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CallLog {
    pub call_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_limit_tokens: Option<u32>,
    /// Effective lowered ceilings, when this call is one bounded component.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt_budget: Option<AttemptBudget>,
    pub role: String,
    pub schema: Option<String>,
    /// Generation grammar/prompt hint; never replaces canonical validation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema_view: Option<crate::schema_view::SchemaView>,
    pub model: String,
    pub base_url: String,
    /// RFC 3339.
    pub started_at: String,
    pub status: CallStatus,
    pub error_code: Option<String>,
    pub attempts: Vec<AttemptLog>,
    pub parsed: Option<Value>,
    pub total_ms: u64,
}

impl CallLog {
    /// `<timestamp>-<role>-<call_id>.json` (spec/01 §7).
    pub fn file_name(&self) -> String {
        let stamp: String = self
            .started_at
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == 'T')
            .take(15)
            .collect();
        format!("{stamp}-{}-{}.json", self.role, self.call_id)
    }

    /// Write atomically into `dir` (created if missing). Returns the path.
    pub fn write(&self, dir: &Path) -> io::Result<PathBuf> {
        fs::create_dir_all(dir)?;
        let path = dir.join(self.file_name());
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        fs::write(&tmp, text)?;
        fs::rename(&tmp, &path)?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_name_and_round_trip() {
        let log = CallLog {
            call_id: "01JB0000000000000000000000".into(),
            scope: None,
            input_limit_tokens: None,
            attempt_budget: None,
            role: "interviewer".into(),
            schema: Some("question_batch".into()),
            schema_view: None,
            model: "qwen".into(),
            base_url: "http://127.0.0.1:8080/v1".into(),
            started_at: "2026-10-26T09:14:02.123Z".into(),
            status: CallStatus::Ok,
            error_code: None,
            attempts: vec![],
            parsed: None,
            total_ms: 5,
        };
        assert_eq!(
            log.file_name(),
            "20261026T091402-interviewer-01JB0000000000000000000000.json"
        );
        let dir = tempfile::tempdir().expect("tempdir");
        let path = log.write(dir.path()).expect("write");
        let back: CallLog =
            serde_json::from_str(&fs::read_to_string(path).expect("read")).expect("parse");
        assert_eq!(back, log);
    }
}
