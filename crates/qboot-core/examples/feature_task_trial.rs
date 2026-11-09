//! Developer-only real-Qwen design/task/optional assurance diagnostic on a synthetic story.
//! This does not qualify intent/interview -> whole-feature implementation.
#![allow(clippy::print_stdout)]
use qboot_core::{
    engine::{Command, Engine, Event},
    feature_design::ApprovedStory,
    project::Project,
};
use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
use serde_json::{Value, json};
use std::{
    io::Write,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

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
    let mut args = std::env::args().skip(1);
    let root = std::path::PathBuf::from(
        args.next()
            .ok_or("fresh diagnostic project path required")?,
    );
    let case = args.next().unwrap_or_else(|| "sparse".into());
    let stage = args.next();
    let classifications = stage.as_deref() == Some("classifications");
    let assurance = match stage.as_deref() {
        None => false,
        Some("assurance" | "classifications") => true,
        _ => return Err("optional third argument must be assurance or classifications".into()),
    };
    let effort = args.next().unwrap_or_else(|| "low".into());
    if !matches!(effort.as_str(), "low" | "none") {
        return Err("optional reasoning setting must be low or none".into());
    }
    let max_attempts = match args.next().as_deref() {
        None | Some("2") => 2,
        Some("4") => 4,
        _ => return Err("optional attempt limit must be 2 or 4".into()),
    };
    if !matches!(case.as_str(), "sparse" | "settled") || args.next().is_some() {
        return Err(
            "case must be sparse or settled, followed optionally by assurance/classifications and low or none"
                .into(),
        );
    }
    let parent = root.parent().ok_or("project parent required")?;
    if root.exists() {
        return Err("use a fresh project; this driver never overwrites one".into());
    }
    qboot_testkit::sprint0::write_project(&root)?;
    if case == "settled" {
        // A developer positive control, never an operator approval or task card.
        for p in ["docs/requirements.toml", "docs/requirements.md"] {
            let target = root.join(p);
            let old = std::fs::read_to_string(&target)?;
            let new = old.replace("add returns the arithmetic sum of its two inputs.", "add returns the arithmetic sum when it fits in i32; otherwise it follows the approved overflow-check policy.");
            std::fs::write(target, new)?;
        }
        std::fs::create_dir_all(root.join("docs/contracts"))?;
        std::fs::write(
            root.join("docs/contracts/arithmetic.md"),
            "<!-- qboot:doc layer=contracts version=1 -->\n# Arithmetic contract\n\n## Interface\n```rust\npub fn add(a: i32, b: i32) -> i32;\n```\n\n## Behaviour\nReturn the exact mathematical sum when it fits in i32. When the sum is outside that range, panic if Rust overflow checks are enabled and wrap if they are disabled. The function is stateless, performs no I/O and returns no error value. No additional public function is required. [R-CON-001]\n",
        )?;
        let state_path = root.join(qboot_core::project::STATE);
        let mut state =
            qboot_core::state::StateFile::parse("state", &std::fs::read_to_string(&state_path)?)?;
        let members = qboot_core::hash::layer_artifacts(&root, qboot_core::Layer::Contracts);
        let (hash, per) = qboot_core::hash::approval_hash(&root, &members)?;
        let record = state.get_mut(qboot_core::Layer::Contracts);
        record.artifacts = members;
        record.artifact_hashes = per;
        record.approved_hash = Some(hash);
        std::fs::write(state_path, state.write())?;
    }
    if assurance {
        for name in ["skills", "guards"] {
            std::fs::create_dir_all(root.join(format!(".qboot/{name}")))?;
            std::fs::write(
                root.join(format!(".qboot/{name}/registry.toml")),
                format!("version=1\n{name}=[]\n"),
            )?;
        }
    }
    let config = root.join("qboot.toml");
    let original = std::fs::read_to_string(&config)?;
    std::fs::write(
        &config,
        format!("{original}\n[review]\nmax_attempts={max_attempts}\n"),
    )?;
    let mut model = ModelConfig {
        server: ServerProfile::Ollama,
        base_url: "http://127.0.0.1:11434/v1".into(),
        name: "qwen3.8:27b".into(),
        ..Default::default()
    };
    // Developer-only local replay/proxy diagnostics. Never an external model URL.
    if let Ok(url) = std::env::var("QBOOT_TRIAL_MODEL_URL") {
        let port = url
            .strip_prefix("http://127.0.0.1:")
            .and_then(|s| s.strip_suffix("/v1"))
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|port| *port != 0)
            .ok_or("diagnostic model URL must be an explicit IPv4 loopback port /v1")?;
        model.base_url = format!("http://127.0.0.1:{port}/v1");
    }
    model
        .extra_body
        .insert("reasoning_effort".into(), json!(effort));
    let project = Project::load(&root)?;
    let owner = ApprovedStory::resolve(&project, "STORY-001")?;
    let packet = owner.packet(12_000)?;
    let mut roles = vec![
        "feature-designer",
        "repairer",
        "reviewer",
        "feature-task-planner",
        "feature-task-repairer",
        "feature-task-reviewer",
    ];
    if classifications {
        roles.extend([
            "assurance-classifier",
            "assurance-classification-reviewer",
            "assurance-classification-repairer",
            "assurance-question-projector",
            "assurance-classification-question-reviewer",
        ]);
    } else if assurance {
        roles.extend([
            "assurance-planner",
            "assurance-reviewer",
            "assurance-question-reviewer",
            "assurance-repairer",
        ]);
    }
    let prompts: Vec<_> = roles.into_iter().map(|role| json!({"role":role,"sha256":qboot_core::hash::sha256_hex(qboot_core::prompts::default_text(role).unwrap_or_default().as_bytes())})).collect();
    save(
        &parent.join("setup.json"),
        &json!({
        "case":case,"assurance_stage":assurance,"classification_stage":classifications,"parent_mode":std::env::var("QBOOT_TRIAL_PARENT_MODE").ok(),"scope":"Synthetic developer-approved-story design-to-task diagnostic, not whole-feature or interview qualification; no developer-authored task packet or target code is sent separately. The settled positive control supplies an explicit fictitious contract before qboot constructs its packet; it is not an operator approval.",
            "model":model,"capabilities":"Ollama profile defaults; no Doctor qualification; observed model tag does not cryptographically pin runtime weights",
            "review_max_attempts":max_attempts,"packet_tokens":packet.tokens(),"packet":packet.body(),"packet_metadata":packet.metadata_inputs(),"stage_inputs":owner.inputs(),
        "prompts":prompts
        }),
    )?;
    let engine = Engine::open(&root, false)?;
    engine.set_model(Some(Arc::new(
        Client::new(
            model,
            Capabilities::for_profile(ServerProfile::Ollama),
            Arc::new(SchemaStore::builtin()?),
        )?
        .with_log_dir(root.join(".qboot/log/calls")),
    )));
    let mut events = engine.subscribe();
    let pump = tokio::spawn(async move {
        while let Ok(event) = events.recv().await {
            if !matches!(
                event,
                Event::Model {
                    activity: qboot_core::conduct::ModelActivity::Token { .. }
                }
            ) {
                println!(
                    "event {}",
                    serde_json::to_string(&event).unwrap_or_default()
                );
            }
        }
    });
    let worker = engine.clone();
    let root_for_task = root.clone();
    let mut run = tokio::spawn(async move {
        let design = worker
            .run(Command::ProposeFeatureDesign {
                story: "STORY-001".into(),
            })
            .await?;
        save(
            &root_for_task
                .parent()
                .ok_or_else(|| {
                    qboot_core::error::CoreError::Refused("project parent missing".into())
                })?
                .join("design-outcome.json"),
            &json!({"outcome":design}),
        )
        .map_err(|e| qboot_core::error::CoreError::Refused(e.to_string()))?;
        match design {
            qboot_core::engine::Outcome::FeatureDesignProposed {
                run_id,
                hash,
                reviewed: true,
                ..
            } => {
                let tasks = worker
                    .run(Command::ProposeFeatureTasks {
                        story: "STORY-001".into(),
                        design_run_id: run_id.clone(),
                        design_hash: hash.clone(),
                    })
                    .await?;
                if assurance {
                    save(
                        &root_for_task
                            .parent()
                            .ok_or_else(|| {
                                qboot_core::error::CoreError::Refused(
                                    "project parent missing".into(),
                                )
                            })?
                            .join("task-outcome.json"),
                        &json!({"outcome":tasks}),
                    )
                    .map_err(|e| qboot_core::error::CoreError::Refused(e.to_string()))?;
                    if let qboot_core::engine::Outcome::FeatureTasksProposed {
                        run_id: tasks_run_id,
                        hash: tasks_hash,
                        reviewed: true,
                        ..
                    } = &tasks
                    {
                        let command = if classifications {
                            Command::ProposeFeatureAssuranceClassifications {
                                story: "STORY-001".into(),
                                design_run_id: run_id,
                                design_hash: hash,
                                tasks_run_id: tasks_run_id.clone(),
                                tasks_hash: tasks_hash.clone(),
                            }
                        } else {
                            Command::ProposeFeatureAssurance {
                                story: "STORY-001".into(),
                                design_run_id: run_id,
                                design_hash: hash,
                                tasks_run_id: tasks_run_id.clone(),
                                tasks_hash: tasks_hash.clone(),
                            }
                        };
                        return worker.run(command).await;
                    }
                }
                Ok(tasks)
            }
            other => Ok(other),
        }
    });
    let started = Instant::now();
    let mut timed_out = false;
    let result = tokio::select! {
        result=&mut run=>result?,
        _=tokio::time::sleep(Duration::from_secs(1200))=>{
            timed_out=true; engine.run(Command::Cancel).await?;
            match tokio::time::timeout(Duration::from_secs(15),&mut run).await {Ok(result)=>result?,Err(_)=>{run.abort();Err(qboot_core::error::CoreError::Refused("diagnostic cancellation deadline".into()))}}
        }
    };
    let result = match result {
        Ok(outcome) => json!({"ok":outcome}),
        Err(error) => json!({"error":error.to_string()}),
    };
    save(
        &parent.join("outcome.json"),
        &json!({"workflow":"ProposeFeatureDesign then ProposeFeatureTasks only for a reviewed, question-free, current design; optional full assurance or smaller surface classifications from reviewed tasks; no plan approval or code execution","classification_stage":classifications,"elapsed_ms":started.elapsed().as_millis(),"timed_out":timed_out,"result":result}),
    )?;
    println!("outcome {result}");
    pump.abort();
    Ok(())
}
