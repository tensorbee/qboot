//! M1 manual acceptance: one real `question_batch` call against a local server.
//!
//! cargo run -p qboot-model --example smoke -- --url http://127.0.0.1:8080/v1
//!
//! Prints the streamed output as it arrives, the result, and the call log JSON.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use qboot_model::{
    Capabilities, ChatRequest, Client, EventSink, ModelConfig, ModelEvent, NoValidation,
    SchemaStore, ServerProfile, StructuredOutput,
};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

#[derive(Parser)]
struct Args {
    /// OpenAI-compatible base URL.
    #[arg(long, default_value = "http://127.0.0.1:11434/v1")]
    url: String,
    /// Model name to send.
    #[arg(long, default_value = "qwen")]
    model: String,
    /// Send the schema in the prompt instead of `response_format`.
    #[arg(long)]
    prompt_only: bool,
    /// Where to write the call log.
    #[arg(long, default_value = "target/smoke-calls")]
    log_dir: PathBuf,
}

const SYSTEM: &str = "You interview a software architect to pin down requirements for one design \
layer. Ask the questions whose answers unblock the most design work, each with why it matters and \
a sensible default. Output one JSON object matching the schema. No other text.";

const USER: &str = "# Context
## Intake
Project: doc-approvals. Purpose: route clinical documents through review and approval with an \
audit trail. Users: authors who submit documents, reviewers who approve or reject them. Runs on \
AWS in one account. Data store: Postgres. Sensitive data: health.
## Coverage
| category | status |
| --- | --- |
| failure and recovery | unknown |
| observability | unknown |
| deployment | assumed |
# Task
Ask the next 3 questions for the architecture layer. Use keys tmp:1, tmp:2, tmp:3.";

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let cfg = ModelConfig {
        base_url: args.url.clone(),
        name: args.model,
        ..ModelConfig::default()
    };
    let mut caps = Capabilities::for_profile(ServerProfile::Ollama);
    if args.prompt_only {
        caps.structured_output = StructuredOutput::PromptOnly;
    }
    let client =
        Client::new(cfg, caps, Arc::new(SchemaStore::builtin()?))?.with_log_dir(args.log_dir);

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let printer = tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            match event {
                ModelEvent::Token {
                    text,
                    in_reasoning: true,
                    ..
                } => eprint!("\x1b[2m{text}\x1b[0m"),
                ModelEvent::Token { text, .. } => eprint!("{text}"),
                ModelEvent::Retry {
                    attempt, reason, ..
                } => eprintln!("\n↻ attempt {attempt}: {reason}"),
                ModelEvent::Started {
                    est_prompt_tokens, ..
                } => {
                    eprintln!("→ {} (~{est_prompt_tokens} prompt tokens)", args.url)
                }
                ModelEvent::Finished { usage, elapsed, .. } => eprintln!(
                    "\n✓ {} prompt + {} completion tokens{} in {:.1}s",
                    usage.prompt_tokens,
                    usage.completion_tokens,
                    if usage.estimated { " (estimated)" } else { "" },
                    elapsed.as_secs_f32()
                ),
            }
        }
    });

    let request = ChatRequest {
        role: "interviewer".into(),
        system: SYSTEM.into(),
        user: USER.into(),
        schema: Some("question_batch".into()),
        temperature: 0.5,
        max_tokens: 3000,
    };
    let result = client
        .chat_json::<Value>(
            request,
            &NoValidation,
            &EventSink::channel(tx),
            CancellationToken::new(),
        )
        .await;
    printer.await?;
    match result {
        Ok(r) => {
            println!("\nvalid question_batch after {} attempt(s)", r.attempts);
            if let Some(path) = r.log_path {
                let log = std::fs::read_to_string(&path)?;
                println!("call log: {}\n{log}", path.display());
            }
            Ok(())
        }
        Err(e) => {
            eprintln!("\n✗ {}: {e}", e.code());
            std::process::exit(1);
        }
    }
}
