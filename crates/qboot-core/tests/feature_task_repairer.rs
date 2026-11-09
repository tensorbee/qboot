//! Controlled replay of a real Qwen faulty card. This is not Qwen qualification.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use qboot_core::{
    engine::{Command, Engine, Outcome},
    project::Project,
};
use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
use serde_json::{Value, json};
use std::{fs, path::Path, sync::Arc};
fn call(role: &str, value: &Value) -> ScriptedCall {
    ScriptedCall::new(role, &value.to_string())
}
fn critics(role: &str) -> Vec<ScriptedCall> {
    [
        "faithfulness",
        "gaps",
        "interface_consistency",
        "testability",
        "prose",
    ]
    .into_iter()
    .map(|lens| call(role, &json!({"lens":lens,"findings":[]})))
    .collect()
}
fn settled(root: &Path) {
    qboot_testkit::sprint0::write_project(root).unwrap();
    for name in ["docs/requirements.toml", "docs/requirements.md"] {
        let path = root.join(name);
        let text = fs::read_to_string(&path).unwrap();
        fs::write(path,text.replace("add returns the arithmetic sum of its two inputs.","add returns the arithmetic sum when it fits in i32; otherwise it follows the approved overflow-check policy.")).unwrap();
    }
    fs::create_dir_all(root.join("docs/contracts")).unwrap();
    fs::write(root.join("docs/contracts/arithmetic.md"),"<!-- qboot:doc layer=contracts version=1 -->\n# Arithmetic contract\n\n## Interface\n```rust\npub fn add(a: i32, b: i32) -> i32;\n```\n\n## Behaviour\nReturn the exact mathematical sum when it fits in i32. When the sum is outside that range, panic if Rust overflow checks are enabled and wrap if they are disabled. The function is stateless, performs no I/O and returns no error value. No additional public function is required. [R-CON-001]\n").unwrap();
    let path = root.join(qboot_core::project::STATE);
    let mut state =
        qboot_core::state::StateFile::parse("state", &fs::read_to_string(&path).unwrap()).unwrap();
    let members = qboot_core::hash::layer_artifacts(root, qboot_core::Layer::Contracts);
    let (hash, per) = qboot_core::hash::approval_hash(root, &members).unwrap();
    let record = state.get_mut(qboot_core::Layer::Contracts);
    record.artifacts = members;
    record.artifact_hashes = per;
    record.approved_hash = Some(hash);
    fs::write(path, state.write()).unwrap();
    for name in ["skills", "guards"] {
        fs::create_dir_all(root.join(format!(".qboot/{name}"))).unwrap();
        fs::write(
            root.join(format!(".qboot/{name}/registry.toml")),
            format!("version=1\n{name}=[]\n"),
        )
        .unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_real_small_card_can_be_repaired_with_full_inputs_and_no_budget_increase() {
    let data: Value = serde_json::from_str(include_str!(
        "../../qboot-testkit/fixtures/feature_tasks/qwen-bounded-repair.json"
    ))
    .unwrap();
    for (value, key) in [
        (&data["design"], "design_value_sha256"),
        (&data["task"], "task_value_sha256"),
    ] {
        assert_eq!(
            qboot_core::review::artifact_hash(value),
            data["provenance"][key]
        );
    }
    let dir = tempfile::tempdir().unwrap();
    settled(dir.path());
    let bad = data["task"].clone();
    let mut fixed = bad.clone();
    fixed["tasks"][0]["files"][1] = "new:tests/arithmetic.rs".into();
    fixed["tasks"][0]["behaviour"][0]["traces"]
        .as_array_mut()
        .unwrap()
        .push("AC1".into());
    let mut calls = vec![call("feature-designer", &data["design"])];
    calls.extend(critics("reviewer"));
    calls.push(call("feature-task-planner", &bad));
    calls.push(call("feature-task-repairer", &fixed));
    calls.extend(critics("feature-task-reviewer"));
    let server = MockServer::start(Scenario::new(calls)).await.unwrap();
    let engine = Engine::open(dir.path(), false).unwrap();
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
        .with_log_dir(dir.path().join(".qboot/log/calls")),
    )));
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
        panic!("controlled reviewed design")
    };
    let state = fs::read(dir.path().join(".qboot/state.toml")).unwrap();
    let ids = fs::read(dir.path().join(".qboot/ids.toml")).unwrap();
    let Outcome::FeatureTasksProposed { path, reviewed, .. } = engine
        .run(Command::ProposeFeatureTasks {
            story: "STORY-001".into(),
            design_run_id: run_id,
            design_hash: hash,
        })
        .await
        .unwrap()
    else {
        panic!("task proposal")
    };
    let proposal: qboot_core::feature_design::FeatureTaskProposal =
        serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
    assert!(
        reviewed,
        "{:?}; mock failures {:?}",
        proposal.ledger.notes,
        server.failures()
    );
    assert_eq!(proposal.candidate, Some(fixed));
    assert_eq!(proposal.ledger.attempts.len(), 2);
    assert_eq!(proposal.ledger.attempts[0].failing_checks, 3);
    assert_eq!(proposal.ledger.attempts[1].role, "feature-task-repairer");
    assert_eq!(server.requests().len(), 13);
    assert_eq!(server.remaining(), 0);
    assert!(server.failures().is_empty());
    for request in &server.requests()[6..] {
        assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
    }
    let request = &server.requests()[7];
    let text = request.body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v["content"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text.contains(&serde_json::to_string(&proposal.model_inputs).unwrap()),
        "complete original normative packet"
    );
    assert!(
        text.contains(&bad.to_string()),
        "complete candidate, not excerpts or an edited card"
    );
    for failure in [
        "Existing target tests/arithmetic.rs",
        "does not exist; use new:<path>",
        "Preserve explicit behaviour coverage for AC1",
    ] {
        assert!(text.contains(failure), "{failure}");
    }
    assert!(text.contains("Earlier attempts") && text.contains("feature-task-planner (failed)"));
    assert_eq!(
        fs::read(dir.path().join(".qboot/state.toml")).unwrap(),
        state
    );
    assert_eq!(fs::read(dir.path().join(".qboot/ids.toml")).unwrap(), ids);
    assert!(Project::load(dir.path()).unwrap().problems.is_empty());
}
