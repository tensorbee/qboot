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

// Developer diagnostic selection from checked retained data, never a task card
// or plan. All remaining path/skill choices remain unresolved by this trial.
fn first_applicability_command(
    root: &Path,
    design_run: &str,
    design_hash: &str,
    tasks_run: &str,
    tasks_hash: &str,
    classified: &qboot_core::engine::Outcome,
    guard: bool,
) -> Result<Option<Command>, qboot_core::error::CoreError> {
    let qboot_core::engine::Outcome::FeatureAssuranceClassificationsProposed {
        run_id,
        hash,
        reviewed: true,
        ..
    } = classified
    else {
        return Ok(None);
    };
    let project = Project::load(root)?;
    let owner = ApprovedStory::resolve(&project, "STORY-001")?;
    let packet = owner.packet(12000)?;
    let design = packet.retained_draft(design_run, design_hash)?;
    let tasks = design.retained_tasks(tasks_run, tasks_hash)?;
    let inputs = tasks.assurance_inputs(6000)?;
    let parent = inputs.retained_classifications(run_id, hash)?;
    let pair = parent
        .proposal()
        .candidate
        .as_ref()
        .and_then(|v| v["surfaces"].as_array())
        .and_then(|rows| rows.first())
        .ok_or_else(|| {
            qboot_core::error::CoreError::Refused("diagnostic has no retained task/path".into())
        })?;
    let task_key = pair["task_key"].as_str().unwrap_or_default();
    let path = pair["path"].as_str().unwrap_or_default();
    let surface = parent.surface_inputs(task_key, path, 6000)?;
    if guard {
        let _guard = surface.guard_applicability_inputs("arithmetic-contract", 6000)?;
        return Ok(Some(Command::ProposeFeatureGuardApplicability {
            story: "STORY-001".into(),
            design_run_id: design_run.into(),
            design_hash: design_hash.into(),
            tasks_run_id: tasks_run.into(),
            tasks_hash: tasks_hash.into(),
            classifications_run_id: run_id.clone(),
            classifications_hash: hash.clone(),
            task_key: task_key.into(),
            path: path.into(),
            guard_id: "arithmetic-contract".into(),
        }));
    }
    let _skill = surface.skill_applicability_inputs("rust-boundary", 6000)?;
    Ok(Some(Command::ProposeFeatureSkillApplicability {
        story: "STORY-001".into(),
        design_run_id: design_run.into(),
        design_hash: design_hash.into(),
        tasks_run_id: tasks_run.into(),
        tasks_hash: tasks_hash.into(),
        classifications_run_id: run_id.clone(),
        classifications_hash: hash.clone(),
        task_key: task_key.into(),
        path: path.into(),
        skill_id: "rust-boundary".into(),
    }))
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
    let skill_applicability = stage.as_deref() == Some("skill");
    let guard_applicability = stage.as_deref() == Some("guard");
    let observed_guard = matches!(stage.as_deref(), Some("guard-classifications" | "guard"));
    let classifications = matches!(
        stage.as_deref(),
        Some("classifications" | "guard-classifications" | "skill" | "guard")
    );
    let assurance = match stage.as_deref() {
        None => false,
        Some("assurance" | "classifications" | "guard-classifications" | "skill" | "guard") => true,
        _ => {
            return Err(
                "optional third argument must be assurance, classifications, guard-classifications, skill or guard".into(),
            );
        }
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
            "case must be sparse or settled, followed optionally by assurance/classifications/guard-classifications/skill/guard and low or none"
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
    if observed_guard {
        // Source observation only: this comment-only diagnostic checker is not
        // executed, promoted or represented as meaningful fixture coverage.
        std::fs::create_dir_all(root.join("scripts"))?;
        std::fs::create_dir_all(root.join("fixtures/guard"))?;
        let checker = "# Observed fixture checker; not executed or qualified by inspection.\n";
        std::fs::write(root.join("scripts/arithmetic_guard.py"), checker)?;
        for (name, text) in [
            ("positive", "positive fixture\n"),
            ("negative", "negative fixture\n"),
        ] {
            std::fs::write(root.join(format!("fixtures/guard/{name}.txt")), text)?;
        }
        let definition = json!({"id":"arithmetic-contract","purpose":"Check the approved arithmetic contract.",
            "domains":["quality"],"traces":["R-CON-001"],
            "checker_files":[{"path":"scripts/arithmetic_guard.py","sha256":qboot_core::hash::sha256_hex(checker.as_bytes())}],
            "command":["python3","scripts/arithmetic_guard.py","@subjects"],
            "self_test":["python3","scripts/arithmetic_guard.py","--self-test"],
            "subjects":["src/lib.rs"],"positive_inputs":["fixtures/guard/positive.txt"],
            "negative_inputs":["fixtures/guard/negative.txt"],"trigger_inputs":["docs/contracts/arithmetic.md"]});
        std::fs::write(
            root.join(".qboot/guards/registry.toml"),
            toml::to_string(&json!({"version":1,"guards":[definition]}))?,
        )?;
    }
    if skill_applicability {
        let text =
            "# Rust arithmetic\n\nKeep the exact add signature and both approved overflow modes.\n";
        std::fs::write(root.join(".qboot/skills/rust.md"), text)?;
        std::fs::write(
            root.join(".qboot/skills/registry.toml"),
            format!(
                "version=1\n[[skills]]\nid='rust-boundary'\npath='.qboot/skills/rust.md'\nsha256='{}'\ntechnology='rust'\ntraces=['R-CON-001']\n",
                qboot_core::hash::sha256_hex(text.as_bytes())
            ),
        )?;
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
    if skill_applicability {
        roles.extend([
            "assurance-skill-planner",
            "assurance-skill-reviewer",
            "assurance-skill-repairer",
            "assurance-skill-question-reviewer",
        ]);
    }
    let prompts: Vec<_> = roles.into_iter().map(|role| json!({"role":role,"sha256":qboot_core::hash::sha256_hex(qboot_core::prompts::default_text(role).unwrap_or_default().as_bytes())})).collect();
    save(
        &parent.join("setup.json"),
        &json!({
        "case":case,"assurance_stage":assurance,"classification_stage":classifications,"observed_guard_fixture":observed_guard,"skill_applicability_stage":skill_applicability,"parent_mode":std::env::var("QBOOT_TRIAL_PARENT_MODE").ok(),"scope":"Synthetic developer-approved-story diagnostic, not whole-feature or interview qualification. The settled control supplies a fictitious contract; skill mode supplies one observed skill and selects the first retained pair. Guard-classifications supplies one unproved, unexecuted observed guard; its comment-only checker and labelled files establish no fixture meaning or coverage. No target task card, policy answer, code or operator approval is supplied.",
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
                                design_run_id: run_id.clone(),
                                design_hash: hash.clone(),
                                tasks_run_id: tasks_run_id.clone(),
                                tasks_hash: tasks_hash.clone(),
                            }
                        } else {
                            Command::ProposeFeatureAssurance {
                                story: "STORY-001".into(),
                                design_run_id: run_id.clone(),
                                design_hash: hash.clone(),
                                tasks_run_id: tasks_run_id.clone(),
                                tasks_hash: tasks_hash.clone(),
                            }
                        };
                        let classified = worker.run(command).await?;
                        if skill_applicability || guard_applicability {
                            save(
                                &root_for_task
                                    .parent()
                                    .ok_or_else(|| {
                                        qboot_core::error::CoreError::Refused(
                                            "project parent missing".into(),
                                        )
                                    })?
                                    .join("classification-outcome.json"),
                                &json!({"outcome":classified}),
                            )
                            .map_err(|e| qboot_core::error::CoreError::Refused(e.to_string()))?;
                            if let Some(command) = first_applicability_command(
                                &root_for_task,
                                &run_id,
                                &hash,
                                tasks_run_id,
                                tasks_hash,
                                &classified,
                                guard_applicability,
                            )? {
                                return worker.run(command).await;
                            }
                        }
                        return Ok(classified);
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
        &json!({"workflow":"ProposeFeatureDesign then ProposeFeatureTasks only for a reviewed, question-free, current design; optional assurance/classification and one-skill proposal from checked retained parents; no plan approval or code execution","classification_stage":classifications,"observed_guard_fixture":observed_guard,"skill_applicability_stage":skill_applicability,"elapsed_ms":started.elapsed().as_millis(),"timed_out":timed_out,"result":result}),
    )?;
    println!("outcome {result}");
    pump.abort();
    Ok(())
}
