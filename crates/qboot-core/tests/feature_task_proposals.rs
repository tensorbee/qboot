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
    calls.push(call("task-carder", &expected));
    calls.extend(critics());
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
        "candidate",
        "missing_critic",
        "critic_input",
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
            "candidate" => changed["candidate"]["tasks"][0]["est_lines"] = 151.into(),
            "missing_critic" => changed["ledger"]["attempts"][0]["featureCritics"] = json!([]),
            "critic_input" => {
                changed["ledger"]["attempts"][0]["featureCritics"][0]["inputsHash"] =
                    "0".repeat(64).into()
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
        calls.push(call("task-carder", &cards()));
        calls.extend(critics());
        let server = MockServer::start(Scenario::new(calls)).await.unwrap();
        let engine = Engine::open(dir.path(), false).unwrap();
        attach(&engine, &server, dir.path());
        let (run, hash) = source(&engine).await;
        let Outcome::FeatureTasksProposed {
            run_id: tasks_run,
            hash: tasks_hash,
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
            panic!("reviewed tasks")
        };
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
    calls.push(call("task-carder", &cards()));
    let question = json!({"lens":"faithfulness","findings":[{"severity":"major","claim":"The caller boundary needs an operator decision.","evidence":{"kind":"excerpt","doc":"feature task proposal","excerpt":"Expose the existing addition operation."},"question_for_user":{"question":"Which callers should this change support?","why":"The answer fixes the feature boundary.","options":["Existing callers","Existing and new callers"],"proposed_default":"Existing callers","recommendation_reason":"The retained design preserves the current public interface."}}]});
    calls.push(call("reviewer", &question));
    calls.extend(critics().into_iter().skip(1));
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
    calls.push(call("task-carder", &cards()));
    calls.push(call("reviewer", &invalid));
    calls.push(call("reviewer", &invalid));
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
        call("task-carder", &cards())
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
