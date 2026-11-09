//! Stable audit logs for Calls-screen fixtures, generated through the real reader.
use qboot_model::{
    calllog::{AttemptLog, CallLog, CallStatus},
    client::Usage,
};
use std::path::Path;

pub fn write(root: &Path) -> std::io::Result<()> {
    let attempt = |n, raw: &str, invalid: bool| AttemptLog {
        attempt: n,
        request: serde_json::json!({"model":"qwen","messages":[{"role":"system","content":"Ask one design question."},{"role":"user","content":"# Context\n## Intake\nA pilot onboarding app.\n# Task\nAsk the next vision question."}]}),
        raw: raw.into(),
        reasoning: "Check what is still unknown before asking.".into(),
        error_code: invalid.then(|| "model.json_parse".into()),
        error: invalid.then(|| "expected a JSON object".into()),
        issues: vec![],
        first_token_ms: Some(500),
        total_ms: 4000,
        usage: Some(Usage {
            prompt_tokens: 1200,
            completion_tokens: 160,
            estimated: false,
        }),
    };
    CallLog {
        call_id: "01M60000000000000000000000".into(),
        scope: None,
        input_limit_tokens: None,
        attempt_budget: None,
        role: "interviewer".into(),
        schema: Some("question_batch".into()),
        schema_view: None,
        model: "qwen".into(),
        base_url: "http://127.0.0.1:11434/v1".into(),
        started_at: "2026-10-27T09:30:00Z".into(),
        status: CallStatus::Ok,
        error_code: None,
        attempts: vec![
            attempt(1, "not valid JSON", true),
            attempt(2, "{\"questions\": []}", false),
        ],
        parsed: Some(serde_json::json!({"questions":[]})),
        total_ms: 8000,
    }
    .write(&root.join(".qboot/log/calls"))?;
    Ok(())
}
