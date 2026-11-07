//! Review-only structured-assessment replay. No author or publication authority.
#![allow(clippy::print_stdout)]
use qboot_core::{
    evidence::{self, Verdict},
    operator_question, review,
    review::question_assessment,
};
use qboot_model::{Capabilities, ChatRequest, Client, ModelConfig, SchemaStore, ServerProfile};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;

fn read(path: &Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let parent = path.parent().ok_or("replay input parent")?;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("replay input name")?;
    qboot_core::fsio::read_project(parent, name, 8 * 1024 * 1024)?
        .ok_or_else(|| "replay input missing".into())
}
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;
    let mut args = std::env::args().skip(1);
    let source = std::path::PathBuf::from(args.next().ok_or("original trial path")?);
    let out = std::path::PathBuf::from(args.next().ok_or("fresh output directory")?);
    let lens = args.next().ok_or("prose")?;
    let fixture = args.next();
    let fixture_id = args.next();
    if fixture.is_some() != fixture_id.is_some() || args.next().is_some() {
        return Err("optional reviewer fixture requires its case ID".into());
    }
    if lens != "prose" {
        return Err("unsupported replay lens".into());
    }
    if out.exists() {
        return Err("use a fresh replay output directory".into());
    }
    let setup: Value = serde_json::from_slice(&read(&source.join("setup.json"))?)?;
    let model: ModelConfig = serde_json::from_value(setup["model"].clone())?;
    if setup["case"] != "GEN-001"
        || !model.api_key_env.is_empty()
        || model.base_url != "http://127.0.0.1:11434/v1"
        || model.name != "qwen3.8:27b"
        || model.server != ServerProfile::Ollama
        || setup["model_sha256"] != qboot_core::hash::sha256_hex(&serde_json::to_vec(&model)?)
    {
        return Err("replay requires its exact seeded local credential-free Qwen profile".into());
    }
    let mut author = None;
    let mut baseline = None;
    for (index, entry) in std::fs::read_dir(source.join("project/.qboot/log/calls"))?.enumerate() {
        if index >= 16 {
            return Err("replay call population exceeds its budget".into());
        }
        let entry = entry?;
        let bytes = read(&entry.path())?;
        let value: Value = serde_json::from_slice(&bytes)?;
        if value["role"] == "interviewer" {
            if author.is_some() {
                return Err("ambiguous author log".into());
            }
            author = Some((bytes, value));
        } else if value["role"] == "reviewer" && value["parsed"]["lens"] == lens {
            if baseline.is_some() {
                return Err("ambiguous reviewer log".into());
            }
            baseline = Some((bytes, value));
        }
    }
    let (author_bytes, author) = author.ok_or("author log")?;
    let (baseline_bytes, baseline) = baseline.ok_or("reviewer log")?;
    let original = &baseline["attempts"][0]["request"];
    let messages = original["messages"].as_array().ok_or("original messages")?;
    if messages.len() != 2
        || messages[0]["role"] != "system"
        || messages[1]["role"] != "user"
        || baseline["schema"] != "review_findings"
        || baseline["status"] != "ok"
        || author["status"] != "ok"
        || original["model"] != model.name
    {
        return Err("unexpected baseline request".into());
    }
    let old_system = messages[0]["content"].as_str().ok_or("original system")?;
    let baseline_user = messages[1]["content"].as_str().ok_or("original user")?;
    let mut candidate = author["parsed"].clone();
    let mut user = baseline_user.to_string();
    let mut fixture_provenance = Value::Null;
    if let (Some(path), Some(id)) = (fixture, fixture_id) {
        let bytes = read(Path::new(&path))?;
        let data: Value = serde_json::from_slice(&bytes)?;
        let matches: Vec<_> = data["cases"]
            .as_array()
            .ok_or("fixture cases")?
            .iter()
            .filter(|v| v["id"] == id)
            .collect();
        if matches.len() != 1 {
            return Err("fixture case must be unique".into());
        }
        let case = matches[0];
        candidate = case["candidate"].clone();
        if !SchemaStore::builtin()?
            .validate("question_batch", &candidate)
            .ok_or("question schema")?
            .is_empty()
        {
            return Err("fixture candidate schema invalid".into());
        }
        let premises = case["premise_records"]
            .as_array()
            .ok_or("fixture premises")?;
        if premises.len() > 32 {
            return Err("fixture premise budget".into());
        }
        let mut records = Vec::new();
        for premise in premises {
            let text = premise["text"].as_str().ok_or("premise text")?;
            if premise["utf8_sha256"] != qboot_core::hash::sha256_hex(text.as_bytes()) {
                return Err("fixture premise hash".into());
            }
            records.push(json!({"id":premise["id"],"text":text}));
        }
        let packet = json!({"inputs":{"active_requirements":records,"provisional_assumptions":[]}});
        let rendered =
            operator_question::review_documents(&candidate, &["questions", "contradictions"])
                .iter()
                .map(|d| d.text())
                .collect::<Vec<_>>()
                .join("\n\n");
        user = format!(
            "# Context\n\n## What the artifact must honour\n{}\n\n## Artifact to review\n{rendered}\n\n# Task\nReview this vision question batch for prose.\n",
            serde_json::to_string_pretty(&packet)?
        );
        fixture_provenance = json!({"file_sha256":qboot_core::hash::sha256_hex(&bytes),"case":id,"attribution":case["candidate_attribution"],"scope":"Developer-authored review control, not generated output or actual approved project facts. No evaluator labels are sent."});
    }
    let docs = operator_question::review_documents(&candidate, &["questions", "contradictions"]);
    if docs.is_empty() || docs.iter().any(|d| !user.contains(&d.text())) {
        return Err("request does not contain the unchanged rendered candidate".into());
    }
    let (inputs, _) = user
        .split_once("\n## Artifact to review\n")
        .ok_or("original input boundary")?;
    let json_start = inputs.find("{\n").ok_or("original packet")?;
    let packet: Value = serde_json::from_str(inputs[json_start..].trim())?;
    let active: BTreeSet<String> = ["active_requirements", "provisional_assumptions"]
        .into_iter()
        .flat_map(|key| {
            packet["inputs"][key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v["id"].as_str().map(str::to_string))
        })
        .collect();
    let mut evidence = review::evidence_context(&docs, inputs, &active);
    let rubric = format!(
        "{}\n{}",
        operator_question::review_instructions(&lens),
        question_assessment::INSTRUCTIONS
    );
    let system = format!("{old_system}\n{rubric}");
    std::fs::create_dir(&out)?;
    let mut result_file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(out.join("result.json"))?;
    let binding = json!({"scope":"Review-only development regression. No author, repair, publication or operator answer.","lens":lens,"author_log_sha256":qboot_core::hash::sha256_hex(&author_bytes),"baseline_log_sha256":qboot_core::hash::sha256_hex(&baseline_bytes),"candidate_sha256":qboot_core::hash::sha256_hex(&serde_json::to_vec(&candidate)?),"fixture_provenance":fixture_provenance,"new_user":user,"rubric_sha256":qboot_core::hash::sha256_hex(rubric.as_bytes()),"original_request":original,"new_system":system,"model":model,"deadline_seconds":450,"schema":"question_assessment","changes":"system task and output schema"});
    std::fs::write(
        out.join("binding.json"),
        serde_json::to_string_pretty(&binding)?,
    )?;
    let client = Client::new(
        model,
        Capabilities::for_profile(ServerProfile::Ollama),
        Arc::new(SchemaStore::builtin()?),
    )?
    .with_log_dir(out.join("calls"));
    let request = ChatRequest {
        role: "reviewer".into(),
        system,
        user: user.clone(),
        schema: Some("question_assessment".into()),
        temperature: original["temperature"].as_f64().ok_or("temperature")? as f32,
        max_tokens: u32::try_from(original["max_tokens"].as_u64().ok_or("max_tokens")?)?,
    };
    if question_assessment::output_reserve(&candidate) > request.max_tokens {
        return Err("complete assessment output reserve exceeds the unchanged model limit".into());
    }
    let cancel = CancellationToken::new();
    let mut event_file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(out.join("decoded-events.ndjson"))?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let events = qboot_model::EventSink::channel(tx);
    let capture = tokio::spawn(async move {
        let mut bytes = 0usize;
        let mut truncated = false;
        let mut io_error = None;
        while let Some(event) = rx.recv().await {
            if let Ok(mut row) = serde_json::to_vec(&event) {
                row.push(b'\n');
                if row.len() > 1024 * 1024 - bytes {
                    truncated = true;
                    continue;
                }
                if io_error.is_none() {
                    match event_file.write_all(&row) {
                        Ok(()) => bytes += row.len(),
                        Err(error) => io_error = Some(error.to_string()),
                    }
                }
            }
        }
        if let Err(error) = event_file.sync_all() {
            io_error = Some(error.to_string());
        }
        json!({"format":"Decoded ModelEvent NDJSON; partial text, not exact SSE transport","max_bytes":1024*1024,"bytes":bytes,"truncated":truncated,"io_error":io_error})
    });
    let started = Instant::now();
    let validator = question_assessment::Check(&candidate);
    let mut deadline = false;
    let mut forced_abort = false;
    let response = {
        let call = client.chat_json_scoped::<Value>(
            request,
            &validator,
            &events,
            cancel.clone(),
            Some("question-review-regression"),
        );
        tokio::pin!(call);
        tokio::select! {
            response=&mut call=>Some(response),
            _=tokio::time::sleep(Duration::from_secs(450))=>{
                deadline=true;cancel.cancel();
                match tokio::time::timeout(Duration::from_secs(15),&mut call).await {Ok(response)=>Some(response),Err(_)=>{forced_abort=true;None}}
            }
        }
    };
    drop(events);
    let captured = capture.await?;
    let mut result = match response {
        None => {
            json!({"error":"replay cancellation grace exhausted","elapsed_ms":started.elapsed().as_millis()})
        }
        Some(Err(error)) => {
            json!({"error":error.to_string(),"elapsed_ms":started.elapsed().as_millis()})
        }
        Some(Ok(response)) => {
            let (assessment, derived) = question_assessment::derive(
                &response.value,
                &candidate,
                inputs,
                &response.call_id.0,
            )?;
            evidence.failing_checks = assessment.derived_checks.clone();
            let mut checked = Vec::new();
            for finding in response.value["findings"].as_array().ok_or("findings")? {
                let kind = finding["evidence"]["kind"].as_str().unwrap_or("");
                let verdict = if review::DOCUMENT_EVIDENCE.contains(&kind) {
                    evidence::verify(&finding["evidence"], &evidence)
                } else {
                    Verdict::Dropped("evidence does not apply to questions".into())
                };
                checked.push(json!({"finding":finding,"evidence_verdict":verdict}));
            }
            let log: Value =
                serde_json::from_slice(&read(response.log_path.as_ref().ok_or("call log")?)?)?;
            json!({"call_id":response.call_id.0,"elapsed_ms":started.elapsed().as_millis(),"attempts":response.attempts,"baseline_user_retained":user == baseline_user,"request_matches_control_user":log["attempts"][0]["request"]["messages"][1]["content"]==user,"same_user_and_settings_on_first_request":log["attempts"][0]["request"]["messages"][1]==original["messages"][1] && log["attempts"][0]["request"]["temperature"]==original["temperature"] && log["attempts"][0]["request"]["max_tokens"]==original["max_tokens"] && log["attempts"][0]["request"]["model"]==original["model"],"protocol_change":"System task and required question_assessment schema; optional fixture provenance explicitly identifies a different control candidate/input", "assessment_record":assessment,"derived_findings":derived,"parsed":response.value,"checked_findings":checked,"qualification":"Review-only development regression; complete anchored projections are not proof of semantic truth or a coding/generation qualification."})
        }
    };
    result["deadline"] = deadline.into();
    result["forced_abort"] = forced_abort.into();
    result["decoded_event_capture"] = captured;
    result_file.write_all(serde_json::to_string_pretty(&result)?.as_bytes())?;
    result_file.sync_all()?;
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}
