//! Capability probe (spec/02 §8): what the configured server really supports.
//! Each check reports as it finishes so Doctor can fill in live.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::capabilities::{Capabilities, ReasoningMode, StructuredOutput};
use crate::client::{Client, RetryPolicy, TextChat};
use crate::config::{ModelConfig, ServerProfile};
use crate::error::ModelError;
use crate::schema::SchemaStore;

/// Per-check timeout (spec/02 §8).
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum CheckId {
    Reachable,
    Model,
    Response,
    StructuredOutput,
    Reasoning,
    Context,
    Tokenize,
}

impl CheckId {
    pub const ALL: [CheckId; 7] = [
        CheckId::Reachable,
        CheckId::Model,
        CheckId::Response,
        CheckId::StructuredOutput,
        CheckId::Reasoning,
        CheckId::Context,
        CheckId::Tokenize,
    ];

    pub fn title(self) -> &'static str {
        match self {
            CheckId::Reachable => "Server reachable",
            CheckId::Model => "Model available",
            CheckId::Response => "Model responds",
            CheckId::StructuredOutput => "Structured output",
            CheckId::Reasoning => "Reasoning",
            CheckId::Context => "Context length",
            CheckId::Tokenize => "Token counting",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum CheckStatus {
    Running,
    Pass,
    Warn,
    Fail,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub id: CheckId,
    pub status: CheckStatus,
    /// One line shown on the right of the check.
    pub detail: String,
    /// How to fix a warning or failure, when known (copyable text).
    pub fix: Option<String>,
    pub elapsed_ms: u64,
}

impl Check {
    fn new(id: CheckId, status: CheckStatus, detail: impl Into<String>) -> Check {
        Check {
            id,
            status,
            detail: detail.into(),
            fix: None,
            elapsed_ms: 0,
        }
    }

    fn fix(mut self, fix: impl Into<String>) -> Check {
        self.fix = Some(fix.into());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProbeReport {
    pub checks: Vec<Check>,
    pub capabilities: Capabilities,
    /// Models the server lists.
    pub models: Vec<String>,
    /// Server version when the server reports one (Ollama).
    pub server_version: Option<String>,
}

impl ProbeReport {
    pub fn passed(&self) -> bool {
        self.checks
            .iter()
            .all(|c| matches!(c.status, CheckStatus::Pass | CheckStatus::Warn))
    }
}

/// Detect the server behind `cfg.base_url` (spec/02 §1).
pub async fn detect(client: &Client, cfg: &ModelConfig) -> (ServerProfile, Option<String>) {
    let root = cfg.root_url();
    let short = Duration::from_secs(5);
    if let Ok(v) = client.get_json(&format!("{root}/api/version"), short).await
        && let Some(version) = v["version"].as_str()
    {
        return (ServerProfile::Ollama, Some(version.to_string()));
    }
    if let Ok(v) = client.get_json(&format!("{root}/props"), short).await
        && v.get("default_generation_settings").is_some()
    {
        return (ServerProfile::LlamaCpp, None);
    }
    (ServerProfile::Generic, None)
}

/// Run every check in order. `progress` sees each check as `Running`, then
/// finished. Never fails: problems become failed checks.
pub async fn probe(
    cfg: &ModelConfig,
    schemas: Arc<SchemaStore>,
    policy: RetryPolicy,
    progress: &(dyn Fn(&Check) + Send + Sync),
    cancel: CancellationToken,
) -> ProbeReport {
    let mut checks: Vec<Check> = Vec::new();
    let report = |check: Check, checks: &mut Vec<Check>| {
        progress(&check);
        checks.push(check);
    };
    let running = |id: CheckId| progress(&Check::new(id, CheckStatus::Running, ""));
    let mut caps = Capabilities::for_profile(ServerProfile::Generic);
    caps.context_tokens_configured = cfg.context_tokens;

    // Probing uses the configured client but never the profile defaults.
    let probe_cfg = ModelConfig {
        first_token_timeout_s: cfg.first_token_timeout_s.max(CHECK_TIMEOUT.as_secs()),
        ..cfg.clone()
    };
    let client = match Client::with_policy(probe_cfg.clone(), caps.clone(), schemas, policy) {
        Ok(c) => c,
        Err(e) => {
            report(
                Check::new(CheckId::Reachable, CheckStatus::Fail, e.to_string()),
                &mut checks,
            );
            return finish(checks, caps, Vec::new(), None, progress);
        }
    };

    // 0–1. Reachable, and which server it is.
    running(CheckId::Reachable);
    let started = Instant::now();
    let models: Vec<String> = match client
        .get_json(&format!("{}/models", base(cfg)), CHECK_TIMEOUT)
        .await
    {
        Ok(v) => v["data"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|m| m["id"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        Err(e) => {
            let check = Check::new(CheckId::Reachable, CheckStatus::Fail, short_error(&e))
                .fix(start_fix(cfg.server, cfg));
            report(timed(check, started), &mut checks);
            return finish(checks, caps, Vec::new(), None, progress);
        }
    };
    let (detected, version) = detect(&client, cfg).await;
    let server = if cfg.server == ServerProfile::Auto {
        detected
    } else {
        cfg.server
    };
    caps = Capabilities {
        context_tokens_configured: cfg.context_tokens,
        ..Capabilities::for_profile(server)
    };
    let host = base(cfg)
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_end_matches("/v1")
        .to_string();
    let name = match (&version, detected) {
        (Some(v), ServerProfile::Ollama) => format!("Ollama {v}"),
        (_, p) => p.label().to_string(),
    };
    let mut reach = Check::new(
        CheckId::Reachable,
        CheckStatus::Pass,
        format!("{name} at {host}"),
    );
    if cfg.server != ServerProfile::Auto
        && detected != ServerProfile::Generic
        && detected != cfg.server
    {
        reach.status = CheckStatus::Warn;
        reach.detail = format!(
            "configured as {}, but this looks like {}",
            cfg.server.label(),
            detected.label()
        );
        reach.fix = Some(format!(
            "Set Server to \"{}\" or \"Detect automatically\" in Settings › Model.",
            detected.label()
        ));
    }
    report(timed(reach, started), &mut checks);

    // 1b. Model listed.
    running(CheckId::Model);
    caps.model_listed = models.iter().any(|m| m == &cfg.name);
    let model_check = if caps.model_listed {
        Check::new(CheckId::Model, CheckStatus::Pass, cfg.name.clone())
    } else if models.is_empty() {
        Check::new(
            CheckId::Model,
            CheckStatus::Fail,
            "the server lists no models",
        )
        .fix(pull_fix(server, &cfg.name))
    } else {
        let suggestion = models
            .iter()
            .find(|m| m.to_lowercase().contains("qwen"))
            .or(models.first())
            .cloned()
            .unwrap_or_default();
        Check::new(
            CheckId::Model,
            CheckStatus::Fail,
            format!("\"{}\" is not one of: {}", cfg.name, models.join(", ")),
        )
        .fix(format!(
            "Set Model to \"{suggestion}\" in Settings › Model, or {}",
            pull_fix(server, &cfg.name)
        ))
    };
    let model_ok = model_check.status == CheckStatus::Pass;
    report(model_check, &mut checks);
    if !model_ok {
        for id in [
            CheckId::Response,
            CheckId::StructuredOutput,
            CheckId::Reasoning,
            CheckId::Context,
        ] {
            report(
                Check::new(id, CheckStatus::Skipped, "needs an available model"),
                &mut checks,
            );
        }
        report(
            tokenize_check(&client, cfg, server, &mut caps).await,
            &mut checks,
        );
        return finish(checks, caps, models, version, progress);
    }

    // 2. A tiny call: latency and speed (allows for the model loading).
    running(CheckId::Response);
    let started = Instant::now();
    let tiny = client
        .chat_text(
            "doctor",
            "You are a test endpoint.",
            "Reply with exactly the word OK.",
            1024,
            None,
            &cancel,
        )
        .await;
    let tiny = match tiny {
        Ok(t) => t,
        Err(e) => {
            let check = Check::new(CheckId::Response, CheckStatus::Fail, short_error(&e))
                .fix(response_fix(&e, server));
            report(timed(check, started), &mut checks);
            for id in [
                CheckId::StructuredOutput,
                CheckId::Reasoning,
                CheckId::Context,
            ] {
                report(
                    Check::new(id, CheckStatus::Skipped, "needs a responding model"),
                    &mut checks,
                );
            }
            report(
                tokenize_check(&client, cfg, server, &mut caps).await,
                &mut checks,
            );
            return finish(checks, caps, models, version, progress);
        }
    };
    caps.first_token_ms = tiny.first_token_ms;
    caps.tokens_per_second = speed(&tiny);
    let detail = match (tiny.first_token_ms, caps.tokens_per_second) {
        (Some(ms), Some(tps)) => format!("first token {} · {tps:.0} tok/s", format_ms(ms)),
        (Some(ms), None) => format!("first token {}", format_ms(ms)),
        _ => "responded".to_string(),
    };
    report(
        timed(
            Check::new(CheckId::Response, CheckStatus::Pass, detail),
            started,
        ),
        &mut checks,
    );

    // 3. Structured output.
    running(CheckId::StructuredOutput);
    let started = Instant::now();
    let schema = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["answer", "count"],
        "properties": {"answer": {"type": "string"}, "count": {"type": "integer"}}
    });
    let rf = json!({"type": "json_schema", "json_schema": {"name": "probe", "strict": true, "schema": schema}});
    let structured = client
        .chat_text(
            "doctor",
            "Answer in JSON.",
            "Return an object with answer = \"ok\" and count = 2.",
            1024,
            Some(rf),
            &cancel,
        )
        .await;
    let native = match &structured {
        Ok(t) => crate::extract::parse_json(&t.content)
            .ok()
            .is_some_and(|v| v["answer"].is_string() && v["count"].is_i64()),
        Err(_) => false,
    };
    caps.structured_output = if native {
        StructuredOutput::Native
    } else {
        StructuredOutput::PromptOnly
    };
    let check = if native {
        Check::new(
            CheckId::StructuredOutput,
            CheckStatus::Pass,
            "native (JSON schema enforced by the server)",
        )
    } else {
        Check::new(
            CheckId::StructuredOutput,
            CheckStatus::Warn,
            "prompt-only: the schema goes in the prompt and qboot validates the output",
        )
    };
    report(timed(check, started), &mut checks);

    // 4. Reasoning (from the tiny call).
    running(CheckId::Reasoning);
    caps.reasoning = tiny.reasoning_mode;
    let detail = match tiny.reasoning_mode {
        ReasoningMode::Separate => "separate field (kept out of the output)",
        ReasoningMode::Inline => "inline <think> blocks (stripped from the output)",
        ReasoningMode::None => "none",
    };
    report(
        Check::new(CheckId::Reasoning, CheckStatus::Pass, detail),
        &mut checks,
    );

    // 5. Context.
    running(CheckId::Context);
    let started = Instant::now();
    let context = context_check(&client, cfg, server, &mut caps, &cancel).await;
    report(timed(context, started), &mut checks);

    // 6. Token counting.
    running(CheckId::Tokenize);
    report(
        tokenize_check(&client, cfg, server, &mut caps).await,
        &mut checks,
    );

    finish(checks, caps, models, version, progress)
}

async fn context_check(
    client: &Client,
    cfg: &ModelConfig,
    server: ServerProfile,
    caps: &mut Capabilities,
    cancel: &CancellationToken,
) -> Check {
    let configured = cfg.context_tokens;
    match server {
        ServerProfile::Ollama => {
            let ps = client
                .get_json(&format!("{}/api/ps", cfg.root_url()), CHECK_TIMEOUT)
                .await;
            let served = ps.ok().and_then(|v| {
                v["models"].as_array().and_then(|models| {
                    models
                        .iter()
                        .find(|m| m["name"] == cfg.name.as_str() || m["model"] == cfg.name.as_str())
                        .and_then(|m| m["context_length"].as_u64())
                        .map(|n| n as u32)
                })
            });
            caps.context_served = served;
            match served {
                Some(n) if n >= configured => {
                    caps.context_verified = true;
                    Check::new(
                        CheckId::Context,
                        CheckStatus::Pass,
                        format!("Ollama serves {} tokens; qboot uses {}", thousands(n), thousands(configured)),
                    )
                }
                Some(n) => Check::new(
                    CheckId::Context,
                    CheckStatus::Fail,
                    format!(
                        "Ollama serves only {} tokens but qboot is set to {}: long prompts would be cut silently",
                        thousands(n),
                        thousands(configured)
                    ),
                )
                .fix(format!(
                    "Set Context to {n} in Settings › Model, or restart Ollama with OLLAMA_CONTEXT_LENGTH={configured}"
                )),
                None => Check::new(
                    CheckId::Context,
                    CheckStatus::Warn,
                    "could not read the served context from Ollama (/api/ps)",
                ),
            }
        }
        ServerProfile::LlamaCpp => recall_check(client, cfg, caps, cancel).await,
        _ => Check::new(
            CheckId::Context,
            CheckStatus::Warn,
            format!("not verifiable on this server; assuming {} tokens", thousands(configured)),
        )
        .fix("Some servers cut long prompts silently. Make sure the server's context is at least the Context set in Settings › Model."),
    }
}

/// llama.cpp: a prompt of 0.8 × context with a code at the very start; the model
/// must repeat the code (spec/02 §8 step 5).
async fn recall_check(
    client: &Client,
    cfg: &ModelConfig,
    caps: &mut Capabilities,
    cancel: &CancellationToken,
) -> Check {
    let target = (cfg.context_tokens as f32 * 0.8) as u32;
    let code: String = ulid::Ulid::generate()
        .to_string()
        .chars()
        .skip(18)
        .take(8)
        .collect();
    let filler = "The archive holds routine records with nothing to report. ";
    let head = format!("The secret code is {code}. Remember it.\n\n");
    let probe_len = client.count_tokens(filler).await.tokens.max(1);
    let base_len = client.count_tokens(&head).await.tokens;
    let repeats = target.saturating_sub(base_len) / probe_len;
    let mut prompt = head;
    prompt.push_str(&filler.repeat(repeats as usize));
    prompt.push_str("\n\nWhat is the secret code? Reply with the code only.");
    let reply = client
        .chat_text(
            "doctor",
            "You recall facts from the text.",
            &prompt,
            256,
            None,
            cancel,
        )
        .await;
    match reply {
        Ok(t) if t.content.contains(&code) => {
            caps.context_verified = true;
            Check::new(
                CheckId::Context,
                CheckStatus::Pass,
                format!("recalled a code from {} tokens back", thousands(target)),
            )
        }
        Ok(_) => Check::new(
            CheckId::Context,
            CheckStatus::Fail,
            format!(
                "the model lost text {} tokens back: the server's context is smaller than {}",
                thousands(target),
                thousands(cfg.context_tokens)
            ),
        )
        .fix(format!("Start llama-server with -c {}", cfg.context_tokens)),
        Err(e) => Check::new(CheckId::Context, CheckStatus::Warn, short_error(&e)),
    }
}

async fn tokenize_check(
    client: &Client,
    cfg: &ModelConfig,
    server: ServerProfile,
    caps: &mut Capabilities,
) -> Check {
    if server == ServerProfile::Ollama {
        caps.tokenize = false;
        return Check::new(
            CheckId::Tokenize,
            CheckStatus::Pass,
            "estimated (Ollama has no tokenizer endpoint); shown with ~",
        );
    }
    let exact = client
        .post_json(
            &format!("{}/tokenize", cfg.root_url()),
            &json!({"content": "hello world"}),
            CHECK_TIMEOUT,
        )
        .await
        .ok()
        .is_some_and(|v| v["tokens"].is_array());
    caps.tokenize = exact;
    if exact {
        Check::new(CheckId::Tokenize, CheckStatus::Pass, "exact (/tokenize)")
    } else {
        Check::new(
            CheckId::Tokenize,
            CheckStatus::Pass,
            "estimated (no /tokenize endpoint); shown with ~",
        )
    }
}

/// Close the report: checks that never ran are listed as skipped.
fn finish(
    mut checks: Vec<Check>,
    mut caps: Capabilities,
    models: Vec<String>,
    server_version: Option<String>,
    progress: &(dyn Fn(&Check) + Send + Sync),
) -> ProbeReport {
    for id in CheckId::ALL {
        if !checks.iter().any(|c| c.id == id) {
            let check = Check::new(
                id,
                CheckStatus::Skipped,
                "not run: the server is not reachable",
            );
            progress(&check);
            checks.push(check);
        }
    }
    caps.probed_at = Some(
        time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default(),
    );
    ProbeReport {
        checks,
        capabilities: caps,
        models,
        server_version,
    }
}

fn base(cfg: &ModelConfig) -> String {
    cfg.base_url.trim_end_matches('/').to_string()
}

fn timed(mut check: Check, started: Instant) -> Check {
    check.elapsed_ms = started.elapsed().as_millis() as u64;
    check
}

fn speed(t: &TextChat) -> Option<f32> {
    let first = t.first_token_ms?;
    let generating = t.total_ms.saturating_sub(first) as f32 / 1000.0;
    let tokens = t.usage.map_or_else(
        || crate::tokens::estimate(&format!("{}{}", t.reasoning, t.content)).tokens,
        |u| u.completion_tokens,
    );
    (generating > 0.05 && tokens > 1).then(|| tokens as f32 / generating)
}

fn format_ms(ms: u64) -> String {
    if ms >= 1000 {
        format!("{:.1} s", ms as f32 / 1000.0)
    } else {
        format!("{ms} ms")
    }
}

/// `32768` → `32,768`.
pub fn thousands(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn short_error(e: &ModelError) -> String {
    match e {
        ModelError::Unreachable { url, .. } => format!("nothing answers at {url}"),
        ModelError::Http { status, .. } => format!("server returned HTTP {status}"),
        other => other.to_string(),
    }
}

fn start_fix(server: ServerProfile, cfg: &ModelConfig) -> String {
    match server {
        ServerProfile::LlamaCpp => format!(
            "Start llama-server: llama-server -m <model.gguf> -c {} --port 8080",
            cfg.context_tokens
        ),
        ServerProfile::Ollama | ServerProfile::Auto => {
            "Start Ollama (open the Ollama app, or run: ollama serve), or set the server address in Settings › Model.".into()
        }
        _ => "Start your model server, or set its address in Settings › Model.".into(),
    }
}

fn pull_fix(server: ServerProfile, name: &str) -> String {
    match server {
        ServerProfile::Ollama => format!("download it: ollama pull {name}"),
        _ => "load the model in your server".into(),
    }
}

fn response_fix(e: &ModelError, server: ServerProfile) -> String {
    match (e, server) {
        (ModelError::FirstTokenTimeout(_), ServerProfile::Ollama) => {
            "The model may still be loading. Re-run Doctor in a minute; check memory pressure in Activity Monitor.".into()
        }
        (ModelError::FirstTokenTimeout(_), _) => {
            "The model did not answer in time. Re-run Doctor; a large model can take a while to load.".into()
        }
        _ => "Check the server's own log for the error.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(thousands(32768), "32,768");
        assert_eq!(thousands(512), "512");
        assert_eq!(thousands(1_048_576), "1,048,576");
        assert_eq!(format_ms(640), "640 ms");
        assert_eq!(format_ms(16_977), "17.0 s");
    }
}
