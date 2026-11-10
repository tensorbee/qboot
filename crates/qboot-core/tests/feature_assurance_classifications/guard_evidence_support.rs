//! Independent evidence support is mandatory before a clean Guard meaning counts.
use super::guard_producer::{candidate, command, complete_calls, supported_meanings};
use super::*;
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn engine_binds_whole_reviewed_claim_without_asking_qwen_to_copy_it() {
    let f = fixture(super::guard_budget::setup, |root, expected| {
        let chosen = candidate(root, &expected);
        let mut calls = complete_calls(&expected, &chosen);
        calls.extend(supported_meanings(&chosen));
        calls
    })
    .await;
    let classified = f.classify().await.unwrap();
    let outcome =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    assert_eq!(outcome["reviewed"], true);
    let record = f.record(&outcome);
    for meaning in record["ledger"]["attempts"][0]["meaningAssessments"]
        .as_array()
        .unwrap()
    {
        let primary: Value =
            serde_json::from_str(meaning["responseJson"].as_str().unwrap()).unwrap();
        let support = &meaning["evidenceReview"];
        assert_eq!(
            support["reviewedClaim"], primary["explanation"],
            "The Engine must bind the complete actual claim, never a model-chosen excerpt."
        );
        let actual: Value =
            serde_json::from_str(support["responseJson"].as_str().unwrap()).unwrap();
        assert!(
            actual.get("claim_quote").is_none(),
            "A redundant model copy is not the original claim's authority."
        );
        assert!(actual.get("reviewedClaim").is_none());
        assert_eq!(support["primaryResponseHash"], meaning["responseHash"]);
    }
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn clean_guard_meanings_require_separate_source_bound_evidence_reviews() {
    let f = fixture(super::guard_budget::setup, |root, expected| {
        let chosen = candidate(root, &expected);
        let mut calls = complete_calls(&expected, &chosen);
        calls.extend(supported_meanings(&chosen));
        calls
    })
    .await;
    let classified = f.classify().await.unwrap();
    let outcome =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    assert_eq!(outcome["reviewed"], true);
    let record = f.record(&outcome);
    let meanings = record["ledger"]["attempts"][0]["meaningAssessments"]
        .as_array()
        .unwrap();
    assert_eq!(meanings.len(), 4);
    for meaning in meanings {
        let support = meaning.get("evidenceReview").expect(
            "An exact quotation is not yet evidence that supports the actual meaning claim.",
        );
        assert_eq!(support["field"], meaning["field"]);
        assert_eq!(support["primaryCallId"], meaning["callId"]);
        assert_ne!(support["callId"], meaning["callId"]);
        assert_eq!(support["primaryResponseHash"], meaning["responseHash"]);
        assert_eq!(support["artifactHash"], meaning["artifactHash"]);
        assert_eq!(support["inputsHash"], meaning["inputsHash"]);
        assert_eq!(
            support["rule"],
            "guard-evidence-support-v3/engine-claim-v1/engine-prose-v1"
        );
        let actual: Value =
            serde_json::from_str(support["responseJson"].as_str().unwrap()).unwrap();
        assert_eq!(actual["ruling"], "supported");
        let primary: Value =
            serde_json::from_str(meaning["responseJson"].as_str().unwrap()).unwrap();
        assert_eq!(support["reviewedClaim"], primary["explanation"]);
        assert!(actual.get("claim_quote").is_none());
    }
    assert!(f.server.failures().is_empty());
    assert_eq!(f.server.remaining(), 0);
    f.unchanged();
}
