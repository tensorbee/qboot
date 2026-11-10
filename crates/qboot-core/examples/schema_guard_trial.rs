//! Developer-scoped Qwen coding probe using qboot's exact-edit or whole-file schema.
//! Does not execute a qboot plan, apply edits or confer managed-project authority.
use qboot_model::{
    AttemptBudget, CallLimits, Capabilities, ChatRequest, Client, EventSink, Issue, ModelConfig,
    SchemaStore, SemanticValidator, ServerProfile,
};
use serde_json::{Value, json};
use std::{io::Write, path::Path, sync::Arc};
use tokio_util::sync::CancellationToken;

struct Scope {
    source: Value,
    whole_file: bool,
}
impl SemanticValidator<Value> for Scope {
    fn validate(&self, value: &Value) -> Vec<Issue> {
        if self.whole_file {
            let prefix = self.source["readonly_prefix"].as_str();
            let good = prefix.is_some_and(|p| !p.is_empty())
                && value.get("dispute").is_none()
                && value.get("edits").is_none()
                && value["files"].as_array().is_some_and(|files| {
                    files.len() == 1
                        && files[0]["path"] == self.source["path"]
                        && files[0]["content"].as_str().is_some_and(|content| {
                            content.starts_with(prefix.unwrap_or_default())
                                && Some(content) != self.source["original_source"].as_str()
                        })
                });
            return if good {
                vec![]
            } else {
                vec![Issue::new(
                    "/files",
                    "Return one complete changed file for the exact path, preserving the entire readonly prefix; no dispute or edits.",
                )]
            };
        }
        let edits = value["edits"].as_array();
        let good = edits.is_some_and(|edits| {
            edits.len() == 1 && {
                let edit = &edits[0];
                edit["path"] == self.source["path"]
                    && edit["source_sha256"] == self.source["source_sha256"]
                    && edit["replacements"].as_array().is_some_and(|r| {
                        r.len() == 1
                            && r[0]["old"] == self.source["old"]
                            && r[0]["new"] != r[0]["old"]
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
    let whole_file = match input["output_protocol"].as_str() {
        None | Some("exact_edits") => false,
        Some("whole_file") => true,
        _ => return Err("unknown developer output protocol".into()),
    };
    if whole_file
        && input["scope"]["readonly_prefix"]
            .as_str()
            .is_none_or(str::is_empty)
    {
        return Err("whole-file probe needs its explicit readonly prefix".into());
    }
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
        schema: Some(
            if whole_file {
                "code_change"
            } else {
                "code_change_exact"
            }
            .into(),
        ),
        temperature: 0.2,
        max_tokens: 1800,
    };
    let result = client
        .chat_json_with_attempt_budget::<Value>(
            request,
            &Scope {
                source: input["scope"].clone(),
                whole_file,
            },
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whole_file_probe_preserves_readonly_prefix_and_exact_single_path() {
        let scope = Scope {
            whole_file: true,
            source: json!({
                "path":"src/frame.rs", "readonly_prefix":"/// Opaque contract\n",
                "original_source":"/// Opaque contract\nfn frame() {}\n"
            }),
        };
        let good = json!({"files":[{"path":"src/frame.rs", "content":"/// Opaque contract\nfn frame() { changed(); }"}]});
        assert!(scope.validate(&good).is_empty());
        for bad in [
            json!({"files":[{"path":"src/other.rs","content":good["files"][0]["content"]}]}),
            json!({"files":[{"path":"src/frame.rs","content":"/// Changed contract\nfn frame() { changed(); }"}]}),
            json!({"files":[good["files"][0].clone(),good["files"][0].clone()]}),
            json!({"files":[{"path":"src/frame.rs","content":scope.source["original_source"]}]}),
            json!({"files":good["files"],"edits":[]}),
            json!({"files":good["files"],"dispute":{}}),
        ] {
            assert!(
                !scope.validate(&bad).is_empty(),
                "Reject altered scope: {bad}"
            );
        }
    }
    #[test]
    fn exact_probe_still_refuses_a_missing_terminal_lf() {
        let scope = Scope {
            whole_file: false,
            source: json!({"path":"src/frame.rs","source_sha256":"a","old":"original\n"}),
        };
        let mut value = json!({"edits":[{"path":"src/frame.rs","source_sha256":"a","replacements":[{"old":"original","new":"changed"}]}]});
        assert!(!scope.validate(&value).is_empty());
        value["edits"][0]["replacements"][0]["old"] = "original\n".into();
        assert!(scope.validate(&value).is_empty());
    }
}
