//! Actual Qwen candidate fixture; scripted critics are controls, not live reviews.
use super::*;
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn actual_guard_classification_candidate_fits_every_complete_blind_review() {
    let raw = include_str!(
        "../../../qboot-testkit/fixtures/feature_tasks/guard-classification-author-call.json"
    );
    assert_eq!(
        qboot_core::hash::sha256_hex(raw.as_bytes()),
        "d640a273e521efd58864bc6841cc03e0be66f92f1cdb7dc8d7e3a1a2aef00dde"
    );
    let log: Value = serde_json::from_str(raw).unwrap();
    assert_eq!(log["role"], "assurance-classifier");
    assert_eq!(log["status"], "ok");
    let actual = log["parsed"].clone();
    let f = fixture(super::guard_budget::setup, |_, _| {
        let mut calls = vec![call("assurance-classifier", &actual)];
        calls.extend(classification_critics());
        calls
    })
    .await;
    let result = f.classify().await.unwrap();
    let record = f.record(&result);
    assert_eq!(result["reviewed"], true, "{}", record["ledger"]["notes"]);
    assert_eq!(record["candidate"], actual);
    assert_eq!(f.server.requests().len(), 18);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    for request in &f.server.requests()[12..] {
        let tokens = qboot_model::tokens::estimate(&request.body.to_string()).tokens;
        assert!(
            tokens <= 6000,
            "Complete actual candidate review needs {tokens}; cap remains 6000."
        );
    }
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fixed_classification_trace_rules_cannot_become_owner_decisions() {
    let f = fixture(super::guard_budget::setup, |_, _| vec![]).await;
    let project = Project::load(f.dir.path()).unwrap();
    let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
    let packet = owner.packet(12000).unwrap();
    let design = packet
        .retained_draft(&f.design_run, &f.design_hash)
        .unwrap();
    let tasks = design.retained_tasks(&f.tasks_run, &f.tasks_hash).unwrap();
    let inputs = tasks.assurance_inputs(6000).unwrap();
    let mut invalid = f.expected.clone();
    invalid["surfaces"][0]["traces"] = json!(["AC1"]);
    assert!(
        !inputs.check_classifications(&invalid).is_empty(),
        "AC labels cannot be emitted as requirement traces under the fixed contract."
    );
    let client = Client::new(
        ModelConfig {
            base_url: f.server.base_url(),
            context_tokens: 32768,
            ..Default::default()
        },
        Capabilities::for_profile(ServerProfile::LlamaCpp),
        Arc::new(SchemaStore::builtin().unwrap()),
    )
    .unwrap();
    let spec = inputs
        .classification_review_spec(
            &client,
            qboot_core::review::new_run_id("feature_assurance_classification"),
        )
        .unwrap();
    let critique = spec.critique.as_ref().unwrap();
    assert!(
        critique.active_ids.contains("AC1"),
        "Criteria remain active source facts."
    );
    let docs = vec![qboot_core::review::RenderedDoc {
        name: "feature assurance classifications".into(),
        head: "# Draft surface classifications; not complete assurance".into(),
        sections: vec![f.expected.to_string()],
    }];
    let mut evidence =
        qboot_core::review::evidence_context(&docs, &spec.inputs, &critique.active_ids);
    if let Some(scope) = &critique.in_scope {
        evidence.in_scope = scope.clone();
    }
    let verdict = qboot_core::evidence::verify(&json!({"kind":"missing_id","id":"AC1"}), &evidence);
    assert!(
        matches!(verdict, qboot_core::evidence::Verdict::Dropped(_)),
        "A critic cannot ask an operator to insert an ID the same stage rejects: {verdict:?}"
    );
    assert!(evidence.active_ids.contains("R-CON-001"));
    assert!(evidence.in_scope.contains("R-CON-001"));
    assert_eq!(
        f.server.requests().len(),
        12,
        "No classification author/reviewer HTTP calls."
    );
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn missing_id_corrector_receives_the_exact_empty_eligible_set_without_changing_the_finding() {
    let author: Value = serde_json::from_str(include_str!(
        "../../../qboot-testkit/fixtures/feature_tasks/guard-classification-author-call.json"
    ))
    .unwrap();
    let actual = author["parsed"].clone();
    let failed: Value = serde_json::from_str(include_str!(
        "../../../qboot-testkit/fixtures/feature_tasks/guard-critic-correction-call.json"
    ))
    .unwrap();
    let user = failed["attempts"][0]["request"]["messages"][1]["content"]
        .as_str()
        .unwrap();
    let rest = user
        .split_once("## Exact candidate and selected critic field\n")
        .unwrap()
        .1;
    let original = serde_json::Deserializer::from_str(rest)
        .into_iter::<Value>()
        .next()
        .unwrap()
        .unwrap();
    let finding = original["selected_field"]["finding"].clone();
    let critic = json!({"lens":"gaps","findings":[finding.clone()]});
    let f = fixture(super::guard_budget::setup, |_,_| vec![
        call("assurance-classifier",&actual),
        call("assurance-classification-reviewer",&json!({"lens":"faithfulness","findings":[]})),
        call("assurance-classification-reviewer",&critic),
        call("assurance-critic-corrector",&json!({"cannot_correct":"No permitted requirement ID is absent; the unchanged claim asks for an invalid AC trace."}))
    ]).await;
    let outcome = f.classify().await.unwrap();
    assert_eq!(
        outcome["reviewed"], false,
        "Honest refusal must remain unreviewed."
    );
    assert_eq!(f.record(&outcome)["candidate"], actual);
    let logs = classification_call_logs(&f, "assurance-critic-corrector");
    assert_eq!(logs.len(), 1);
    assert!(logs[0]["parsed"]["cannot_correct"].is_string());
    let request = &logs[0]["attempts"][0]["request"];
    let user = request["messages"][1]["content"].as_str().unwrap();
    let rest = user
        .split_once("## Exact candidate and selected critic field\n")
        .unwrap()
        .1;
    let packet = serde_json::Deserializer::from_str(rest)
        .into_iter::<Value>()
        .next()
        .unwrap()
        .unwrap();
    assert_eq!(
        packet["selected_field"]["eligible_ids"],
        json!([]),
        "The corrector must see that no allowed missing ID exists, rather than guessing a cited ID."
    );
    assert_eq!(packet["selected_field"]["finding"], finding);
    assert_eq!(packet["candidate"], actual);
    assert!(qboot_model::tokens::estimate(&request.to_string()).tokens <= 6000);
    assert_eq!(f.server.requests().len(), 16);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
