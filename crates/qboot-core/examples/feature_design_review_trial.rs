//! Developer-only review of unchanged saved Qwen output on a quarantined project.
//! This is a new review, not resumption of an old witness or new code generation.
#![allow(clippy::print_stdout)]
use qboot_core::{feature_design::ApprovedStory, project::Project, review};
use qboot_model::{Capabilities, Client, EventSink, ModelConfig, SchemaStore, ServerProfile};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;

fn save(path: &Path, value: &Value) -> Result<(), Box<dyn std::error::Error>> {
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    f.write_all(serde_json::to_string_pretty(value)?.as_bytes())?;
    f.sync_all()?;
    Ok(())
}
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let root = std::path::PathBuf::from(args.next().ok_or("quarantined project path required")?);
    let original = std::path::PathBuf::from(args.next().ok_or("saved model call JSON required")?);
    let scope = args.next().unwrap_or_else(|| "design".into());
    if !matches!(scope.as_str(), "design" | "questions" | "faithfulness") || args.next().is_some() {
        return Err("review scope must be design, questions or faithfulness".into());
    }
    let parent = root.parent().ok_or("project parent required")?;
    let mut bytes = Vec::new();
    std::fs::File::open(&original)?
        .take(4 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("saved model call exceeds 4 MiB".into());
    }
    let call: Value = serde_json::from_slice(&bytes)?;
    let candidate = call
        .get("parsed")
        .filter(|v| v.is_object())
        .cloned()
        .ok_or("a parsed saved model result is required")?;
    let story = candidate["story_id"].as_str().ok_or("story id required")?;
    let project = Project::load(&root)?;
    let owner = ApprovedStory::resolve(&project, story)?;
    let packet = owner.packet(12_000)?;
    let issues = packet.check_draft(&candidate);
    if !issues.is_empty() {
        return Err(format!("saved candidate fails current precheck: {issues:?}").into());
    }
    let mut model = ModelConfig {
        server: ServerProfile::Ollama,
        name: "qwen3.8:27b".into(),
        base_url: "http://127.0.0.1:11434/v1".into(),
        ..Default::default()
    };
    model
        .extra_body
        .insert("reasoning_effort".into(), json!("low"));
    let client = Client::new(
        model.clone(),
        Capabilities::for_profile(ServerProfile::Ollama),
        Arc::new(SchemaStore::builtin()?),
    )?
    .with_log_dir(parent.join("calls"));
    let mut spec = packet.review_spec(&client, review::new_run_id("feature_design"))?;
    if scope == "questions" {
        if candidate["questions"].as_array().is_none_or(Vec::is_empty) {
            return Err("the questions-only control needs a proposed question".into());
        }
        spec.critique
            .as_mut()
            .ok_or("missing review configuration")?
            .lenses
            .clear();
    }
    if scope == "faithfulness" {
        // Development admission control only. The Engine still requires all
        // five whole-design lenses and never publishes this partial review.
        spec.critique
            .as_mut()
            .ok_or("missing review configuration")?
            .lenses
            .retain(|lens| lens == "faithfulness");
    }
    spec.max_attempts = 1;
    let mut ledger: review::Ledger = serde_json::from_value(
        json!({"runId":spec.run_id,"artifact":spec.artifact,"kind":spec.kind,"scope":spec.scope,"authorRole":spec.author_role,"startedAt":qboot_core::engine::now_rfc3339(),"maxAttempts":1,"attempts":[],"status":"needs_human"}),
    )?;
    ledger.frozen_inputs = spec.frozen_inputs.clone();
    ledger.metadata_inputs = spec.metadata_inputs.clone();
    ledger.notes.push("Development control: unchanged saved Qwen candidate, re-reviewed on current source witnesses; no author call or publication authority.".into());
    spec.resume = Some((ledger, candidate.clone()));
    spec.resume_by_user = true;
    save(
        &parent.join("review-setup.json"),
        &json!({"scope":"Read-only development review of unchanged Qwen output, not a new author run, operator approval or whole-feature qualification.","review_subject":scope,"saved_call_path":original,"saved_call_sha256":qboot_core::hash::sha256_hex(&bytes),"candidate_hash":review::artifact_hash(&candidate),"candidate":candidate,"model":model,"stage_inputs":owner.inputs(),"packet_metadata":packet.metadata_inputs(),"packet":packet.body(),"review_max_attempts":1,"author_call":false}),
    )?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let sink = EventSink::channel(tx);
    let pump = tokio::spawn(async move {
        while let Some(e) = rx.recv().await {
            let e = qboot_core::conduct::ModelActivity::from(e);
            if !matches!(e, qboot_core::conduct::ModelActivity::Token { .. }) {
                println!("model {}", serde_json::to_string(&e).unwrap_or_default());
            }
        }
    });
    let cancel = CancellationToken::new();
    let started = Instant::now();
    let mut timed_out = false;
    let progress = |p: review::Progress| {
        println!("progress {}", serde_json::to_string(&p).unwrap_or_default())
    };
    let result = {
        let work = review::run(&client, spec, &sink, cancel.clone(), &progress);
        tokio::pin!(work);
        tokio::select! {
            result=&mut work=>result,
            _=tokio::time::sleep(Duration::from_secs(900))=>{timed_out=true;cancel.cancel();match tokio::time::timeout(Duration::from_secs(15),&mut work).await{Ok(result)=>result,Err(_)=>Err(qboot_core::error::CoreError::Refused("review cancellation deadline".into()))}}
        }
    };
    drop(sink);
    let _ = pump.await;
    let result = match result {
        Ok(review::End::Accepted { value, ledger }) => {
            json!({"accepted":true,"candidate":value,"ledger":ledger})
        }
        Ok(review::End::Escalated { value, ledger }) => {
            json!({"accepted":false,"candidate":value,"ledger":ledger})
        }
        Err(e) => json!({"error":e.to_string()}),
    };
    save(
        &parent.join("review-outcome.json"),
        &json!({"review_subject":scope,"elapsed_ms":started.elapsed().as_millis(),"timed_out":timed_out,"result":result,"published_proposal":false}),
    )?;
    println!("outcome {}", result.get("accepted").unwrap_or(&Value::Null));
    Ok(())
}
