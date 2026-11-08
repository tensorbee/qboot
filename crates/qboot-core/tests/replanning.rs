//! An accepted model review proposes a plan; only operator approval activates it.
#![allow(clippy::unwrap_used)]
use qboot_core::{
    engine::{Command, Engine},
    project::Project,
};
use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
use serde_json::json;
use std::{fs, sync::Arc};

use qboot_core::{engine::Outcome, sprint0::proposal};
fn cards() -> serde_json::Value {
    json!({"tasks":[{"key":"tmp:1","title":"Connect addition","story":"sprint0","files":["src/lib.rs","new:tests/add.rs"],"contract":{"language":"rust","code":"pub fn add(a: i32, b: i32) -> i32;"},"behaviour":[{"text":"Expose the approved addition function","traces":["R-CON-001"]}],"tests":[{"name":"adds_values","covers":["R-CON-001"]}],"edge_cases":[],"depends_on":[],"est_lines":30,"context_files":["CONVENTIONS.md"]}]})
}
async fn setup() -> (tempfile::TempDir, Engine, MockServer, String, String) {
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let config = dir.path().join("qboot.toml");
    fs::write(
        &config,
        format!(
            "{}\n[planning]\nrun_code_loop=false\n",
            fs::read_to_string(&config).unwrap()
        ),
    )
    .unwrap();
    let cards = cards();
    let server = MockServer::start(Scenario::new(vec![
        ScriptedCall::new("task-carder", &cards.to_string()),
        ScriptedCall::new(
            "reviewer",
            &json!({"lens":"completeness","findings":[]}).to_string(),
        ),
    ]))
    .await
    .unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
    engine.set_model(Some(Arc::new(
        Client::new(
            ModelConfig {
                base_url: server.base_url(),
                ..ModelConfig::default()
            },
            Capabilities::for_profile(ServerProfile::LlamaCpp),
            Arc::new(SchemaStore::builtin().unwrap()),
        )
        .unwrap(),
    )));
    let Outcome::PlanProposed { run_id, hash } = engine.run(Command::PlanSprint0).await.unwrap()
    else {
        panic!("reviewed proposal missing")
    };
    (dir, engine, server, run_id, hash)
}
fn tree(root: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn collect(
        root: &std::path::Path,
        dir: &std::path::Path,
        out: &mut std::collections::BTreeMap<String, Vec<u8>>,
    ) {
        for item in fs::read_dir(dir).unwrap() {
            let path = item.unwrap().path();
            if path.is_dir() {
                collect(root, &path, out);
            } else {
                out.insert(
                    path.strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .to_string(),
                    fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    collect(root, root, &mut out);
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn planning_produces_a_reviewed_proposal_without_activating_or_running_it() {
    let (dir, engine, server, run_id, hash) = setup().await;
    let original = Project::load(dir.path())
        .unwrap()
        .state
        .get(qboot_core::Layer::Backlog)
        .approved_hash;
    assert!(
        !dir.path().join(qboot_core::sprint0::PLAN).exists(),
        "model review cannot activate an unapproved sprint plan"
    );
    assert!(!dir.path().join("tests/add.rs").exists());
    assert!(!engine.snapshot().sprint0_ready);
    assert!(
        engine
            .snapshot()
            .sprint0
            .as_ref()
            .unwrap()
            .proposal
            .as_ref()
            .unwrap()
            .blocked
            .is_none()
    );
    let preview = proposal::current(dir.path()).unwrap().unwrap();
    assert_eq!(preview.hash, hash);
    let before = tree(dir.path());
    assert!(
        engine
            .run(Command::ApproveSprint0 {
                run_id: run_id.clone(),
                hash: "wrong".into()
            })
            .await
            .is_err()
    );
    assert_eq!(tree(dir.path()), before);
    let readonly = Engine::open(dir.path(), true).unwrap();
    assert!(
        readonly
            .run(Command::ApproveSprint0 {
                run_id: run_id.clone(),
                hash: hash.clone()
            })
            .await
            .is_err()
    );
    drop(readonly);
    engine.set_model(None); // Approval is a local operator action.
    engine
        .run(Command::ApproveSprint0 {
            run_id: run_id.clone(),
            hash: hash.clone(),
        })
        .await
        .unwrap();
    for file in &preview.body.files {
        assert_eq!(
            fs::read_to_string(dir.path().join(&file.path)).unwrap(),
            file.content
        );
    }
    assert!(
        !dir.path().join("tests/add.rs").exists(),
        "approval and execution are separate"
    );
    assert!(!engine.snapshot().sprint0_ready);
    assert!(qboot_core::sprint0::review_gate(&Project::load(dir.path()).unwrap(), false).passed);
    let after = tree(dir.path());
    assert!(
        engine
            .run(Command::ApproveSprint0 { run_id, hash })
            .await
            .is_err()
    );
    assert_eq!(
        tree(dir.path()),
        after,
        "approval cannot be replayed as a fresh activation"
    );
    assert_eq!(
        Project::load(dir.path())
            .unwrap()
            .state
            .get(qboot_core::Layer::Backlog)
            .approved_hash,
        original
    );
    assert_eq!(server.requests().len(), 2);
    assert!(server.failures().is_empty());
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_code_permission_change_after_preview_refuses_approval_without_writing() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, engine, server, run_id, hash) = setup().await;
    let preview = proposal::current(dir.path()).unwrap().unwrap();
    assert!(preview.body.context_metadata.contains_key("@code-files"));
    fs::set_permissions(
        dir.path().join("src/lib.rs"),
        fs::Permissions::from_mode(0o444),
    )
    .unwrap();
    let before = tree(dir.path());
    let error = engine
        .run(Command::ApproveSprint0 { run_id, hash })
        .await
        .unwrap_err();
    assert!(error.to_string().contains("permissions changed"), "{error}");
    assert_eq!(tree(dir.path()), before);
    assert!(!dir.path().join(qboot_core::sprint0::PLAN).exists());
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn approval_rejects_changed_inputs_without_writing_anything() {
    for target in [
        "src/lib.rs",
        "qboot.toml",
        ".qboot/ids.toml",
        ".qboot/code/TASK-001.toml",
        ".qboot/execution/sprint-0.json",
        proposal::KEY,
    ] {
        let (dir, engine, server, run_id, hash) = setup().await;
        let path = dir.path().join(target);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        if target.ends_with("qboot.toml") {
            let mut text = fs::read_to_string(&path).unwrap();
            text.push_str("\n[unrelated_policy]\nchanged=true\n");
            fs::write(&path, text).unwrap();
        } else {
            fs::write(&path, "outside change\n").unwrap();
        }
        let before = tree(dir.path());
        assert!(
            engine
                .run(Command::ApproveSprint0 { run_id, hash })
                .await
                .is_err(),
            "{target}"
        );
        assert_eq!(tree(dir.path()), before, "{target} must not be overwritten");
        assert_eq!(server.requests().len(), 2);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rehashed_preview_cannot_change_allocator_or_override_deterministic_failures() {
    let (dir, _engine, _server, run, _) = setup().await;
    let original = proposal::load(dir.path(), &run).unwrap();
    let project = Project::load(dir.path()).unwrap();
    let ledger = qboot_core::review::load_ledger(dir.path(), &run).unwrap();
    let mut changed = original.clone();
    changed
        .body
        .original_ids
        .high_water
        .insert("TASK".into(), 100);
    let mut rendering = project.clone();
    rendering.ids = changed.body.original_ids.clone();
    let delta = qboot_core::sprint0::apply(&rendering, &serde_json::from_value(cards()).unwrap());
    changed.body.files = delta
        .files
        .iter()
        .filter(|(p, _)| p.ends_with(".md"))
        .map(|(path, content)| qboot_core::code_loop::CodeFile {
            path: path.clone(),
            content: content.clone(),
        })
        .collect();
    changed.body.reserved_ids = qboot_core::ids::Ids::parse(
        qboot_core::project::IDS,
        &delta
            .files
            .iter()
            .find(|(p, _)| p == qboot_core::project::IDS)
            .unwrap()
            .1,
    )
    .unwrap();
    changed.hash = qboot_core::hash::sha256_hex(&serde_json::to_vec(&changed.body).unwrap());
    assert!(changed.verify(&project, &ledger).is_err());
    let mut ledger = ledger;
    ledger.status = qboot_core::review::ReviewStatus::Overridden;
    ledger.attempts.last_mut().unwrap().passed = false;
    ledger.attempts.last_mut().unwrap().failing_checks = 1;
    ledger.attempts.last_mut().unwrap().digest = vec!["deterministic: forbidden file".into()];
    changed = original;
    changed.body.review_reason = Some("operator says okay".into());
    changed.hash = qboot_core::hash::sha256_hex(&serde_json::to_vec(&changed.body).unwrap());
    assert!(changed.verify(&project, &ledger).is_err());
}

fn set_model(engine: &Engine, server: &MockServer) {
    engine.set_model(Some(Arc::new(
        Client::new(
            ModelConfig {
                base_url: server.base_url(),
                ..ModelConfig::default()
            },
            Capabilities::for_profile(ServerProfile::LlamaCpp),
            Arc::new(SchemaStore::builtin().unwrap()),
        )
        .unwrap(),
    )));
}
fn response(role: &str, value: serde_json::Value) -> ScriptedCall {
    ScriptedCall::new(role, &value.to_string())
}
fn clear(lens: &str) -> ScriptedCall {
    response("reviewer", json!({"lens": lens,"findings":[]}))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn replacement_preserves_accepted_work_and_archives_its_observed_predecessor() {
    let (dir, engine, _, run_id, hash) = setup().await;
    engine
        .run(Command::ApproveSprint0 { run_id, hash })
        .await
        .unwrap();
    let implementation = MockServer::start(Scenario::new(vec![
        response("test-writer",json!({"files":[{"path":"tests/add.rs","content":"// R-CON-001: addition returns the sum.\n#[test] fn adds_values() { assert_eq!(sample::add(1, 2), 3); }\n"}]})), clear("spec_conformance"),
        response("implementer",json!({"files":[{"path":"src/lib.rs","content":"pub fn add(a: i32, b: i32) -> i32 { a + b }\n"}]})), clear("spec_conformance"),clear("edge_cases"),
    ])).await.unwrap();
    set_model(&engine, &implementation);
    engine
        .run(Command::RunCodeTask {
            task_id: "TASK-001".into(),
        })
        .await
        .unwrap();
    assert!(qboot_core::code_loop::accepted(
        &Project::load(dir.path()).unwrap(),
        &qboot_core::code_loop::load(&Project::load(dir.path()).unwrap(), "TASK-001")
    ));
    let keep: std::collections::BTreeMap<_, _> = [
        "src/lib.rs",
        "tests/add.rs",
        "sprints/sprint-0/tasks/TASK-001.md",
        ".qboot/code/TASK-001.toml",
    ]
    .into_iter()
    .map(|p| (p, fs::read(dir.path().join(p)).unwrap()))
    .collect();
    let old_plan = fs::read(dir.path().join(qboot_core::sprint0::PLAN)).unwrap();
    let old_history = fs::read(dir.path().join(qboot_core::execution::HISTORY)).unwrap();
    // Model a separately reviewed/reapproved architecture revision, exactly as
    // the execution freshness regression does; planning cannot grant this approval.
    let path = dir.path().join("docs/architecture.md");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(
        path,
        format!("{text}\nThe path has an additional audit boundary. [R-CON-001]\n"),
    )
    .unwrap();
    let mut project = Project::load(dir.path()).unwrap();
    let backlog = project.state.get(qboot_core::Layer::Backlog).clone();
    let (hash, files) = qboot_core::hash::approval_hash(
        dir.path(),
        &qboot_core::hash::layer_artifacts(dir.path(), qboot_core::Layer::Architecture),
    )
    .unwrap();
    project
        .state
        .get_mut(qboot_core::Layer::Architecture)
        .approved_hash = Some(hash);
    project
        .state
        .get_mut(qboot_core::Layer::Architecture)
        .artifact_hashes = files;
    fs::write(
        dir.path().join(qboot_core::project::STATE),
        project.state.write(),
    )
    .unwrap();
    assert!(!qboot_core::sprint0::review_gate(&Project::load(dir.path()).unwrap(), false).passed);
    let mut replacement = cards();
    replacement["tasks"][0]["files"] = json!(["src/lib.rs", "new:tests/replacement.rs"]);
    replacement["tasks"][0]["tests"][0]["name"] = json!("replacement_adds_values");
    let replan = MockServer::start(Scenario::new(vec![
        response("task-carder", replacement),
        clear("completeness"),
    ]))
    .await
    .unwrap();
    set_model(&engine, &replan);
    let Outcome::PlanProposed { run_id, hash } = engine.run(Command::ProposeSprint0).await.unwrap()
    else {
        panic!("replacement missing")
    };
    assert_eq!(
        fs::read(dir.path().join(qboot_core::sprint0::PLAN)).unwrap(),
        old_plan
    );
    assert_eq!(
        fs::read(dir.path().join(qboot_core::execution::HISTORY)).unwrap(),
        old_history
    );
    for (path, bytes) in &keep {
        assert_eq!(fs::read(dir.path().join(path)).unwrap(), *bytes);
    }
    let state_path = dir.path().join(qboot_core::project::STATE);
    let reviewed_state = fs::read(&state_path).unwrap();
    let mut changed = Project::load(dir.path()).unwrap().state;
    changed
        .review
        .remove("sprints/sprint-0/tasks/TASK-001.md/tests");
    fs::write(&state_path, changed.write()).unwrap();
    let before = tree(dir.path());
    assert!(
        engine
            .run(Command::ApproveSprint0 {
                run_id: run_id.clone(),
                hash: hash.clone()
            })
            .await
            .is_err()
    );
    assert_eq!(
        tree(dir.path()),
        before,
        "state-only loss of frozen protection cannot be merged into approval"
    );
    fs::write(&state_path, &reviewed_state).unwrap();
    let reviewed_ledger =
        fs::read(dir.path().join(qboot_core::review::ledger_path(&run_id))).unwrap();
    engine
        .run(Command::ApproveSprint0 {
            run_id: run_id.clone(),
            hash,
        })
        .await
        .unwrap();
    assert_eq!(
        fs::read(dir.path().join(qboot_core::review::ledger_path(&run_id))).unwrap(),
        reviewed_ledger,
        "activation cannot rewrite its model review"
    );
    let project = Project::load(dir.path()).unwrap();
    assert_eq!(qboot_core::sprint0::task_ids(&project), vec!["TASK-002"]);
    assert_eq!(project.state.get(qboot_core::Layer::Backlog), backlog);
    assert!(qboot_core::sprint0::review_gate(&project, false).passed);
    assert!(
        !qboot_core::sprint0::review_gate(&project, true).passed,
        "old acceptance cannot become current evidence"
    );
    assert!(!engine.snapshot().sprint0_ready);
    for (path, bytes) in &keep {
        assert_eq!(fs::read(dir.path().join(path)).unwrap(), *bytes);
    }
    let envelope = proposal::load(dir.path(), &run_id).unwrap();
    let receipt = proposal::approval(dir.path(), &envelope).unwrap();
    let archive: proposal::Archive = serde_json::from_slice(
        &fs::read(dir.path().join(proposal::archive_path(&run_id))).unwrap(),
    )
    .unwrap();
    fn decode(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }
    assert_eq!(
        decode(
            archive.files[qboot_core::sprint0::PLAN]
                .observed_hex
                .as_ref()
                .unwrap()
        ),
        old_plan
    );
    assert_eq!(decode(archive.history_hex.as_ref().unwrap()), old_history);
    assert_eq!(
        qboot_core::execution::History::load(dir.path(), &run_id)
            .unwrap()
            .archive_hash,
        Some(receipt.archive_hash)
    );
    let before = tree(dir.path());
    assert!(
        engine
            .run(Command::RunCodeTask {
                task_id: "TASK-001".into()
            })
            .await
            .is_err()
    );
    assert_eq!(tree(dir.path()), before);
    assert_eq!(replan.requests().len(), 2);
    assert!(implementation.failures().is_empty());
    assert!(replan.failures().is_empty());
    let old_task = qboot_core::code_loop::load(&Project::load(dir.path()).unwrap(), "TASK-001");
    let old_test_run = old_task.test_run.unwrap();
    let old_test_path = dir
        .path()
        .join(qboot_core::review::ledger_path(&old_test_run));
    let old_test_bytes = fs::read(&old_test_path).unwrap();
    let mut edited = qboot_core::review::load_ledger(dir.path(), &old_test_run).unwrap();
    edited.frozen_hashes.clear();
    fs::write(&old_test_path, toml::to_string(&edited).unwrap()).unwrap();
    let project = Project::load(dir.path()).unwrap();
    assert!(
        qboot_core::code_loop::frozen(&project, None).is_err(),
        "a historical ledger edit cannot silently shrink the frozen-test population"
    );
    assert!(!qboot_core::sprint0::review_gate(&project, false).passed);
    fs::write(&old_test_path, old_test_bytes).unwrap();
    let accepted_state = fs::read(&state_path).unwrap();
    let mut changed = Project::load(dir.path()).unwrap().state;
    changed
        .review
        .remove("sprints/sprint-0/tasks/TASK-001.md/tests");
    fs::write(&state_path, changed.write()).unwrap();
    assert!(!qboot_core::sprint0::review_gate(&Project::load(dir.path()).unwrap(), false).passed);
    let before = tree(dir.path());
    assert!(
        engine
            .run(Command::RunCodeTask {
                task_id: "TASK-002".into()
            })
            .await
            .is_err()
    );
    assert_eq!(
        tree(dir.path()),
        before,
        "current execution must preserve inherited freezes"
    );
    assert_eq!(replan.requests().len(), 2);
    fs::write(&state_path, accepted_state).unwrap();
    let archive_path = dir.path().join(proposal::archive_path(&run_id));
    let bytes = fs::read(&archive_path).unwrap();
    fs::write(&archive_path, b"{}").unwrap();
    assert!(proposal::approval(dir.path(), &envelope).is_err());
    assert!(!qboot_core::sprint0::review_gate(&Project::load(dir.path()).unwrap(), false).passed);
    fs::write(archive_path, bytes).unwrap();
    assert!(qboot_core::sprint0::review_gate(&Project::load(dir.path()).unwrap(), false).passed);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_legacy_plan_without_execution_witnesses_can_be_archived_and_replaced() {
    let (dir, engine, _, old_run, hash) = setup().await;
    let old = proposal::load(dir.path(), &old_run).unwrap();
    engine
        .run(Command::ApproveSprint0 {
            run_id: old_run.clone(),
            hash,
        })
        .await
        .unwrap();
    // Historical fixture: the old product accepted plans without source/output
    // witnesses. Preserve that fact; never manufacture missing execution proof.
    let ledger_path = dir.path().join(qboot_core::review::ledger_path(&old_run));
    let mut ledger = qboot_core::review::load_ledger(dir.path(), &old_run).unwrap();
    ledger.scope = "sprint0".into();
    ledger.artifact = qboot_core::sprint0::PLAN.into();
    ledger.frozen_inputs = None;
    ledger.frozen_outputs.clear();
    ledger.plan_ids = None;
    ledger.frozen_hashes = old
        .body
        .files
        .iter()
        .map(|f| {
            (
                f.path.clone(),
                qboot_core::hash::sha256_hex(f.content.as_bytes()),
            )
        })
        .collect();
    fs::write(&ledger_path, toml::to_string(&ledger).unwrap()).unwrap();
    fs::remove_file(dir.path().join(qboot_core::execution::HISTORY)).unwrap();
    assert!(!qboot_core::sprint0::review_gate(&Project::load(dir.path()).unwrap(), false).passed);
    let old_ledger = fs::read(&ledger_path).unwrap();
    let old_card = fs::read(dir.path().join("sprints/sprint-0/tasks/TASK-001.md")).unwrap();
    let replan = MockServer::start(Scenario::new(vec![
        response("task-carder", cards()),
        clear("completeness"),
    ]))
    .await
    .unwrap();
    set_model(&engine, &replan);
    let Outcome::PlanProposed { run_id, hash } = engine.run(Command::ProposeSprint0).await.unwrap()
    else {
        panic!("proposal missing")
    };
    engine
        .run(Command::ApproveSprint0 {
            run_id: run_id.clone(),
            hash,
        })
        .await
        .unwrap();
    let project = Project::load(dir.path()).unwrap();
    assert_eq!(qboot_core::sprint0::task_ids(&project), vec!["TASK-002"]);
    assert!(qboot_core::sprint0::review_gate(&project, false).passed);
    assert_eq!(fs::read(ledger_path).unwrap(), old_ledger);
    assert_eq!(
        fs::read(dir.path().join("sprints/sprint-0/tasks/TASK-001.md")).unwrap(),
        old_card
    );
    let archive: proposal::Archive = serde_json::from_slice(
        &fs::read(dir.path().join(proposal::archive_path(&run_id))).unwrap(),
    )
    .unwrap();
    assert_eq!(archive.predecessor.unwrap().run_id, old_run);
    assert!(archive.history_hex.is_none());
    assert!(
        archive.files["sprints/sprint-0/tasks/TASK-001.md"]
            .reviewed_sha256
            .is_some()
    );
    assert_eq!(replan.requests().len(), 2);
    assert!(replan.failures().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn superseded_unapproved_drafts_never_reuse_their_reserved_identifiers() {
    let (dir, engine, _, first_run, first_hash) = setup().await;
    let first_report = qboot_core::review::report_path(
        &qboot_core::review::load_ledger(dir.path(), &first_run).unwrap(),
    );
    let first_report_bytes = fs::read(dir.path().join(&first_report)).unwrap();
    let second = MockServer::start(Scenario::new(vec![
        response("task-carder", cards()),
        clear("completeness"),
    ]))
    .await
    .unwrap();
    set_model(&engine, &second);
    let Outcome::PlanProposed { run_id, hash } = engine.run(Command::ProposeSprint0).await.unwrap()
    else {
        panic!("proposal missing")
    };
    assert_eq!(
        fs::read(dir.path().join(first_report)).unwrap(),
        first_report_bytes,
        "a later proposal cannot overwrite the earlier review report"
    );
    let before = tree(dir.path());
    assert!(
        engine
            .run(Command::ApproveSprint0 {
                run_id: first_run.clone(),
                hash: first_hash
            })
            .await
            .is_err()
    );
    assert_eq!(tree(dir.path()), before);
    assert_eq!(
        Project::load(dir.path())
            .unwrap()
            .ids
            .high_water
            .get("TASK"),
        Some(&2)
    );
    assert!(
        proposal::load(dir.path(), &first_run).is_ok(),
        "superseded reviewed draft remains inspectable"
    );
    engine
        .run(Command::ApproveSprint0 { run_id, hash })
        .await
        .unwrap();
    assert_eq!(
        qboot_core::sprint0::task_ids(&Project::load(dir.path()).unwrap()),
        vec!["TASK-002"]
    );
    assert!(
        !dir.path()
            .join("sprints/sprint-0/tasks/TASK-001.md")
            .exists()
    );
}

#[tokio::test]
async fn a_rust_plan_prototype_must_survive_the_actual_stub_transform_before_approval() {
    let (dir, _, _, _, _) = setup().await;
    let project = Project::load(dir.path()).unwrap();
    let mut incomplete = cards();
    incomplete["tasks"][0]["contract"]["code"] = json!("pub fn add(a: i32, b: i32) -> i32");
    assert!(
        qboot_core::sprint0::check(&project, &incomplete)
            .iter()
            .any(|e| e.code == "sprint0.contract_stub"),
        "planner accepted the same missing-semicolon prototype rejected in Qwen dogfooding"
    );
    assert!(
        !qboot_core::sprint0::check(&project, &cards())
            .iter()
            .any(|e| e.code == "sprint0.contract_stub")
    );
}
