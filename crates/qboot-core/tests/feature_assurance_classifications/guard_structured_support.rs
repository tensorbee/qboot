//! The support verdict is data; explanatory wording is Engine-owned.
use super::guard_producer::{candidate, command, complete_calls, supported_meanings};
use super::*;
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn structured_support_keeps_actual_json_separate_from_fixed_engine_words() {
    for (ruling, words) in [
        (
            "supported",
            "The cited evidence supports the complete primary explanation and judgment.",
        ),
        (
            "unsupported",
            "The primary review has a demonstrated evidence-support defect.",
        ),
        (
            "uncertain",
            "The evidence does not establish support for the complete primary review.",
        ),
    ] {
        let f = fixture(super::guard_budget::setup, |root, expected| {
            let chosen = candidate(root, &expected);
            let mut calls = complete_calls(&expected, &chosen);
            let mut meanings = supported_meanings(&chosen);
            for index in [1, 3, 5, 7] {
                meanings[index] = call(
                    "assurance-guard-evidence-reviewer",
                    &json!({
                        "field":(["/applicability","/traces","/reason","/citations"][index/2]),
                        "ruling":ruling,"source_refs":[0]
                    }),
                );
            }
            calls.extend(meanings);
            calls
        })
        .await;
        let classified = f.classify().await.unwrap();
        let outcome =
            serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
        assert_eq!(outcome["reviewed"], ruling == "supported", "{ruling}");
        let record = f.record(&outcome);
        let meanings = record["ledger"]["attempts"][0]["meaningAssessments"]
            .as_array()
            .unwrap();
        assert_eq!(meanings.len(), if ruling == "supported" { 4 } else { 1 });
        for raw in meanings {
            let primary: Value =
                serde_json::from_str(raw["responseJson"].as_str().unwrap()).unwrap();
            let typed: qboot_core::review::applicability_meaning::Record =
                serde_json::from_value(raw.clone()).unwrap();
            let support = typed.evidence_review.as_ref().unwrap();
            let actual: Value = serde_json::from_str(&support.response_json).unwrap();
            assert_eq!(actual.as_object().unwrap().len(), 3);
            assert!(actual.get("explanation").is_none());
            assert!(actual.get("engineExplanation").is_none());
            assert_eq!(
                support.reviewed_claim,
                primary["explanation"].as_str().unwrap()
            );
            if ruling == "supported" {
                assert_eq!(
                    typed.explanation().unwrap(),
                    primary["explanation"].as_str().unwrap()
                );
            } else {
                assert_eq!(typed.explanation().unwrap(), words);
                assert_eq!(typed.ruling().unwrap(), "uncertain");
            }
        }
        assert_eq!(
            f.server.remaining(),
            if ruling == "supported" { 0 } else { 6 }
        );
        assert!(f.server.failures().is_empty());
        f.unchanged();
    }
}
