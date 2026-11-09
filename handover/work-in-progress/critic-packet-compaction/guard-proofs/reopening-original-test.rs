//! Canonical rehashing cannot turn an AC into a required classification trace.
use super::*;
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reopening_a_rehashed_receipt_preserves_requirement_trace_scope() {
    let f = fixture(super::guard_budget::setup, |_, expected| {
        let mut calls = vec![call("assurance-classifier", &expected)];
        calls.extend(classification_critics());
        calls
    })
    .await;
    let outcome = f.classify().await.unwrap();
    assert_eq!(outcome["reviewed"], true);
    let project = Project::load(f.dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let design = packet
        .retained_draft(&f.design_run, &f.design_hash)
        .unwrap();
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
        "claim":"The classification is missing the required AC1 trace.",
        "evidence":{"kind":"missing_id","id":"AC1"},"fix":"Insert AC1 into the surface traces."}]});
    let critic = &mut forged.ledger.attempts.last_mut().unwrap().feature_critics[0];
    critic.response_json = response.to_string();
    critic.response_hash = qboot_core::review::artifact_hash(&response);
    let changed = serde_json::to_vec_pretty(&forged).unwrap();
    let changed_hash = qboot_core::hash::sha256_hex(&changed);
    fs::write(&file, &changed).unwrap();
    assert!(
        inputs.retained_classifications(run, &changed_hash).is_err(),
        "Even canonical rehashed receipt bytes cannot broaden missing-ID scope to ACs."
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
