//! Developer-scoped Qwen coding probe using qboot's client and exact-edit schema.
//! Does not execute a qboot plan, apply edits or confer managed-project authority.
use qboot_model::{
    AttemptBudget, CallLimits, Capabilities, ChatRequest, Client, EventSink, Issue, ModelConfig,
    SchemaStore, SemanticValidator, ServerProfile,
};
use serde_json::{Value, json};
use std::{io::Write, path::Path, sync::Arc};
use tokio_util::sync::CancellationToken;

struct Scope(Value);
impl SemanticValidator<Value> for Scope {
    fn validate(&self, value: &Value) -> Vec<Issue> {
        let edits = value["edits"].as_array();
        let good = edits.is_some_and(|edits| {
            edits.len() == 1 && {
                let edit = &edits[0];
                edit["path"] == self.0["path"]
                    && edit["source_sha256"] == self.0["source_sha256"]
                    && edit["replacements"].as_array().is_some_and(|r| {
                        r.len() == 1 && r[0]["old"] == self.0["old"] && r[0]["new"] != r[0]["old"]
                    })
            }
        }) && value.get("dispute").is_none()
            && value
                .get("files")
                .is_none_or(|files| files.as_array().is_some_and(Vec::is_empty));
        if good {
            vec![]
        } else {
            vec![Issue::new(
                "/edits",
                "Return one exact scoped replacement with the supplied file path/hash and full old text; no files, dispute or other edits.",
            )]
        }
    }
}
fn save(path: &Path, value: &Value) -> Result<(), Box<dyn std::error::Error>> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(serde_json::to_string_pretty(value)?.as_bytes())?;
    file.sync_all()?;
    Ok(())
}
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let out = std::path::PathBuf::from(
        args.next()
            .ok_or("existing fresh diagnostic output directory required")?,
    );
    if args.next().is_some() {
        return Err("only one output directory is accepted".into());
    }
    let input: Value = serde_json::from_slice(&std::fs::read(out.join("input.json"))?)?;
    let mut config = ModelConfig {
        server: ServerProfile::Ollama,
        base_url: "http://127.0.0.1:11434/v1".into(),
        name: "qwen3.8:27b".into(),
        max_retries: 1,
        ..Default::default()
    };
    config
        .extra_body
        .insert("reasoning_effort".into(), json!("none"));
    let client = Client::new(
        config,
        Capabilities::for_profile(ServerProfile::Ollama),
        Arc::new(SchemaStore::builtin()?),
    )?
    .with_log_dir(out.join("calls"));
    // Manual independent-review feedback can consume only a recorded remainder.
    // The model client also clamps this to its unchanged configured ceilings.
    let configured = client.attempt_budget();
    let budget: AttemptBudget = input
        .get("attempt_budget")
        .map(|v| serde_json::from_value(v.clone()))
        .transpose()?
        .unwrap_or(configured);
    if budget.output_attempts > configured.output_attempts
        || budget.transport_retries > configured.transport_retries
    {
        return Err("diagnostic remaining attempts cannot exceed original client ceilings".into());
    }
    let request = ChatRequest {
        role: "implementer".into(),
        system: input["system"].as_str().ok_or("missing system")?.into(),
        user: input["task"].to_string(),
        schema: Some("code_change_exact".into()),
        temperature: 0.2,
        max_tokens: 1800,
    };
    let result = client
        .chat_json_with_attempt_budget::<Value>(
            request,
            &Scope(input["scope"].clone()),
            &EventSink::none(),
            CancellationToken::new(),
            CallLimits {
                scope: Some(
                    input["scope_id"]
                        .as_str()
                        .unwrap_or("developer-schema-guard-only"),
                ),
                input_tokens: Some(6000),
            },
            budget,
        )
        .await;
    match result {
        Ok(result) => save(
            &out.join("outcome.json"),
            &json!({"candidate":result.value,"call_id":result.call_id.0,"usage":result.usage,"output_attempts":result.attempts,"transport_retries":result.transport_retries,"scope":"Developer-scoped JSON coding response only. Not Engine plan execution, reviewed acceptance or authority. Primary review and frozen tests still required."}),
        )?,
        Err(error) => save(
            &out.join("outcome.json"),
            &json!({"error":error.to_string(),"code":error.code()}),
        )?,
    }
    Ok(())
}
