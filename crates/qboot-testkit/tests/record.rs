//! `record-scenario` turns call logs into a loadable mock scenario (spec/13 §3).

// Test helpers may panic on setup failure.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use qboot_model::calllog::{AttemptLog, CallLog, CallStatus};
use qboot_testkit::mock::{Fault, MockServer, Scenario};
use qboot_testkit::record::{RecordOptions, record};
use serde_json::{Value, json};

const INTERVIEWER_USER: &str = "\
# Notes
## Ignored
before the context
# Context
## Intake
A doc approvals app.
## Coverage
Vision is open.
## Intake
duplicate heading
# Task
Ask the next question.
## After
not a context slot
";

const RETRY_USER: &str = "\
# Context
## Intake
A doc approvals app.
## Coverage
Vision is open.
## Round
Second attempt.
# Task
Return the corrected JSON object only.
";

const ANALYST_USER: &str = "\
# Context
## Intake
The answers.
## Coverage
Two categories closed.
# Task
Judge the answers.
";

fn interviewer_parsed() -> Value {
    json!({
        "questions": [{"key": "tmp:1", "question": "Resume or start over?"}],
        "contradictions": [],
        "coverage_view": []
    })
}

fn analyst_parsed() -> Value {
    json!({"ready": true, "gaps": []})
}

/// A retried request as the client sends it: the original user message, the
/// invalid output, then the retry message.
fn messages(user: &str, retry: &str) -> Value {
    json!({
        "messages": [
            {"role": "system", "content": "# Context\n## SystemSlot\nignored\n# Task\n"},
            {"role": "user", "content": user},
            {"role": "assistant", "content": "{\"unexpected\": true}"},
            {"role": "user", "content": retry}
        ]
    })
}

fn attempt(n: u8, request: Value, error_code: Option<&str>, raw: &str) -> AttemptLog {
    AttemptLog {
        attempt: n,
        request,
        raw: raw.into(),
        reasoning: String::new(),
        error_code: error_code.map(str::to_string),
        error: error_code.map(|_| "rejected".into()),
        issues: Vec::new(),
        first_token_ms: Some(12),
        total_ms: 40,
        usage: None,
    }
}

fn call(
    id: &str,
    role: &str,
    started_at: &str,
    status: CallStatus,
    attempts: Vec<AttemptLog>,
    parsed: Option<Value>,
    error_code: Option<&str>,
) -> CallLog {
    CallLog {
        call_id: id.into(),
        scope: None,
        input_limit_tokens: None,
        attempt_budget: None,
        role: role.into(),
        schema: Some("question_batch".into()),
        schema_view: None,
        model: "qwen".into(),
        base_url: "http://127.0.0.1:8080/v1".into(),
        started_at: started_at.into(),
        status,
        error_code: error_code.map(str::to_string),
        attempts,
        parsed,
        total_ms: 80,
    }
}

fn write_log(dir: &Path, log: &CallLog) {
    log.write(dir).expect("write call log");
}

fn opts() -> RecordOptions {
    RecordOptions::default()
}

#[test]
fn input_admission_failures_are_not_exported_as_fake_http_model_responses() {
    for code in ["model.input_budget", "model.input_usage_unavailable"] {
        let calls = tempfile::tempdir().unwrap();
        let output = tempfile::tempdir().unwrap();
        let out = output.path().join("scenario");
        let mut log = call(
            "01BUDGET0000000000000000000",
            "implementer",
            "2026-11-08T00:00:00Z",
            CallStatus::Failed,
            vec![attempt(1, json!({"messages":[]}), Some(code), "")],
            None,
            Some(code),
        );
        log.input_limit_tokens = Some(6000);
        write_log(calls.path(), &log);
        let result = record(calls.path(), &out, &opts());
        assert!(result.is_err(), "{code}: {result:?}");
        assert!(
            !out.exists(),
            "refusal must happen before any scenario files are created"
        );
    }
}

fn record_scenario_bin() -> PathBuf {
    let mut path = std::env::current_exe().expect("test executable");
    path.pop();
    if path.ends_with("deps") {
        path.pop();
    }
    path.push("record-scenario");
    path
}

fn sample_logs(dir: &Path) {
    fs::write(dir.join("000-garbage.json"), "{not json").expect("garbage");
    fs::write(dir.join("notes.txt"), "ignore me").expect("txt");
    write_log(
        dir,
        &call(
            "01INTERVIEWER00000000000000",
            "interviewer",
            "2026-10-26T09:14:02.123Z",
            CallStatus::Ok,
            vec![
                attempt(
                    1,
                    messages(
                        INTERVIEWER_USER,
                        "# Context\n## RetrySlot\nthe retry message\n# Task\n",
                    ),
                    Some("model.schema_invalid"),
                    "{\"unexpected\": true}",
                ),
                attempt(
                    2,
                    messages(RETRY_USER, INTERVIEWER_USER),
                    None,
                    &serde_json::to_string(&interviewer_parsed()).unwrap(),
                ),
            ],
            Some(interviewer_parsed()),
            None,
        ),
    );
    write_log(
        dir,
        &call(
            "01CANCELLED0000000000000000",
            "interviewer",
            "2026-10-26T09:30:00Z",
            CallStatus::Cancelled,
            vec![attempt(
                1,
                messages(INTERVIEWER_USER, INTERVIEWER_USER),
                Some("model.cancelled"),
                "",
            )],
            None,
            Some("model.cancelled"),
        ),
    );
    write_log(
        dir,
        &call(
            "01ANALYST000000000000000000",
            "answer-analyst",
            "2026-10-26T09:40:00Z",
            CallStatus::Ok,
            vec![attempt(
                1,
                messages(ANALYST_USER, ANALYST_USER),
                None,
                &serde_json::to_string(&analyst_parsed()).unwrap(),
            )],
            Some(analyst_parsed()),
            None,
        ),
    );
}

#[tokio::test]
async fn records_attempts_slots_and_parsed_responses() {
    let calls = tempfile::tempdir().expect("calls");
    let out = tempfile::tempdir().expect("out");
    sample_logs(calls.path());

    let recorded = record(calls.path(), out.path(), &opts()).expect("record");
    assert_eq!(recorded.calls, 3);
    assert_eq!(
        recorded.files,
        vec![
            out.path().join("001-interviewer.json"),
            out.path().join("002-answer-analyst.json"),
            out.path().join("scenario.toml"),
        ]
    );

    let text = fs::read_to_string(out.path().join("scenario.toml")).unwrap();
    assert_eq!(
        text.lines().next().unwrap(),
        format!(
            "# Recorded by record-scenario from {} (3 calls).",
            calls.path().display()
        )
    );
    assert!(text.contains("[[call]]"));
    assert_eq!(text.matches("faults").count(), 1);
    assert!(text.contains("faults = [\"schema_invalid\"]"));

    let scenario = Scenario::load(out.path()).expect("load");
    assert_eq!(scenario.calls.len(), 3);
    assert_eq!(scenario.calls[0].role, "interviewer");
    assert_eq!(scenario.calls[1].role, "interviewer");
    assert_eq!(scenario.calls[2].role, "answer-analyst");
    assert_eq!(scenario.calls[0].faults, vec![Fault::SchemaInvalid]);
    assert!(scenario.calls[1].faults.is_empty());
    assert!(scenario.calls[2].faults.is_empty());
    assert_eq!(
        scenario.calls[0].assert_slots,
        vec!["Intake".to_string(), "Coverage".to_string()]
    );
    assert_eq!(
        scenario.calls[1].assert_slots,
        vec![
            "Intake".to_string(),
            "Coverage".to_string(),
            "Round".to_string()
        ]
    );
    assert_eq!(
        scenario.calls[2].assert_slots,
        vec!["Intake".to_string(), "Coverage".to_string()]
    );
    assert_eq!(scenario.calls[0].response, "001-interviewer.json");
    assert_eq!(scenario.calls[1].response, "001-interviewer.json");
    assert_eq!(scenario.calls[2].response, "002-answer-analyst.json");

    let interviewer: Value = serde_json::from_str(&scenario.calls[0].output).unwrap();
    let interviewer_again: Value = serde_json::from_str(&scenario.calls[1].output).unwrap();
    let analyst: Value = serde_json::from_str(&scenario.calls[2].output).unwrap();
    assert_eq!(interviewer, interviewer_parsed());
    assert_eq!(interviewer_again, interviewer_parsed());
    assert_eq!(analyst, analyst_parsed());
    assert!(!scenario.calls[0].output.contains("\"unexpected\""));

    let server = MockServer::start(scenario)
        .await
        .expect("mock accepts scenario");
    assert!(server.base_url().starts_with("http://127.0.0.1:"));
    assert_eq!(server.remaining(), 3);
}

#[test]
fn maps_other_error_codes_and_keeps_raw_on_failure() {
    let calls = tempfile::tempdir().expect("calls");
    let out = tempfile::tempdir().expect("out");
    let raw = "{\"not\": \"closed\"";
    write_log(
        calls.path(),
        &call(
            "01JSON0000000000000000000000",
            "spec-writer",
            "2026-10-26T08:00:00Z",
            CallStatus::Failed,
            vec![attempt(
                1,
                json!({"messages": []}),
                Some("model.json_parse"),
                raw,
            )],
            None,
            Some("model.exhausted"),
        ),
    );
    write_log(
        calls.path(),
        &call(
            "01MALFORMED00000000000000000",
            "spec-writer",
            "2026-10-26T08:01:00Z",
            CallStatus::Failed,
            vec![attempt(
                1,
                json!({"messages": [{"role": "user", "content": "no headings"}]}),
                Some("model.malformed_json"),
                "not-json",
            )],
            None,
            Some("model.malformed_json"),
        ),
    );
    write_log(
        calls.path(),
        &call(
            "01HTTP00000000000000000000000",
            "implementer",
            "2026-10-26T08:02:00Z",
            CallStatus::Failed,
            vec![attempt(1, json!({}), Some("model.http"), "")],
            None,
            Some("model.http"),
        ),
    );

    record(calls.path(), out.path(), &opts()).expect("record");
    let scenario = Scenario::load(out.path()).expect("load");
    assert_eq!(scenario.calls.len(), 3);
    assert_eq!(scenario.calls[0].faults, vec![Fault::MalformedJson]);
    assert_eq!(scenario.calls[0].output, raw);
    assert!(scenario.calls[0].assert_slots.is_empty());
    assert_eq!(scenario.calls[1].faults, vec![Fault::MalformedJson]);
    assert_eq!(scenario.calls[1].output, "not-json");
    assert_eq!(scenario.calls[2].faults, vec![Fault::Http500]);
    assert_eq!(scenario.calls[2].role, "implementer");
    assert!(scenario.calls[2].response.ends_with("-implementer.json"));
}

#[test]
fn filters_by_since_and_role() {
    let calls = tempfile::tempdir().expect("calls");
    let out = tempfile::tempdir().expect("out");
    for (id, role, at) in [
        ("01A", "interviewer", "2026-10-26T09:00:00Z"),
        ("01B", "interviewer", "2026-10-26T10:00:00.500Z"),
        ("01C", "answer-analyst", "2026-10-26T10:00:00Z"),
        ("01D", "answer-analyst", "2026-10-26T11:00:00+01:00"),
        ("01E", "spec-writer", "2026-10-26T00:30:00+01:00"),
        ("01F", "spec-writer", "2026-10-26T01:30:00+01:00"),
    ] {
        write_log(
            calls.path(),
            &call(
                id,
                role,
                at,
                CallStatus::Ok,
                vec![attempt(1, messages(ANALYST_USER, ANALYST_USER), None, "{}")],
                Some(json!({})),
                None,
            ),
        );
    }
    write_log(
        calls.path(),
        &call(
            "01BADTIME",
            "interviewer",
            "not-a-date",
            CallStatus::Ok,
            vec![attempt(1, messages(ANALYST_USER, ANALYST_USER), None, "{}")],
            Some(json!({})),
            None,
        ),
    );

    let since = RecordOptions {
        since: Some("2026-10-26T10:00:00Z".into()),
        ..opts()
    };
    let out_since = out.path().join("since");
    let recorded = record(calls.path(), &out_since, &since).expect("since");
    let scenario = Scenario::load(&out_since).unwrap();
    let roles: Vec<_> = scenario
        .calls
        .iter()
        .map(|call| call.role.as_str())
        .collect();
    // File names share a one-second stamp, so `answer-analyst` sorts before
    // `interviewer`. 11:00+01:00 is 10:00Z. 00:30+01:00 is the previous UTC
    // day, and the unparseable stamp is skipped.
    assert_eq!(
        roles,
        vec!["answer-analyst", "interviewer", "answer-analyst"]
    );
    assert_eq!(recorded.calls, 3);

    let day = RecordOptions {
        since: Some("2026-10-26T00:00:00Z".into()),
        roles: vec!["spec-writer".into()],
        ..opts()
    };
    let out_role = out.path().join("role");
    record(calls.path(), &out_role, &day).expect("role");
    let scenario = Scenario::load(&out_role).unwrap();
    assert_eq!(scenario.calls.len(), 1);
    assert_eq!(scenario.calls[0].role, "spec-writer");
    assert_eq!(scenario.calls[0].response, "001-spec-writer.json");

    let err = record(
        calls.path(),
        &out.path().join("bad-since"),
        &RecordOptions {
            since: Some("yesterday".into()),
            ..opts()
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("RFC 3339"), "{err}");
}

#[test]
fn refuses_to_overwrite_unless_asked() {
    let calls = tempfile::tempdir().expect("calls");
    let out = tempfile::tempdir().expect("out");
    sample_logs(calls.path());
    record(calls.path(), out.path(), &opts()).expect("first");
    fs::write(out.path().join("scenario.toml"), "keep me\n").unwrap();

    let err = record(calls.path(), out.path(), &opts()).unwrap_err();
    assert!(err.to_string().contains("already exists"), "{err}");
    assert_eq!(
        fs::read_to_string(out.path().join("scenario.toml")).unwrap(),
        "keep me\n"
    );

    let recorded = record(
        calls.path(),
        out.path(),
        &RecordOptions {
            overwrite: true,
            ..opts()
        },
    )
    .expect("overwrite");
    assert_eq!(recorded.calls, 3);
    let text = fs::read_to_string(out.path().join("scenario.toml")).unwrap();
    assert!(text.starts_with("# Recorded by record-scenario from "));
    assert!(Scenario::load(out.path()).is_ok());
}

#[test]
fn cli_prints_count_and_honours_flags() {
    let calls = tempfile::tempdir().expect("calls");
    let out = tempfile::tempdir().expect("out");
    sample_logs(calls.path());
    let bin = record_scenario_bin();
    let scenario = out.path().join("scenario.toml");

    let filtered = Command::new(&bin)
        .args([
            "--calls",
            calls.path().to_str().unwrap(),
            "--out",
            out.path().to_str().unwrap(),
            "--since",
            "2026-10-26T09:14:02Z",
            "--role",
            "answer-analyst",
        ])
        .output()
        .expect("run");
    assert!(filtered.status.success(), "{filtered:?}");
    let stdout = String::from_utf8(filtered.stdout).unwrap();
    assert_eq!(
        stdout.trim(),
        format!("recorded 1 calls into {}", scenario.display())
    );
    let scenario_file = Scenario::load(out.path()).unwrap();
    assert_eq!(scenario_file.calls.len(), 1);
    assert_eq!(scenario_file.calls[0].role, "answer-analyst");

    let refused = Command::new(&bin)
        .args([
            "--calls",
            calls.path().to_str().unwrap(),
            "--out",
            out.path().to_str().unwrap(),
        ])
        .output()
        .expect("run");
    assert!(!refused.status.success());
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(stderr.contains("already exists"), "{stderr}");

    let replaced = Command::new(&bin)
        .args([
            "--calls",
            calls.path().to_str().unwrap(),
            "--out",
            out.path().to_str().unwrap(),
            "--overwrite",
        ])
        .output()
        .expect("run");
    assert!(replaced.status.success(), "{replaced:?}");
    let stdout = String::from_utf8(replaced.stdout).unwrap();
    assert_eq!(
        stdout.trim(),
        format!("recorded 3 calls into {}", scenario.display())
    );
}
