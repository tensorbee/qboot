//! Genuine Engine calls with controlled model output; no real-Qwen claim.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::{
    engine::{Command, Engine, Outcome},
    feature_design::{ApprovedStory, FeatureTaskProposal},
    project::Project,
};
use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
use serde_json::{Value, json};
use std::{fs, path::Path, sync::Arc};
fn call(role: &str, value: &Value) -> ScriptedCall {
    ScriptedCall::new(role, &value.to_string())
}
fn critics() -> Vec<ScriptedCall> {
    [
        "faithfulness",
        "gaps",
        "interface_consistency",
        "testability",
        "prose",
    ]
    .iter()
    .map(|lens| call("reviewer", &json!({"lens":lens,"findings":[]})))
    .collect()
}
fn task_critics() -> Vec<ScriptedCall> {
    [
        "faithfulness",
        "gaps",
        "interface_consistency",
        "testability",
        "prose",
    ]
    .iter()
    .map(|lens| call("feature-task-reviewer", &json!({"lens":lens,"findings":[]})))
    .collect()
}
fn design(root: &Path) -> Value {
    let mut v: Value = serde_json::from_str(include_str!(
        "../../qboot-testkit/fixtures/schemas/feature_design/library.json"
    ))
    .unwrap();
    v["citations"][0]["sha256"] =
        qboot_core::hash::sha256_hex(&fs::read(root.join("backlog/stories/STORY-001.md")).unwrap())
            .into();
    v
}
fn cards() -> Value {
    json!({"tasks":[{"key":"tmp:1","title":"Preserve callable addition","story":"STORY-001","files":["src/lib.rs","new:tests/library.rs"],"contract":{"language":"rust","code":"pub fn add(a: i32, b: i32) -> i32;"},"behaviour":[{"text":"Expose the existing addition operation.","traces":["AC1","R-CON-001"]}],"tests":[{"name":"library_is_callable","covers":["AC1"]}],"edge_cases":["Preserve the approved arithmetic boundary."],"depends_on":[],"est_lines":20,"context_files":["src/lib.rs","docs/architecture.md"]}]})
}
fn attach(engine: &Engine, server: &MockServer, root: &Path) {
    engine.set_model(Some(Arc::new(
        Client::new(
            ModelConfig {
                base_url: server.base_url(),
                context_tokens: 32768,
                max_retries: 1,
                ..Default::default()
            },
            Capabilities::for_profile(ServerProfile::LlamaCpp),
            Arc::new(SchemaStore::builtin().unwrap()),
        )
        .unwrap()
        .with_log_dir(root.join(".qboot/log/calls")),
    )));
}
async fn source(engine: &Engine) -> (String, String) {
    let Outcome::FeatureDesignProposed {
        run_id,
        hash,
        reviewed: true,
        ..
    } = engine
        .run(Command::ProposeFeatureDesign {
            story: "STORY-001".into(),
        })
        .await
        .unwrap()
    else {
        panic!("reviewed design")
    };
    (run_id, hash)
}
fn assert_lossless_task_inputs(proposal: &FeatureTaskProposal) {
    assert_eq!(proposal.version, 2);
    let mut expected = proposal.inputs.clone();
    let mut projected = proposal.model_inputs.clone();
    assert_eq!(
        projected["original_inputs_sha256"],
        qboot_core::hash::sha256_hex(&serde_json::to_vec(&proposal.inputs).unwrap())
    );
    projected
        .as_object_mut()
        .unwrap()
        .remove("original_inputs_sha256");
    let source = projected["sources"].as_object_mut().unwrap();
    assert!(!source.contains_key("sources"));
    assert!(!source.contains_key("approved_versions"));
    let story = source.remove("approved_story_source").unwrap();
    assert_eq!(story["path"], "backlog/stories/STORY-001.md");
    assert_eq!(story["basis"], "approved");
    assert_eq!(
        story["sha256"],
        qboot_core::hash::sha256_hex(
            proposal.inputs["sources"]["approved_story"]
                .as_str()
                .unwrap()
                .as_bytes()
        )
    );
    for field in [
        "approved_documents",
        "repository_sources",
        "manifest_declarations",
        "guidance",
        "assurance_registries",
    ] {
        let originals = proposal.inputs["sources"][field].as_array().unwrap();
        let rows = source.get_mut(field).unwrap().as_array_mut().unwrap();
        assert_eq!(rows.len(), originals.len());
        for (row, original) in rows.iter_mut().zip(originals) {
            if let Some(text) = original["text"].as_str() {
                assert_eq!(row["sha256"], qboot_core::hash::sha256_hex(text.as_bytes()));
                assert_eq!(
                    row["basis"],
                    if field == "approved_documents" {
                        "approved"
                    } else {
                        "observed"
                    }
                );
                for added in ["sha256", "basis"] {
                    if !original.as_object().unwrap().contains_key(added) {
                        row.as_object_mut().unwrap().remove(added);
                    }
                }
            }
        }
    }
    let original_source = expected["sources"].as_object_mut().unwrap();
    original_source.remove("sources");
    original_source.remove("approved_versions");
    assert_eq!(
        projected, expected,
        "every remaining normative field, row and source byte must match"
    );
}

async fn custom_reviewer_fixture(
    prompt: &str,
    extra: Vec<ScriptedCall>,
) -> (tempfile::TempDir, Engine, MockServer, String, String) {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    fs::create_dir_all(dir.path().join(".qboot/prompts")).unwrap();
    fs::write(
        dir.path().join(".qboot/prompts/feature-task-reviewer.md"),
        prompt,
    )
    .unwrap();
    let mut calls = vec![call("feature-designer", &design(dir.path()))];
    calls.extend(critics());
    calls.extend(extra);
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    attach(&engine, &server, dir.path());
    let (run, hash) = source(&engine).await;
    (dir, engine, server, run, hash)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn custom_feature_task_reviewers_cannot_drop_inputs_or_the_candidate() {
    let prompt = "+++\nrole='feature-task-reviewer'\nschema='feature_task_findings'\nmax_tokens=4000\n+++\nReview this proposed plan.\n=== TASK ===\nLens {{lens}}.\n";
    let mut extra = vec![call("feature-task-planner", &cards())];
    extra.extend(task_critics());
    let (dir, engine, server, run, hash) = custom_reviewer_fixture(prompt, extra).await;
    let Outcome::FeatureTasksProposed { path, reviewed, .. } = engine
        .run(Command::ProposeFeatureTasks {
            story: "STORY-001".into(),
            design_run_id: run,
            design_hash: hash,
        })
        .await
        .unwrap()
    else {
        panic!("task proposal")
    };
    assert!(reviewed);
    let proposal: FeatureTaskProposal =
        serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
    assert_lossless_task_inputs(&proposal);
    let inputs = serde_json::to_string(&proposal.model_inputs).unwrap();
    let candidate = proposal.candidate.as_ref().unwrap()["tasks"][0].to_string();
    for request in &server.requests()[7..] {
        let text = request.body["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|m| m["content"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains(&inputs));
        assert!(text.contains(&candidate));
    }
    assert_eq!(server.requests().len(), 12);
    assert!(server.failures().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn custom_feature_task_reviewers_must_keep_the_stage_role_and_schema() {
    for (role, schema) in [
        ("reviewer", "feature_task_findings"),
        ("feature-task-reviewer", "review_findings"),
        ("feature-task-reviewer", "spec_draft"),
    ] {
        let prompt = format!(
            "+++\nrole='{role}'\nschema='{schema}'\nmax_tokens=4000\n+++\nReview a proposed plan.\n=== TASK ===\nLens {{{{lens}}}}.\n"
        );
        let (dir, engine, server, run, hash) = custom_reviewer_fixture(&prompt, vec![]).await;
        let state = fs::read(dir.path().join(".qboot/state.toml")).unwrap();
        let error = engine
            .run(Command::ProposeFeatureTasks {
                story: "STORY-001".into(),
                design_run_id: run,
                design_hash: hash,
            })
            .await
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("retain its role and findings schema"),
            "{error}"
        );
        assert_eq!(server.requests().len(), 6);
        assert!(server.failures().is_empty());
        assert_eq!(
            fs::read(dir.path().join(".qboot/state.toml")).unwrap(),
            state
        );
        assert!(
            !dir.path()
                .join(".qboot/features/STORY-001/task-proposals")
                .exists()
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn literal_task_findings_keep_their_severity_and_require_a_fresh_repair_review() {
    let prompt = qboot_core::prompts::default_text("feature-task-reviewer").unwrap();
    let finding = json!({"lens":"gaps","findings":[{"severity":"blocking","claim":"Make the task boundary explicit.","evidence":{"kind":"excerpt","doc":"feature task proposal","excerpt":"Expose the existing addition operation."},"fix":"Clarify the bounded change estimate while preserving tests."}]});
    let mut extra = vec![call("feature-task-planner", &cards())];
    extra.extend(task_critics().into_iter().take(1));
    extra.push(call("feature-task-reviewer", &finding));
    extra.extend(task_critics().into_iter().skip(2));
    let mut repaired = cards();
    repaired["tasks"][0]["est_lines"] = 26.into();
    assert_ne!(repaired, cards());
    extra.push(call("feature-task-repairer", &repaired));
    extra.extend(task_critics());
    let (dir, engine, server, run, hash) = custom_reviewer_fixture(prompt, extra).await;
    let state = fs::read(dir.path().join(".qboot/state.toml")).unwrap();
    let Outcome::FeatureTasksProposed { path, reviewed, .. } = engine
        .run(Command::ProposeFeatureTasks {
            story: "STORY-001".into(),
            design_run_id: run,
            design_hash: hash,
        })
        .await
        .unwrap()
    else {
        panic!("task proposal")
    };
    let proposal: FeatureTaskProposal =
        serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
    assert!(reviewed);
    assert_eq!(proposal.candidate, Some(repaired));
    assert_eq!(proposal.ledger.attempts.len(), 2);
    assert!(!proposal.ledger.attempts[0].passed);
    assert_eq!(proposal.ledger.attempts[0].findings.len(), 1);
    assert_eq!(
        proposal.ledger.attempts[0].findings[0].severity,
        qboot_core::review::Severity::Blocking
    );
    assert_eq!(
        proposal.ledger.attempts[0].feature_critics[1].response_json,
        finding.to_string()
    );
    assert_eq!(proposal.ledger.attempts[1].feature_critics.len(), 5);
    assert_eq!(server.requests().len(), 18);
    assert_eq!(server.remaining(), 0);
    assert!(server.failures().is_empty());
    assert_eq!(
        fs::read(dir.path().join(".qboot/state.toml")).unwrap(),
        state
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_source_only_quote_cannot_be_admitted_as_a_task_candidate_excerpt() {
    let prompt = qboot_core::prompts::default_text("feature-task-reviewer").unwrap();
    let source = "Use Rust integration tests and the exact contract signatures.";
    let invalid = json!({"lens":"faithfulness","findings":[{"severity":"blocking","claim":"The required test approach is missing.","evidence":{"kind":"excerpt","doc":"CONVENTIONS.md","excerpt":source},"fix":"Use candidate/source contradiction evidence."}]});
    let extra = vec![
        call("feature-task-planner", &cards()),
        call("feature-task-reviewer", &invalid),
        call("feature-task-reviewer", &invalid),
    ];
    let (dir, engine, server, run, hash) = custom_reviewer_fixture(prompt, extra).await;
    let Outcome::FeatureTasksProposed { path, reviewed, .. } = engine
        .run(Command::ProposeFeatureTasks {
            story: "STORY-001".into(),
            design_run_id: run,
            design_hash: hash,
        })
        .await
        .unwrap()
    else {
        panic!("task proposal")
    };
    assert!(!reviewed);
    let proposal: FeatureTaskProposal =
        serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
    assert!(
        proposal.model_inputs.to_string().contains(source),
        "this is a real source quote, not invented evidence"
    );
    assert!(
        !proposal
            .candidate
            .as_ref()
            .unwrap()
            .to_string()
            .contains(source)
    );
    assert_eq!(
        proposal.ledger.stop,
        Some(qboot_core::review::StopReason::ModelFailure)
    );
    assert!(proposal.ledger.attempts[0].feature_critics.is_empty());
    assert_eq!(server.requests().len(), 9);
    assert_eq!(server.remaining(), 0);
    assert!(server.failures().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_planned_test_name_cannot_be_admitted_as_a_failing_task_check() {
    let prompt = qboot_core::prompts::default_text("feature-task-reviewer").unwrap();
    let invalid = json!({"lens":"faithfulness","findings":[{"severity":"blocking","claim":"The planned test has failed.","evidence":{"kind":"check","check":"library_is_callable"},"fix":"Keep the required test and verify its outcome."}]});
    let extra = vec![
        call("feature-task-planner", &cards()),
        call("feature-task-reviewer", &invalid),
        call("feature-task-reviewer", &invalid),
    ];
    let (dir, engine, server, run, hash) = custom_reviewer_fixture(prompt, extra).await;
    let Outcome::FeatureTasksProposed { path, reviewed, .. } = engine
        .run(Command::ProposeFeatureTasks {
            story: "STORY-001".into(),
            design_run_id: run,
            design_hash: hash,
        })
        .await
        .unwrap()
    else {
        panic!("task proposal")
    };
    assert!(!reviewed);
    let proposal: FeatureTaskProposal =
        serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
    assert_eq!(
        proposal.ledger.stop,
        Some(qboot_core::review::StopReason::ModelFailure)
    );
    assert!(proposal.ledger.attempts[0].feature_critics.is_empty());
    assert_eq!(server.requests().len(), 9);
    assert_eq!(server.remaining(), 0);
    assert!(server.failures().is_empty());
    assert!(
        proposal.candidate.as_ref().unwrap()["tasks"][0]["tests"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "library_is_callable")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn feature_task_reviews_use_their_own_role_and_keep_the_complete_inputs() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let mut calls = vec![call("feature-designer", &design(dir.path()))];
    calls.extend(critics());
    calls.push(call("feature-task-planner", &cards()));
    calls.extend(
        [
            "faithfulness",
            "gaps",
            "interface_consistency",
            "testability",
            "prose",
        ]
        .iter()
        .map(|lens| call("feature-task-reviewer", &json!({"lens":lens,"findings":[]}))),
    );
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    attach(&engine, &server, dir.path());
    let (design_run, design_hash) = source(&engine).await;
    let state = fs::read(dir.path().join(".qboot/state.toml")).unwrap();
    let ids = fs::read(dir.path().join(".qboot/ids.toml")).unwrap();
    let Outcome::FeatureTasksProposed {
        path,
        run_id,
        hash,
        reviewed,
        ..
    } = engine
        .run(Command::ProposeFeatureTasks {
            story: "STORY-001".into(),
            design_run_id: design_run.clone(),
            design_hash: design_hash.clone(),
        })
        .await
        .unwrap()
    else {
        panic!("private task proposal")
    };
    let proposal: FeatureTaskProposal =
        serde_json::from_slice(&fs::read(dir.path().join(&path)).unwrap()).unwrap();
    assert!(
        reviewed,
        "{:?}; mock failures: {:?}",
        proposal.ledger.notes,
        server.failures()
    );
    assert_eq!(server.requests().len(), 12);
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_lossless_task_inputs(&proposal);
    let inputs = serde_json::to_string(&proposal.model_inputs).unwrap();
    for request in &server.requests()[7..] {
        assert_eq!(
            request.body["response_format"]["json_schema"]["name"], "feature_task_findings",
            "a proposed task review must request its engine-bound literal evidence schema"
        );
        let schema = &request.body["response_format"]["json_schema"]["schema"];
        let kinds: Vec<_> =
            schema["properties"]["findings"]["items"]["properties"]["evidence"]["anyOf"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v["properties"]["kind"]["const"].as_str().unwrap())
                .collect();
        assert_eq!(kinds, ["excerpt", "contradiction"]);
        let messages = request.body["messages"].as_array().unwrap();
        let supplied = messages
            .iter()
            .filter_map(|m| m["content"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            supplied.contains(&inputs),
            "a scoped reviewer must keep every original input"
        );
    }
    assert_eq!(
        fs::read(dir.path().join(".qboot/state.toml")).unwrap(),
        state
    );
    assert_eq!(fs::read(dir.path().join(".qboot/ids.toml")).unwrap(), ids);
    let project = Project::load(dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let design = packet.retained_draft(&design_run, &design_hash).unwrap();
    let tasks = design.retained_tasks(&run_id, &hash).unwrap();
    tasks.require_current().unwrap();
    fs::create_dir_all(dir.path().join(".qboot/prompts")).unwrap();
    fs::write(
        dir.path().join(".qboot/prompts/feature-task-reviewer.md"),
        format!(
            "{}\nChanged outside the held review.\n",
            qboot_core::prompts::default_text("feature-task-reviewer").unwrap()
        ),
    )
    .unwrap();
    assert!(tasks.require_current().is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn framework_generates_reviewed_private_tasks_from_the_exact_retained_design() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let skill = "Use the approved arithmetic contract.\nKeep the public signature unchanged.\n";
    fs::create_dir_all(dir.path().join(".qboot/skills")).unwrap();
    fs::create_dir_all(dir.path().join(".qboot/guards")).unwrap();
    fs::write(dir.path().join(".qboot/skills/rust.md"), skill).unwrap();
    fs::write(
        dir.path().join(".qboot/skills/registry.toml"),
        toml::to_string(&json!({"version":1,"skills":[{"id":"rust-arithmetic","path":".qboot/skills/rust.md","sha256":qboot_core::hash::sha256_hex(skill.as_bytes()),"technology":"rust","traces":["R-CON-001"]}]})).unwrap(),
    ).unwrap();
    fs::write(
        dir.path().join(".qboot/guards/registry.toml"),
        "version=1\nguards=[]\n",
    )
    .unwrap();
    let expected = cards();
    let mut calls = vec![call("feature-designer", &design(dir.path()))];
    calls.extend(critics());
    calls.push(call("feature-task-planner", &expected));
    calls.extend(task_critics());
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    attach(&engine, &server, dir.path());
    let (run, hash) = source(&engine).await;
    let state = fs::read(dir.path().join(".qboot/state.toml")).unwrap();
    let ids = fs::read(dir.path().join(".qboot/ids.toml")).unwrap();
    let Outcome::FeatureTasksProposed {
        path,
        hash: saved_hash,
        reviewed: true,
        ..
    } = engine
        .run(Command::ProposeFeatureTasks {
            story: "STORY-001".into(),
            design_run_id: run.clone(),
            design_hash: hash.clone(),
        })
        .await
        .unwrap()
    else {
        panic!("reviewed private tasks")
    };
    let bytes = fs::read(dir.path().join(&path)).unwrap();
    assert_eq!(qboot_core::hash::sha256_hex(&bytes), saved_hash);
    let proposal: FeatureTaskProposal = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(proposal.candidate, Some(expected));
    assert_eq!(proposal.design_hash, hash);
    assert_eq!(proposal.design_run_id, run);
    assert_eq!(
        proposal
            .ledger
            .attempts
            .last()
            .unwrap()
            .feature_critics
            .len(),
        5
    );
    assert!(!proposal.blockers.is_empty());
    assert_eq!(
        fs::read(dir.path().join(".qboot/state.toml")).unwrap(),
        state
    );
    assert_eq!(fs::read(dir.path().join(".qboot/ids.toml")).unwrap(), ids);
    assert!(!dir.path().join("sprints/sprint-1").exists());
    assert_eq!(server.requests().len(), 12);
    assert_eq!(server.remaining(), 0);
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    let project = Project::load(dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let retained = packet.retained_draft(&run, &hash).unwrap();
    let tasks = retained
        .retained_tasks(&proposal.ledger.run_id, &saved_hash)
        .unwrap();
    assert_eq!(tasks.path(), path);
    assert_eq!(tasks.hash(), saved_hash);
    assert_eq!(tasks.proposal().design_hash, hash);
    tasks.require_current().unwrap();
    let assurance = tasks.assurance_inputs(6000).unwrap();
    assert_eq!(assurance.body()["task_source"]["path"], path);
    assert_eq!(assurance.body()["task_source"]["sha256"], saved_hash);
    assert_eq!(
        assurance.body()["tasks"],
        *proposal.candidate.as_ref().unwrap()
    );
    assert_eq!(assurance.body()["skills"][0]["text"], skill);
    assert_eq!(
        assurance.body()["skills"][0]["classification"],
        "unclassified"
    );
    assert_eq!(assurance.body()["guards"], json!([]));
    assert_eq!(assurance.body()["missing_registries"], json!([]));
    assert_eq!(assurance.body()["feature_sources"], *packet.body());
    assert_eq!(
        assurance.body()["planned_surfaces"],
        json!([
            {"task_key":"tmp:1","path":"src/lib.rs","kind":"planned_write","new_file":false,"classification":"unclassified"},
            {"task_key":"tmp:1","path":"tests/library.rs","kind":"planned_write","new_file":true,"classification":"unclassified"}
        ])
    );
    assert!(!assurance.body().to_string().contains("featureCritics"));
    for budget in [0, assurance.tokens() - 1] {
        assert!(matches!(
            tasks.assurance_inputs(budget),
            Err(qboot_core::error::CoreError::OverBudget { .. })
        ));
    }
    assert_eq!(
        tasks.assurance_inputs(assurance.tokens()).unwrap().body(),
        assurance.body()
    );
    let registry_path = dir.path().join(".qboot/skills/registry.toml");
    let registry_before = fs::read(&registry_path).unwrap();
    fs::write(
        &registry_path,
        [registry_before.as_slice(), b"\n# outside registry edit\n"].concat(),
    )
    .unwrap();
    assert!(assurance.require_current().is_err());
    assert!(
        tasks.assurance_inputs(6000).is_err(),
        "fresh observation cannot rebase the retained tasks"
    );
    fs::write(registry_path, registry_before).unwrap();
    assurance.require_current().unwrap();
    let skill_path = dir.path().join(".qboot/skills/rust.md");
    fs::write(&skill_path, "A changed skill clause.\n").unwrap();
    assert!(assurance.require_current().is_err());
    assert!(tasks.assurance_inputs(6000).is_err());
    fs::write(skill_path, skill).unwrap();
    assurance.require_current().unwrap();
    assert_eq!(
        fs::read(dir.path().join(".qboot/state.toml")).unwrap(),
        state
    );
    assert_eq!(fs::read(dir.path().join(".qboot/ids.toml")).unwrap(), ids);
    let original: Value = serde_json::from_slice(&bytes).unwrap();
    for fault in [
        "parent",
        "inputs",
        "model_inputs",
        "candidate",
        "missing_critic",
        "critic_input",
        "critic_schema",
        "author_role",
        "attempt_role",
        "hidden_blocker",
        "decision",
        "identity",
        "unfinished",
        "blockers",
    ] {
        let mut changed = original.clone();
        match fault {
            "parent" => changed["design_hash"] = "0".repeat(64).into(),
            "inputs" => changed["inputs"]["design"]["summary"] = "A changed design.".into(),
            "model_inputs" => {
                changed["model_inputs"]["design"]["summary"] = "A substituted model input.".into()
            }
            "candidate" => changed["candidate"]["tasks"][0]["est_lines"] = 151.into(),
            "missing_critic" => changed["ledger"]["attempts"][0]["featureCritics"] = json!([]),
            "critic_input" => {
                changed["ledger"]["attempts"][0]["featureCritics"][0]["inputsHash"] =
                    "0".repeat(64).into()
            }
            "author_role" => changed["ledger"]["authorRole"] = "task-carder".into(),
            "attempt_role" => changed["ledger"]["attempts"][0]["role"] = "repairer".into(),
            "critic_schema" => {
                // Rehash the outer record; stored schema data must not select the validator.
                changed["ledger"]["attempts"][0]["featureCritics"][0]["schemaHash"] =
                    qboot_core::review::artifact_hash(
                        SchemaStore::builtin()
                            .unwrap()
                            .bundled("review_findings")
                            .unwrap(),
                    )
                    .into();
            }
            "hidden_blocker" | "decision" => {
                let mut response = json!({"lens":"faithfulness","findings":[{"severity":"blocking","claim":"This boundary remains unresolved.","evidence":{"kind":"excerpt","doc":"feature task proposal","excerpt":"Expose the existing addition operation."},"fix":"Resolve the boundary."}]});
                if fault == "decision" {
                    response["findings"][0]["severity"] = "major".into();
                    response["findings"][0]["question_for_user"] = json!({"question":"Which callers should the change support?","why":"This fixes the feature boundary.","options":["Existing callers","New callers"],"proposed_default":"Existing callers","recommendation_reason":"This preserves the approved interface."});
                }
                changed["ledger"]["attempts"][0]["featureCritics"][0]["responseJson"] =
                    response.to_string().into();
                changed["ledger"]["attempts"][0]["featureCritics"][0]["responseHash"] =
                    qboot_core::review::artifact_hash(&response).into();
            }
            "identity" => changed["story"] = "STORY-002".into(),
            "unfinished" => changed["ledger"]["finishedAt"] = Value::Null,
            "blockers" => changed["blockers"] = json!([]),
            _ => unreachable!(),
        }
        let changed: FeatureTaskProposal = serde_json::from_value(changed).unwrap();
        let changed = serde_json::to_vec_pretty(&changed).unwrap();
        fs::write(dir.path().join(&path), &changed).unwrap();
        assert!(tasks.require_current().is_err(), "original handle: {fault}");
        assert!(
            retained
                .retained_tasks(
                    &proposal.ledger.run_id,
                    &qboot_core::hash::sha256_hex(&changed)
                )
                .is_err(),
            "rehashed record: {fault}"
        );
        assert_eq!(
            fs::read(dir.path().join(&path)).unwrap(),
            changed,
            "inspection must not repair {fault}"
        );
        fs::write(dir.path().join(&path), &bytes).unwrap();
        tasks.require_current().unwrap();
    }
    let request = server.requests()[6].body.to_string();
    assert!(request.contains("test_intentions"));
    assert!(request.contains("150"));
    assert!(
        !request.contains("featureCritics"),
        "prior verdicts must not be normative input"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn assurance_inputs_preserve_missing_registries_and_refuse_oversized_complete_skill_text() {
    for skill_count in [0, 1, 20] {
        let dir = tempfile::tempdir().unwrap();
        qboot_testkit::sprint0::write_project(dir.path()).unwrap();
        if skill_count > 0 {
            let skill = "Keep the exact source-bound clause. ".repeat(400)
                + "The final clause must never be silently removed.\n";
            assert!(skill.len() < 16 * 1024);
            fs::create_dir_all(dir.path().join(".qboot/skills")).unwrap();
            let skills: Vec<_> = (0..skill_count).map(|n| {
                let path = format!(".qboot/skills/rust-{n}.md");
                fs::write(dir.path().join(&path), &skill).unwrap();
                json!({"id":format!("rust-arithmetic-{n}"),"path":path,"sha256":qboot_core::hash::sha256_hex(skill.as_bytes()),"technology":"rust","traces":["R-CON-001"]})
            }).collect();
            fs::write(
                dir.path().join(".qboot/skills/registry.toml"),
                toml::to_string(&json!({"version":1,"skills":skills})).unwrap(),
            )
            .unwrap();
        }
        let mut calls = vec![call("feature-designer", &design(dir.path()))];
        calls.extend(critics());
        calls.push(call("feature-task-planner", &cards()));
        calls.extend(task_critics());
        let server = MockServer::start(Scenario::new(calls)).await.unwrap();
        let engine = Engine::open(dir.path(), false).unwrap();
        attach(&engine, &server, dir.path());
        let (run, hash) = source(&engine).await;
        let Outcome::FeatureTasksProposed {
            run_id: tasks_run,
            hash: tasks_hash,
            reviewed,
            path,
            ..
        } = engine
            .run(Command::ProposeFeatureTasks {
                story: "STORY-001".into(),
                design_run_id: run.clone(),
                design_hash: hash.clone(),
            })
            .await
            .unwrap()
        else {
            panic!("reviewed tasks")
        };
        let saved: FeatureTaskProposal =
            serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
        assert!(
            reviewed,
            "skill count {skill_count}: {:?}",
            saved.ledger.notes
        );
        let project = Project::load(dir.path()).unwrap();
        let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
        let packet = owner.packet(12000).unwrap();
        let retained = packet.retained_draft(&run, &hash).unwrap();
        let tasks = retained.retained_tasks(&tasks_run, &tasks_hash).unwrap();
        let state = fs::read(dir.path().join(".qboot/state.toml")).unwrap();
        let ids = fs::read(dir.path().join(".qboot/ids.toml")).unwrap();
        if skill_count == 20 {
            let Err(qboot_core::error::CoreError::Refused(message)) = tasks.assurance_inputs(12000)
            else {
                panic!("the complete repeated source population needs its own byte bound")
            };
            assert!(message.contains("256 KiB"), "{message}");
        } else if skill_count == 1 {
            let Err(qboot_core::error::CoreError::OverBudget {
                tokens,
                budget,
                slots,
            }) = tasks.assurance_inputs(12000)
            else {
                panic!("the entire skill text must be counted against the 6000-token cap")
            };
            assert_eq!(budget, 6000);
            assert!(tokens > budget);
            assert_eq!(slots.len(), 1);
            assert!(!slots[0].truncated);
        } else {
            let inputs = tasks.assurance_inputs(6000).unwrap();
            assert_eq!(
                inputs.body()["missing_registries"],
                json!([".qboot/skills/registry.toml", ".qboot/guards/registry.toml"])
            );
            assert_eq!(inputs.body()["skills"], json!([]));
            assert_eq!(inputs.body()["guards"], json!([]));
            assert!(
                inputs.body()["planned_surfaces"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|s| s["classification"] == "unclassified")
            );
            inputs.require_current().unwrap();
        }
        assert_eq!(
            fs::read(dir.path().join(".qboot/state.toml")).unwrap(),
            state
        );
        assert_eq!(fs::read(dir.path().join(".qboot/ids.toml")).unwrap(), ids);
        assert!(!dir.path().join("sprints/sprint-1").exists());
        assert_eq!(server.requests().len(), 12);
        assert_eq!(server.remaining(), 0);
        assert!(server.failures().is_empty());
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn task_boundaries_refuse_limits_invalid_traces_graphs_and_invented_context() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let mut calls = vec![call("feature-designer", &design(dir.path()))];
    calls.extend(critics());
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    attach(&engine, &server, dir.path());
    let (run, hash) = source(&engine).await;
    let project = Project::load(dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let retained = packet.retained_draft(&run, &hash).unwrap();
    let valid = cards();
    assert!(
        retained.check_tasks(&valid).is_empty(),
        "{:?}",
        retained.check_tasks(&valid)
    );
    for fault in [
        "lines",
        "trace",
        "criterion",
        "test",
        "extra_test",
        "cycle",
        "foreign_dependency",
        "context",
        "new_existing",
        "protected",
        "alias",
        "missing_input",
        "scope",
        "missing_test",
        "missing_implementation",
    ] {
        let mut v = valid.clone();
        match fault {
            "missing_test" => v["tasks"][0]["files"] = json!(["src/lib.rs"]),
            "missing_implementation" => v["tasks"][0]["files"] = json!(["new:tests/library.rs"]),
            "lines" => v["tasks"][0]["est_lines"] = 151.into(),
            "trace" => v["tasks"][0]["behaviour"][0]["traces"] = json!(["R-CON-999"]),
            "criterion" => v["tasks"][0]["behaviour"][0]["traces"] = json!(["R-CON-001"]),
            "test" => v["tasks"][0]["tests"][0]["covers"] = json!(["AC2"]),
            "extra_test" => v["tasks"][0]["tests"][0]["name"] = "unapproved_test".into(),
            "cycle" => v["tasks"][0]["depends_on"] = json!(["tmp:1"]),
            "foreign_dependency" => v["tasks"][0]["depends_on"] = json!(["TASK-001"]),
            "context" => v["tasks"][0]["context_files"] = json!(["missing.txt"]),
            "new_existing" => {
                v["tasks"][0]["files"] = json!(["new:src/lib.rs", "new:tests/library.rs"])
            }
            "protected" => {
                v["tasks"][0]["files"] = json!(["new:Docs/accepted.md", "new:tests/library.rs"])
            }
            "alias" => {
                v["tasks"][0]["files"] = json!(["src/lib.rs", "src/LIB.rs", "new:tests/library.rs"])
            }
            "missing_input" => v["tasks"][0]["context_files"] = json!(["docs/architecture.md"]),
            "scope" => {
                v["tasks"][0]["edit_scope"] = json!({"version":1,"files":[{"path":"src/lib.rs","source_sha256":"0".repeat(64),"spans":[{"start":0,"text":"invented"}]}]})
            }
            _ => unreachable!(),
        }
        assert!(!retained.check_tasks(&v).is_empty(), "{fault}");
    }
    assert_eq!(server.requests().len(), 6);
    fs::write(dir.path().join(retained.path()), b"changed parent").unwrap();
    assert!(
        retained
            .task_review_spec(
                &Client::new(
                    ModelConfig::default(),
                    Capabilities::for_profile(ServerProfile::LlamaCpp),
                    Arc::new(SchemaStore::builtin().unwrap())
                )
                .unwrap(),
                "stale-control".into()
            )
            .is_err()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn task_critic_questions_stop_without_changing_their_recorded_severity() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let mut calls = vec![call("feature-designer", &design(dir.path()))];
    calls.extend(critics());
    calls.push(call("feature-task-planner", &cards()));
    let question = json!({"lens":"faithfulness","findings":[{"severity":"major","claim":"The caller boundary needs an operator decision.","evidence":{"kind":"excerpt","doc":"feature task proposal","excerpt":"Expose the existing addition operation."},"question_for_user":{"question":"Which callers should this change support?","why":"The answer fixes the feature boundary.","options":["Existing callers","Existing and new callers"],"proposed_default":"Existing callers","recommendation_reason":"The retained design preserves the current public interface."}}]});
    calls.push(call("feature-task-reviewer", &question));
    calls.extend(task_critics().into_iter().skip(1));
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    attach(&engine, &server, dir.path());
    let (run, hash) = source(&engine).await;
    let Outcome::FeatureTasksProposed { path, reviewed, .. } = engine
        .run(Command::ProposeFeatureTasks {
            story: "STORY-001".into(),
            design_run_id: run,
            design_hash: hash,
        })
        .await
        .unwrap()
    else {
        panic!("private task proposal")
    };
    assert!(
        !reviewed,
        "an unanswered operator question cannot authorize a pass"
    );
    let proposal: FeatureTaskProposal =
        serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
    assert_eq!(
        proposal.ledger.stop,
        Some(qboot_core::review::StopReason::OperatorDecision)
    );
    assert_eq!(
        proposal.ledger.attempts[0].findings[0].severity,
        qboot_core::review::Severity::Major
    );
    assert!(
        proposal.ledger.attempts[0].findings[0]
            .question_prompt
            .is_some()
    );
    assert_eq!(server.requests().len(), 12);
    assert!(server.failures().is_empty(), "{:?}", server.failures());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exhausted_task_critic_evidence_is_retained_as_unreviewed() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let invalid = json!({"lens":"faithfulness","findings":[{"severity":"blocking","claim":"An approved source requires another policy.","evidence":{"kind":"contradiction","excerpt":"Expose the existing addition operation.","against":"This policy does not exist in any source."},"fix":"Use literal source evidence."}]});
    let mut calls = vec![call("feature-designer", &design(dir.path()))];
    calls.extend(critics());
    calls.push(call("feature-task-planner", &cards()));
    calls.push(call("feature-task-reviewer", &invalid));
    calls.push(call("feature-task-reviewer", &invalid));
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    attach(&engine, &server, dir.path());
    let (run, hash) = source(&engine).await;
    let Outcome::FeatureTasksProposed { path, reviewed, .. } = engine
        .run(Command::ProposeFeatureTasks {
            story: "STORY-001".into(),
            design_run_id: run,
            design_hash: hash,
        })
        .await
        .unwrap()
    else {
        panic!("private task draft")
    };
    assert!(!reviewed);
    let proposal: FeatureTaskProposal =
        serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
    assert_eq!(
        proposal.ledger.stop,
        Some(qboot_core::review::StopReason::ModelFailure)
    );
    assert!(!proposal.ledger.attempts[0].passed);
    assert!(proposal.ledger.attempts[0].lenses.is_empty());
    assert!(proposal.ledger.attempts[0].feature_critics.is_empty());
    assert_eq!(server.requests().len(), 9);
    assert!(server.failures().is_empty(), "{:?}", server.failures());
    assert_eq!(server.remaining(), 0);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pending_upstream_changes_stop_task_generation_before_any_new_call() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let mut v = design(dir.path());
    v["upstream_changes"] = json!([{"path":"docs/architecture.md","change":"Expand the caller scope.","why":"A proposed scope expansion still needs approval."}]);
    let mut calls = vec![call("feature-designer", &v)];
    calls.extend(critics());
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    attach(&engine, &server, dir.path());
    let (run, hash) = source(&engine).await;
    let error = engine
        .run(Command::ProposeFeatureTasks {
            story: "STORY-001".into(),
            design_run_id: run,
            design_hash: hash,
        })
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("approve upstream changes"),
        "{error}"
    );
    assert_eq!(server.requests().len(), 6);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_outside_edit_during_task_authoring_cannot_be_adopted_as_a_new_baseline() {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let target = dir.path().join("src/lib.rs");
    let mut calls = vec![call("feature-designer", &design(dir.path()))];
    calls.extend(critics());
    calls.push(
        call("feature-task-planner", &cards())
            .before_reply(move || fs::write(&target, "// outside change\n").unwrap()),
    );
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    attach(&engine, &server, dir.path());
    let (run, hash) = source(&engine).await;
    assert!(
        engine
            .run(Command::ProposeFeatureTasks {
                story: "STORY-001".into(),
                design_run_id: run,
                design_hash: hash
            })
            .await
            .is_err()
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("src/lib.rs")).unwrap(),
        "// outside change\n"
    );
    assert!(
        !dir.path()
            .join(".qboot/features/STORY-001/task-proposals")
            .exists()
    );
    assert_eq!(server.requests().len(), 7);
}

async fn task_budget_fixture(
    overrides: Vec<(&str, String)>,
    extra: Vec<ScriptedCall>,
) -> (tempfile::TempDir, Engine, MockServer, String, String) {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    fs::create_dir_all(dir.path().join(".qboot/prompts")).unwrap();
    for (role, text) in overrides {
        fs::write(dir.path().join(format!(".qboot/prompts/{role}.md")), text).unwrap();
    }
    let mut calls = vec![call("feature-designer", &design(dir.path()))];
    calls.extend(critics());
    calls.extend(extra);
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    attach(&engine, &server, dir.path());
    let (run, hash) = source(&engine).await;
    (dir, engine, server, run, hash)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn custom_feature_task_repairs_cannot_drop_sources_candidate_failures_or_history() {
    let prompt = "+++\nrole='feature-task-repairer'\nschema='task_cards'\nmax_tokens=8000\n+++\nRepair the plan.\n=== TASK ===\nReturn corrected JSON.\n";
    let mut bad = cards();
    bad["tasks"][0]["est_lines"] = 151.into();
    let mut extra = vec![
        call("feature-task-planner", &bad),
        call("feature-task-repairer", &cards()),
    ];
    extra.extend(task_critics());
    let (dir, engine, server, run, hash) =
        task_budget_fixture(vec![("feature-task-repairer", prompt.into())], extra).await;
    let state = fs::read(dir.path().join(".qboot/state.toml")).unwrap();
    let ids = fs::read(dir.path().join(".qboot/ids.toml")).unwrap();
    let Outcome::FeatureTasksProposed {
        path,
        run_id,
        hash: tasks_hash,
        reviewed,
        ..
    } = engine
        .run(Command::ProposeFeatureTasks {
            story: "STORY-001".into(),
            design_run_id: run.clone(),
            design_hash: hash.clone(),
        })
        .await
        .unwrap()
    else {
        panic!("task proposal")
    };
    let proposal: FeatureTaskProposal =
        serde_json::from_slice(&fs::read(dir.path().join(&path)).unwrap()).unwrap();
    assert!(reviewed, "{:?}", proposal.ledger.notes);
    assert_lossless_task_inputs(&proposal);
    assert_eq!(proposal.candidate, Some(cards()));
    let text = server.requests()[7].body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|message| message["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains(&proposal.model_inputs.to_string()));
    assert!(text.contains(&bad.to_string()));
    assert!(text.contains("150"));
    assert!(text.contains("feature-task-planner (failed)"));
    assert_eq!(server.requests().len(), 13);
    assert_eq!(server.remaining(), 0);
    assert!(server.failures().is_empty());
    let project = Project::load(dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let design = packet.retained_draft(&run, &hash).unwrap();
    let retained = design.retained_tasks(&run_id, &tasks_hash).unwrap();
    retained.require_current().unwrap();
    let changed = format!("{prompt}\nAn outside repair instruction.\n");
    fs::write(
        dir.path().join(".qboot/prompts/feature-task-repairer.md"),
        changed,
    )
    .unwrap();
    assert!(retained.require_current().is_err());
    assert!(design.retained_tasks(&run_id, &tasks_hash).is_err());
    assert_eq!(
        fs::read(dir.path().join(".qboot/state.toml")).unwrap(),
        state
    );
    assert_eq!(fs::read(dir.path().join(".qboot/ids.toml")).unwrap(), ids);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn custom_feature_task_producers_must_keep_the_stage_role_and_schema() {
    for (file, role, schema) in [
        ("feature-task-planner", "task-carder", "task_cards"),
        ("feature-task-planner", "feature-task-planner", "spec_draft"),
        ("feature-task-repairer", "repairer", "task_cards"),
        (
            "feature-task-repairer",
            "feature-task-repairer",
            "spec_draft",
        ),
    ] {
        let prompt = format!(
            "+++\nrole='{role}'\nschema='{schema}'\nmax_tokens=8000\n+++\nPlan this feature.\n=== TASK ===\nReturn JSON.\n"
        );
        let (dir, engine, server, run, hash) =
            task_budget_fixture(vec![(file, prompt)], vec![]).await;
        let state = fs::read(dir.path().join(".qboot/state.toml")).unwrap();
        let ids = fs::read(dir.path().join(".qboot/ids.toml")).unwrap();
        let error = engine
            .run(Command::ProposeFeatureTasks {
                story: "STORY-001".into(),
                design_run_id: run,
                design_hash: hash,
            })
            .await
            .unwrap_err();
        assert!(error.to_string().contains("retain"), "{error}");
        assert_eq!(server.requests().len(), 6);
        assert!(server.failures().is_empty());
        assert!(
            !dir.path()
                .join(".qboot/features/STORY-001/task-proposals")
                .exists()
        );
        assert_eq!(
            fs::read(dir.path().join(".qboot/state.toml")).unwrap(),
            state
        );
        assert_eq!(fs::read(dir.path().join(".qboot/ids.toml")).unwrap(), ids);
    }
}

fn assert_task_budget_witness(root: &Path) {
    let logs: Vec<Value> = fs::read_dir(root.join(".qboot/log/calls"))
        .unwrap()
        .map(|entry| serde_json::from_slice(&fs::read(entry.unwrap().path()).unwrap()).unwrap())
        .collect();
    let failed = logs
        .iter()
        .find(|v| {
            v["scope"] == "feature-tasks:STORY-001" && v["error_code"] == "model.input_budget"
        })
        .unwrap();
    assert_eq!(failed["input_limit_tokens"], 6000);
    let last = failed["attempts"].as_array().unwrap().last().unwrap();
    assert!(qboot_model::tokens::estimate(&last["request"].to_string()).tokens > 6000);
    assert_eq!(last["error_code"], "model.input_budget");
}

async fn assert_complete_task_call_limit(stage: &str) {
    let (role, schema, output) = match stage {
        "author" => ("feature-task-planner", "task_cards", 6000),
        "critic" => ("feature-task-reviewer", "feature_task_findings", 4000),
        _ => ("feature-task-repairer", "task_cards", 8000),
    };
    let prompt = format!(
        "+++\nrole='{role}'\nschema='{schema}'\nmax_tokens={output}\n+++\n{}\nKEEP_THE_FINAL_REQUIRED_INSTRUCTION\n=== TASK ===\nPreserve every required source and test.\n",
        "Preserve every supplied source. ".repeat(400)
    );
    let mut initial = cards();
    if stage == "repair" {
        initial["tasks"][0]["est_lines"] = 151.into();
    }
    let mut extra = vec![call("feature-task-planner", &initial)];
    if stage == "repair" {
        extra.push(call("feature-task-repairer", &cards()));
    }
    extra.extend(task_critics());
    let (dir, engine, server, run, hash) = task_budget_fixture(vec![(role, prompt)], extra).await;
    let state = fs::read(dir.path().join(".qboot/state.toml")).unwrap();
    let ids = fs::read(dir.path().join(".qboot/ids.toml")).unwrap();
    let result = engine
        .run(Command::ProposeFeatureTasks {
            story: "STORY-001".into(),
            design_run_id: run,
            design_hash: hash,
        })
        .await;
    if stage == "author" {
        let error = result.unwrap_err();
        assert!(error.to_string().contains("input tokens"), "{error}");
        assert_eq!(server.requests().len(), 6);
        assert!(
            !dir.path()
                .join(".qboot/features/STORY-001/task-proposals")
                .exists()
        );
    } else {
        let Outcome::FeatureTasksProposed { path, reviewed, .. } = result.unwrap() else {
            panic!("task proposal")
        };
        assert!(!reviewed, "oversized {stage} must not approve a draft");
        let proposal: FeatureTaskProposal =
            serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
        assert_eq!(
            proposal.ledger.stop,
            Some(qboot_core::review::StopReason::TooLarge)
        );
        assert_eq!(server.requests().len(), 7);
    }
    assert_task_budget_witness(dir.path());
    assert_eq!(
        fs::read(dir.path().join(".qboot/state.toml")).unwrap(),
        state
    );
    assert_eq!(fs::read(dir.path().join(".qboot/ids.toml")).unwrap(), ids);
    assert!(server.failures().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn complete_task_call_limits_include_custom_author_instructions() {
    assert_complete_task_call_limit("author").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn complete_task_call_limits_include_custom_critic_instructions() {
    assert_complete_task_call_limit("critic").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn complete_task_call_limits_include_custom_repair_instructions() {
    assert_complete_task_call_limit("repair").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_task_critic_retry_cannot_cross_the_complete_request_limit() {
    let malformed = "This is not JSON. ".repeat(240);
    assert!(malformed.chars().count() >= 4000);
    let mut extra = vec![
        call("feature-task-planner", &cards()),
        ScriptedCall::new("feature-task-reviewer", &malformed),
    ];
    extra.extend(task_critics());
    // Keep this synthetic boundary case near the cap after instruction compaction.
    let prompt = qboot_core::prompts::default_text("feature-task-reviewer")
        .unwrap()
        .replace(
            "=== TASK ===",
            &format!(
                "{}\n=== TASK ===",
                "Keep the complete required source context. ".repeat(40)
            ),
        );
    let (dir, engine, server, run, hash) =
        task_budget_fixture(vec![("feature-task-reviewer", prompt)], extra).await;
    let Outcome::FeatureTasksProposed { path, reviewed, .. } = engine
        .run(Command::ProposeFeatureTasks {
            story: "STORY-001".into(),
            design_run_id: run,
            design_hash: hash,
        })
        .await
        .unwrap()
    else {
        panic!("task proposal")
    };
    assert!(!reviewed);
    let proposal: FeatureTaskProposal =
        serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
    assert_eq!(
        proposal.ledger.stop,
        Some(qboot_core::review::StopReason::TooLarge)
    );
    assert_eq!(
        server.requests().len(),
        8,
        "second critic attempt must not be sent"
    );
    assert_eq!(server.remaining(), 5);
    assert!(server.failures().is_empty());
    assert_task_budget_witness(dir.path());
    for request in &server.requests()[6..] {
        assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
    }
}
