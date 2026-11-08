//! Turn model call logs into a mock scenario (spec/13 §3).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use qboot_model::calllog::{CallLog, CallStatus};
use serde::Serialize;
use serde_json::Value;

/// Options for turning call logs into a scenario.
#[derive(Debug, Clone, Default)]
pub struct RecordOptions {
    /// Only calls whose `started_at` (RFC 3339) is >= this, when set.
    pub since: Option<String>,
    /// Only these roles, when non-empty.
    pub roles: Vec<String>,
    /// Replace an existing `scenario.toml` in the output directory.
    pub overwrite: bool,
}

/// What was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    /// `[[call]]` entries written into the scenario.
    pub calls: usize,
    /// Response files in scenario order, then `scenario.toml`.
    pub files: Vec<PathBuf>,
}

/// Read every `*.json` CallLog in `calls_dir` (sorted by file name, which is
/// chronological), and write `out_dir/scenario.toml` plus one response file per
/// recorded call: `NNN-<role>.json` (NNN = 001, 002, … in order of the scenario).
pub fn record(calls_dir: &Path, out_dir: &Path, opts: &RecordOptions) -> Result<Recorded> {
    let scenario_path = out_dir.join("scenario.toml");
    if scenario_path.exists() && !opts.overwrite {
        bail!(
            "{} already exists; set overwrite to replace it",
            scenario_path.display()
        );
    }
    let since = match &opts.since {
        Some(text) => {
            Some(parse_rfc3339(text).with_context(|| format!("since is not RFC 3339: {text}"))?)
        }
        None => None,
    };

    let mut paths = Vec::new();
    for entry in
        fs::read_dir(calls_dir).with_context(|| format!("reading {}", calls_dir.display()))?
    {
        let entry = entry.with_context(|| format!("reading {}", calls_dir.display()))?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("json") && path.is_file() {
            paths.push(path);
        }
    }
    paths.sort();

    let mut kept = Vec::new();
    for path in paths {
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) => {
                eprintln!("record-scenario: skipping {}: {err}", path.display());
                continue;
            }
        };
        let log: CallLog = match serde_json::from_str(&text) {
            Ok(log) => log,
            Err(err) => {
                eprintln!("record-scenario: skipping {}: {err}", path.display());
                continue;
            }
        };
        if log.status == CallStatus::Cancelled {
            continue;
        }
        if !opts.roles.is_empty() && !opts.roles.iter().any(|role| role == &log.role) {
            continue;
        }
        if let Some(since_ns) = since {
            match parse_rfc3339(&log.started_at) {
                Some(started) if started >= since_ns => {}
                Some(_) => continue,
                None => {
                    eprintln!(
                        "record-scenario: skipping {}: started_at is not RFC 3339",
                        path.display()
                    );
                    continue;
                }
            }
        }
        if !log.attempts.is_empty() {
            if log.attempts.iter().any(|attempt| {
                matches!(
                    attempt.error_code.as_deref(),
                    Some("model.input_budget" | "model.input_usage_unavailable")
                )
            }) {
                bail!(
                    "{} stopped at input admission; keep its original call log for diagnostics. No model-response scenario was written.",
                    path.display()
                );
            }
            kept.push(log);
        }
    }

    fs::create_dir_all(out_dir).with_context(|| format!("creating {}", out_dir.display()))?;

    let mut files = Vec::new();
    let mut calls = Vec::new();
    for log in &kept {
        let file_name = format!("{:03}-{}.json", files.len() + 1, log.role);
        let path = out_dir.join(&file_name);
        let body = response_body(log);
        fs::write(&path, &body).with_context(|| format!("writing {}", path.display()))?;
        for attempt in &log.attempts {
            calls.push(ScenarioCall {
                role: log.role.clone(),
                response: file_name.clone(),
                assert_slots: assert_slots(&attempt.request),
                faults: faults_for(attempt.error_code.as_deref()),
            });
        }
        files.push(path);
    }

    let call_count = calls.len();
    let body =
        toml::to_string(&ScenarioFile { call: calls }).context("serializing scenario.toml")?;
    let mut text = format!(
        "# Recorded by record-scenario from {} ({call_count} calls).\n",
        calls_dir.display()
    );
    text.push_str(&body);
    if !text.ends_with('\n') {
        text.push('\n');
    }
    fs::write(&scenario_path, text)
        .with_context(|| format!("writing {}", scenario_path.display()))?;
    files.push(scenario_path);

    Ok(Recorded {
        calls: call_count,
        files,
    })
}

#[derive(Serialize)]
struct ScenarioFile {
    call: Vec<ScenarioCall>,
}

#[derive(Serialize)]
struct ScenarioCall {
    role: String,
    response: String,
    assert_slots: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    faults: Vec<String>,
}

/// Pretty-printed `parsed` when the call succeeded, otherwise the last raw text.
fn response_body(log: &CallLog) -> String {
    if log.status == CallStatus::Ok
        && let Some(parsed) = &log.parsed
    {
        let mut text = serde_json::to_string_pretty(parsed).unwrap_or_else(|_| parsed.to_string());
        if !text.ends_with('\n') {
            text.push('\n');
        }
        return text;
    }
    log.attempts
        .last()
        .map(|attempt| attempt.raw.clone())
        .unwrap_or_default()
}

/// `model.schema_invalid` → schema_invalid; `model.reasoning_exhausted` →
/// reasoning_exhausted; a code containing `json` →
/// malformed_json; any other error → http_500; success → no fault.
fn faults_for(code: Option<&str>) -> Vec<String> {
    let Some(code) = code else {
        return Vec::new();
    };
    if code == "model.schema_invalid" {
        vec!["schema_invalid".into()]
    } else if code == "model.reasoning_exhausted" {
        vec!["reasoning_exhausted".into()]
    } else if code == "model.malformed_json" || code.contains("json") {
        vec!["malformed_json".into()]
    } else {
        vec!["http_500".into()]
    }
}

/// `##` headings under `# Context` in the first user message (the one the
/// mock checks; retries append theirs after it), until `# Task`.
fn assert_slots(request: &Value) -> Vec<String> {
    let Some(content) = first_user_content(request) else {
        return Vec::new();
    };
    let mut slots = Vec::new();
    let mut in_context = false;
    for line in content.lines() {
        let line = line.trim();
        if !in_context {
            if line == "# Context" {
                in_context = true;
            }
            continue;
        }
        if line == "# Task" {
            break;
        }
        let Some(name) = line.strip_prefix("## ") else {
            continue;
        };
        let name = name.trim();
        if !name.is_empty() && !slots.iter().any(|slot| slot == name) {
            slots.push(name.to_string());
        }
    }
    slots
}

fn first_user_content(request: &Value) -> Option<&str> {
    request
        .get("messages")?
        .as_array()?
        .iter()
        .find(|message| message.get("role").and_then(Value::as_str) == Some("user"))?
        .get("content")?
        .as_str()
}

/// UTC nanoseconds since the Unix epoch, for ordering RFC 3339 timestamps.
fn parse_rfc3339(text: &str) -> Option<i128> {
    time::OffsetDateTime::parse(text.trim(), &time::format_description::well_known::Rfc3339)
        .ok()
        .map(time::OffsetDateTime::unix_timestamp_nanos)
}
