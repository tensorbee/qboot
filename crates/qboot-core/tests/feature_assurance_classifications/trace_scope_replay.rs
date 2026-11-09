//! Canonical rehashing cannot turn a source assumption into a requirement trace.
use super::*;
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reopening_a_rehashed_receipt_preserves_requirement_trace_scope() {
    let f = fixture(
        |root| {
            super::guard_budget::setup(root);
            let file = root.join("docs/assumptions.toml");
            let mut assumptions: qboot_core::formats::stores::Assumptions =
                toml::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
            assumptions.items.push(
                serde_json::from_value(json!({
                    "id":"A-STY-001", "layer":"story", "story":"STORY-001",
                    "text":"This source assumption is not a required classification trace."
                }))
                .unwrap(),
            );
            fs::write(file, toml::to_string(&assumptions).unwrap()).unwrap();
            // Establish this controlled fixture's approval before any Engine run.
            let state_file = root.join(qboot_core::project::STATE);
            let mut state = qboot_core::state::StateFile::parse(
                "state",
                &fs::read_to_string(&state_file).unwrap(),
            )
            .unwrap();
            let members = qboot_core::hash::layer_artifacts(root, qboot_core::Layer::Backlog);
            let (hash, per) = qboot_core::hash::approval_hash(root, &members).unwrap();
            let record = state.get_mut(qboot_core::Layer::Backlog);
            record.artifacts = members;
            record.artifact_hashes = per;
            record.approved_hash = Some(hash);
            fs::write(state_file, state.write()).unwrap();
        },
        |_, expected| {
            let mut calls = vec![call("assurance-classifier", &expected)];
            calls.extend(classification_critics());
            calls
        },
    )
    .await;
    let outcome = f.classify().await.unwrap();
    assert_eq!(outcome["reviewed"], true);
    let project = Project::load(f.dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let design = packet
        .retained_draft(&f.design_run, &f.design_hash)
        .unwrap();
    assert!(
        packet.body()["unconfirmed_assumptions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["id"] == "A-STY-001")
    );
    let tasks = design.retained_tasks(&f.tasks_run, &f.tasks_hash).unwrap();
    let inputs = tasks.assurance_inputs(6000).unwrap();
    let run = outcome["runId"].as_str().unwrap();
    let hash = outcome["hash"].as_str().unwrap();
    inputs
        .retained_classifications(run, hash)
        .unwrap()
        .require_current()
        .unwrap();
    let file = f.dir.path().join(outcome["path"].as_str().unwrap());
    let bytes = fs::read(&file).unwrap();
    let mode = fs::metadata(&file).unwrap().permissions().mode();
    let mut forged: qboot_core::feature_design::AssuranceClassificationProposal =
        serde_json::from_slice(&bytes).unwrap();
    let response = json!({"lens":"faithfulness","findings":[{"severity":"minor",
        "claim":"The classification is missing the required A-STY-001 trace.",
        "evidence":{"kind":"missing_id","id":"A-STY-001"},"fix":"Insert A-STY-001 into the surface traces."}]});
    assert!(
        SchemaStore::builtin()
            .unwrap()
            .validate("feature_assurance_findings", &response)
            .unwrap()
            .is_empty(),
        "The forged response must reach evidence admission, not fail its JSON schema."
    );
    let critic = &mut forged.ledger.attempts.last_mut().unwrap().feature_critics[0];
    critic.response_json = response.to_string();
    critic.response_hash = qboot_core::review::artifact_hash(&response);
    let changed = serde_json::to_vec_pretty(&forged).unwrap();
    let changed_hash = qboot_core::hash::sha256_hex(&changed);
    fs::write(&file, &changed).unwrap();
    let rejected = inputs
        .retained_classifications(run, &changed_hash)
        .err()
        .expect(
            "Even canonical rehashed receipt bytes cannot broaden missing-ID scope to assumptions.",
        );
    assert!(
        rejected.to_string().contains("admissible evidence"),
        "The forged receipt must reach the evidence guard: {rejected}"
    );
    assert_eq!(
        fs::read(&file).unwrap(),
        changed,
        "Inspection must not repair a forged receipt."
    );
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode(), mode);
    fs::write(&file, &bytes).unwrap();
    inputs
        .retained_classifications(run, hash)
        .unwrap()
        .require_current()
        .unwrap();
    assert_eq!(f.server.requests().len(), 18);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
