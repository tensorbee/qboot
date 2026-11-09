// Unapplied next-unit tests. Do not treat this file as executed evidence.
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

fn assert_task_budget_witness(root: &Path) {
    let logs: Vec<Value> = fs::read_dir(root.join(".qboot/log/calls")).unwrap()
        .map(|entry| serde_json::from_slice(&fs::read(entry.unwrap().path()).unwrap()).unwrap())
        .collect();
    let failed = logs.iter().find(|v| v["scope"] == "feature-tasks:STORY-001" && v["error_code"] == "model.input_budget").unwrap();
    assert_eq!(failed["input_limit_tokens"], 6000);
    let last = failed["attempts"].as_array().unwrap().last().unwrap();
    assert!(qboot_model::tokens::estimate(&last["request"].to_string()).tokens > 6000);
    assert_eq!(last["error_code"], "model.input_budget");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn complete_task_call_limits_include_custom_author_critic_and_repair_instructions() {
    for stage in ["author", "critic", "repair"] {
        let (role, schema, output) = match stage {
            "author" => ("task-carder", "task_cards", 6000),
            "critic" => ("feature-task-reviewer", "feature_task_findings", 4000),
            _ => ("repairer", "@artifact", 8000),
        };
        let prompt = format!("+++\nrole='{role}'\nschema='{schema}'\nmax_tokens={output}\n+++\n{}\nKEEP_THE_FINAL_REQUIRED_INSTRUCTION\n=== TASK ===\nPreserve every required source and test.\n", "Preserve every supplied source. ".repeat(400));
        let mut initial = cards();
        if stage == "repair" { initial["tasks"][0]["est_lines"] = 151.into(); }
        let mut extra = vec![call("task-carder", &initial)];
        if stage == "repair" { extra.push(call("repairer", &cards())); }
        extra.extend(task_critics());
        let (dir, engine, server, run, hash) = task_budget_fixture(vec![(role, prompt)], extra).await;
        let state = fs::read(dir.path().join(".qboot/state.toml")).unwrap();
        let ids = fs::read(dir.path().join(".qboot/ids.toml")).unwrap();
        let result = engine.run(Command::ProposeFeatureTasks { story:"STORY-001".into(), design_run_id:run, design_hash:hash }).await;
        if stage == "author" {
            let error = result.unwrap_err();
            assert!(error.to_string().contains("input tokens"), "{error}");
            assert_eq!(server.requests().len(), 6);
            assert!(!dir.path().join(".qboot/features/STORY-001/task-proposals").exists());
        } else {
            let Outcome::FeatureTasksProposed { path, reviewed, .. } = result.unwrap() else { panic!("task proposal") };
            assert!(!reviewed, "oversized {stage} must not approve a draft");
            let proposal:FeatureTaskProposal = serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
            assert_eq!(proposal.ledger.stop, Some(qboot_core::review::StopReason::TooLarge));
            assert_eq!(server.requests().len(), 7);
        }
        assert_task_budget_witness(dir.path());
        assert_eq!(fs::read(dir.path().join(".qboot/state.toml")).unwrap(), state);
        assert_eq!(fs::read(dir.path().join(".qboot/ids.toml")).unwrap(), ids);
        assert!(server.failures().is_empty());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_task_critic_retry_cannot_cross_the_complete_request_limit() {
    let malformed = "This is not JSON. ".repeat(240);
    assert!(malformed.chars().count() >= 4000);
    let mut extra = vec![call("task-carder", &cards()), ScriptedCall::new("feature-task-reviewer", &malformed)];
    extra.extend(task_critics());
    let (dir, engine, server, run, hash) = task_budget_fixture(vec![], extra).await;
    let Outcome::FeatureTasksProposed { path, reviewed, .. } = engine.run(Command::ProposeFeatureTasks { story:"STORY-001".into(), design_run_id:run, design_hash:hash }).await.unwrap() else { panic!("task proposal") };
    assert!(!reviewed);
    let proposal:FeatureTaskProposal = serde_json::from_slice(&fs::read(dir.path().join(path)).unwrap()).unwrap();
    assert_eq!(proposal.ledger.stop, Some(qboot_core::review::StopReason::TooLarge));
    assert_eq!(server.requests().len(), 8, "second critic attempt must not be sent");
    assert_eq!(server.remaining(), 5);
    assert!(server.failures().is_empty());
    assert_task_budget_witness(dir.path());
    for request in &server.requests()[6..] {
        assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
    }
}
