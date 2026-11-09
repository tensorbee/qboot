//! Read the model audit trail and export individual HTTP attempts as replay fixtures.
use std::{collections::BTreeMap, fs, path::Path};

use qboot_model::calllog::{CallLog, CallStatus};
use serde::{Deserialize, Serialize};

use crate::{engine::Engine, error::CoreError, review};

const DIR: &str = ".qboot/log/calls";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallSummary {
    pub id: String,
    pub path: String,
    pub started_at: String,
    pub role: String,
    pub scope: Option<String>,
    pub status: String,
    pub attempts: u32,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub estimated: bool,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub elapsed_ms: u64,
    pub tokens_per_second: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallList {
    pub calls: Vec<CallSummary>,
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallAttempt {
    pub attempt: u8,
    pub prompt: String,
    pub output: String,
    pub reasoning: String,
    pub validation: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CallDetail {
    pub summary: CallSummary,
    pub attempts: Vec<CallAttempt>,
    pub raw_json: String,
}

fn read(root: &Path, file: &str) -> Result<CallLog, CoreError> {
    if !file.ends_with(".json") || file.starts_with('.') || file.contains(['/', '\\']) {
        return Err(CoreError::Refused(
            "select a call log in this project".into(),
        ));
    }
    let path = root.join(DIR).join(file);
    let canonical = path.canonicalize().map_err(|e| CoreError::io(&path, &e))?;
    let base = root
        .join(DIR)
        .canonicalize()
        .map_err(|e| CoreError::io(&path, &e))?;
    if !base.starts_with(root.canonicalize().map_err(|e| CoreError::io(root, &e))?)
        || !canonical.starts_with(base)
    {
        return Err(CoreError::Refused("call log escapes the project".into()));
    }
    let bytes = fs::read(&canonical).map_err(|e| CoreError::io(&path, &e))?;
    serde_json::from_slice(&bytes)
        .map_err(|e| CoreError::Refused(format!("{file}: invalid call log: {e}")))
}

fn scopes(root: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Ok(entries) = fs::read_dir(root.join(review::REVIEW_DIR)) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "toml") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Ok(ledger) = review::load_ledger(root, id) {
            for attempt in ledger.attempts {
                out.insert(attempt.call_id, ledger.scope.clone());
                for finding in attempt.findings {
                    out.insert(finding.call_id, ledger.scope.clone());
                }
            }
        }
    }
    out
}

fn summary(file: &str, call: &CallLog, scopes: &BTreeMap<String, String>) -> CallSummary {
    let mut prompt = 0u32;
    let mut completion = 0u32;
    let mut estimated = false;
    for attempt in &call.attempts {
        if let Some(usage) = attempt.usage {
            prompt = prompt.saturating_add(usage.prompt_tokens);
            completion = completion.saturating_add(usage.completion_tokens);
            estimated |= usage.estimated;
        } else {
            estimated = true;
        }
    }
    CallSummary {
        id: call.call_id.clone(),
        path: file.into(),
        started_at: call.started_at.clone(),
        role: call.role.clone(),
        scope: call
            .scope
            .clone()
            .or_else(|| scopes.get(&call.call_id).cloned()),
        status: match call.status {
            CallStatus::Ok => "ok",
            CallStatus::Failed => "failed",
            CallStatus::Cancelled => "cancelled",
        }
        .into(),
        attempts: u32::try_from(call.attempts.len()).unwrap_or(u32::MAX),
        prompt_tokens: prompt,
        completion_tokens: completion,
        estimated,
        elapsed_ms: call.total_ms,
        tokens_per_second: if call.total_ms == 0 {
            0.0
        } else {
            f64::from(completion) * 1000.0 / call.total_ms as f64
        },
    }
}

impl Engine {
    pub fn calls(&self) -> Result<CallList, CoreError> {
        let mut out = CallList::default();
        let entries = match fs::read_dir(self.root().join(DIR)) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
            Err(e) => return Err(CoreError::io(&self.root().join(DIR), &e)),
        };
        let scopes = scopes(self.root());
        for entry in entries.flatten() {
            let file = entry.file_name().to_string_lossy().to_string();
            if !file.ends_with(".json") || file.starts_with('.') {
                continue;
            }
            match read(self.root(), &file) {
                Ok(call) => out.calls.push(summary(&file, &call, &scopes)),
                Err(e) => out.problems.push(e.to_string()),
            }
        }
        out.calls.sort_by(|a, b| {
            b.started_at
                .cmp(&a.started_at)
                .then_with(|| b.path.cmp(&a.path))
        });
        out.problems.sort();
        Ok(out)
    }

    pub fn call(&self, file: &str) -> Result<CallDetail, CoreError> {
        let call = read(self.root(), file)?;
        let attempts = call
            .attempts
            .iter()
            .map(|attempt| {
                CallAttempt {
            attempt: attempt.attempt,
            prompt: serde_json::to_string_pretty(&attempt.request).unwrap_or_default(),
            output: attempt.raw.clone(), reasoning: attempt.reasoning.clone(),
            validation: serde_json::to_string_pretty(&serde_json::json!({
                "error_code": attempt.error_code, "error": attempt.error, "issues": attempt.issues,
            })).unwrap_or_default(),
        }
            })
            .collect();
        Ok(CallDetail {
            summary: summary(file, &call, &scopes(self.root())),
            attempts,
            raw_json: serde_json::to_string_pretty(&call).unwrap_or_default(),
        })
    }

    /// Export into a new child directory; never replace existing fixtures.
    pub fn export_call(&self, file: &str, destination: &Path) -> Result<String, CoreError> {
        let call = read(self.root(), file)?;
        if call.attempts.is_empty() || call.status == CallStatus::Cancelled {
            return Err(CoreError::Refused(
                "this call has no replayable completed attempts".into(),
            ));
        }
        let dir = destination.join(format!(
            "qboot-call-{}",
            crate::hash::sha256_hex(call.call_id.as_bytes())
        ));
        fs::create_dir(&dir).map_err(|e| CoreError::io(&dir, &e))?;
        let mut scenario =
            String::from("# Exported by qboot; one response per recorded HTTP attempt.\n");
        for (index, attempt) in call.attempts.iter().enumerate() {
            let response = format!("{:03}-response.json", index + 1);
            let path = dir.join(&response);
            fs::write(&path, &attempt.raw).map_err(|e| CoreError::io(&path, &e))?;
            let role = toml::Value::String(call.role.clone());
            let response = toml::Value::String(response);
            // Successful and schema-invalid attempts replay their exact output;
            // transport failures replay as a server error rather than false success.
            let faults = match attempt.error_code.as_deref() {
                Some(code)
                    if !code.contains("json")
                        && !code.contains("schema")
                        && !code.contains("semantic") =>
                {
                    "[\"http_500\"]"
                }
                _ => "[]",
            };
            scenario.push_str(&format!("\n[[call]]\nrole = {role}\nresponse = {response}\nassert_slots = []\nfaults = {faults}\n"));
        }
        let path = dir.join("scenario.toml");
        fs::write(&path, scenario).map_err(|e| CoreError::io(&path, &e))?;
        Ok(dir.display().to_string())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use qboot_model::{calllog::AttemptLog, client::Usage};

    #[test]
    fn retry_export_preserves_each_response_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("qboot.toml"), "[intake]\nname='calls'\n").unwrap();
        let attempt = |n, raw: &str| AttemptLog {
            attempt: n,
            request: serde_json::json!({"messages": []}),
            raw: raw.into(),
            reasoning: String::new(),
            error_code: None,
            error: None,
            issues: vec![],
            first_token_ms: Some(5),
            total_ms: 100,
            usage: Some(Usage {
                prompt_tokens: 10,
                completion_tokens: 5,
                estimated: false,
            }),
        };
        let log = CallLog {
            call_id: "call-1".into(),
            scope: None,
            input_limit_tokens: None,
            attempt_budget: None,
            role: "reviewer".into(),
            schema: None,
            schema_view: None,
            model: "qwen".into(),
            base_url: "http://localhost/v1".into(),
            started_at: "2026-11-05T10:00:00Z".into(),
            status: CallStatus::Ok,
            error_code: None,
            attempts: vec![attempt(1, "{\"first\":1}"), attempt(2, "{\"second\":2}")],
            parsed: None,
            total_ms: 200,
        };
        log.write(&dir.path().join(DIR)).unwrap();
        fs::write(dir.path().join(DIR).join("corrupt.json"), "broken").unwrap();
        let engine = Engine::open(dir.path(), true).unwrap();
        let list = engine.calls().unwrap();
        assert_eq!(list.calls.len(), 1);
        assert_eq!(list.problems.len(), 1);
        assert_eq!(list.calls[0].completion_tokens, 10);
        assert!(engine.call("../qboot.toml").is_err());
        let out = tempfile::tempdir().unwrap();
        let exported = engine.export_call(&log.file_name(), out.path()).unwrap();
        assert_eq!(
            fs::read_to_string(Path::new(&exported).join("001-response.json")).unwrap(),
            "{\"first\":1}"
        );
        assert_eq!(
            fs::read_to_string(Path::new(&exported).join("002-response.json")).unwrap(),
            "{\"second\":2}"
        );
        let scenario: toml::Value = toml::from_str(
            &fs::read_to_string(Path::new(&exported).join("scenario.toml")).unwrap(),
        )
        .unwrap();
        assert_eq!(scenario["call"].as_array().unwrap().len(), 2);
        assert!(engine.export_call(&log.file_name(), out.path()).is_err());
    }
}
