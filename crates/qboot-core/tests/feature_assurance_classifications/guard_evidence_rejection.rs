//! Support rejection stops the meaning, without rewriting or regrading the candidate.
use super::guard_producer::{candidate, command, complete_calls, supported_meanings};
use super::*;
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn clipped_support_explanation_uses_original_retry_budget_without_output_rewriting() {
    let clipped = json!({"field":"/applicability","ruling":"supported",
        "explanation":"The selected source stops at docs/",
        "source_refs":[0]});
    let corrected = json!({"field":"/applicability","ruling":"supported",
        "explanation":"The selected sources justify this assessment.",
        "source_refs":[0]});
    let f = fixture(super::guard_budget::setup, |root, expected| {
        let chosen = candidate(root, &expected);
        let mut calls = complete_calls(&expected, &chosen);
        let mut meanings = supported_meanings(&chosen);
        meanings[1] = call("assurance-guard-evidence-reviewer", &clipped);
        meanings.insert(2, call("assurance-guard-evidence-reviewer", &corrected));
        calls.extend(meanings);
        calls
    })
    .await;
    let classified = f.classify().await.unwrap();
    let outcome =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    let logs = classification_call_logs(&f, "assurance-guard-evidence-reviewer");
    let clipped_raw = clipped.to_string();
    let log = logs
        .iter()
        .find(|log| log["attempts"][0]["raw"] == clipped_raw)
        .unwrap();
    let attempts = log["attempts"].as_array().unwrap();
    assert_eq!(
        attempts.len(),
        2,
        "One original output plus at most its remaining retry."
    );
    assert!(
        attempts[0]["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| issue["path"] == "/explanation")
    );
    assert_eq!(
        attempts[0]["raw"], clipped_raw,
        "Never silently finish or rewrite the actual model sentence."
    );
    if log["status"] == "ok" {
        assert_eq!(outcome["reviewed"], true);
        assert_eq!(log["parsed"], corrected);
        assert_eq!(f.server.requests().len(), 33);
        assert_eq!(f.server.remaining(), 0);
    } else {
        assert_eq!(log["error_code"], "model.input_budget");
        assert_eq!(outcome["reviewed"], false);
        assert_eq!(attempts[1]["raw"], "");
        assert!(attempts[1]["usage"].is_null());
        assert!(qboot_model::tokens::estimate(&attempts[1]["request"].to_string()).tokens > 6000);
        assert_eq!(f.server.requests().len(), 26);
        assert_eq!(f.server.remaining(), 7);
    }
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn negative_support_blocks_acceptance_even_with_remaining_valid_replies() {
    let f = fixture(super::guard_budget::setup, |root, expected| {
        let chosen = candidate(root, &expected);
        let mut calls = complete_calls(&expected, &chosen);
        let mut meanings = supported_meanings(&chosen);
        meanings[1] = call(
            "assurance-guard-evidence-reviewer",
            &json!({
            "field":"/applicability","ruling":"unsupported",
            "explanation":"The architecture heading does not establish the guard scope.",
            "source_refs":[0]}),
        );
        // Supply every later reply so an unsafe continuation can actually accept.
        // Correct stopping must not depend on the mock server running out of data.
        calls.extend(meanings);
        calls
    })
    .await;
    let classified = f.classify().await.unwrap();
    let result =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    assert_eq!(result["reviewed"], false);
    assert_ne!(f.record(&result)["ledger"]["status"], "accepted");
    assert_eq!(f.server.requests().len(), 26);
    assert_eq!(f.server.remaining(), 6);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unrelated_literal_evidence_or_unknown_support_cannot_admit_a_clean_meaning() {
    for verdict in ["unsupported", "uncertain"] {
        let primary = json!({"field":"/applicability","assessed_scope":"applicable",
            "explanation":"The architecture heading establishes this guard scope.","source_refs":[0]});
        let support = json!({"field":"/applicability","ruling":verdict,
            "explanation":"The architecture heading does not establish the guard scope.",
            "source_refs": if verdict == "uncertain" { json!([]) } else { json!([0]) }});
        let f = fixture(super::guard_budget::setup, |root, expected| {
            let chosen = candidate(root, &expected);
            let mut calls = complete_calls(&expected, &chosen);
            calls.push(call("assurance-guard-scope-reviewer", &primary));
            calls.push(call("assurance-guard-evidence-reviewer", &support));
            calls
        })
        .await;
        let classified = f.classify().await.unwrap();
        let result =
            serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
        assert_eq!(result["reviewed"], false);
        let record = f.record(&result);
        assert_eq!(record["candidate"], candidate(f.dir.path(), &f.expected));
        assert_ne!(record["ledger"]["status"], "accepted");
        let meanings = record["ledger"]["attempts"][0]["meaningAssessments"]
            .as_array()
            .unwrap();
        assert_eq!(
            meanings.len(),
            1,
            "Stop the unreviewed unit; do not resample a valid inconvenient support judgment."
        );
        let meaning = &meanings[0];
        assert_eq!(
            serde_json::from_str::<Value>(meaning["responseJson"].as_str().unwrap()).unwrap(),
            primary
        );
        assert_eq!(
            meaning["derivedRuling"], "supported",
            "Preserve the actual primary scope comparison separately."
        );
        assert_eq!(
            serde_json::from_str::<Value>(
                meaning["evidenceReview"]["responseJson"].as_str().unwrap()
            )
            .unwrap(),
            support
        );
        assert_eq!(
            f.server.requests().len(),
            26,
            "No candidate repair or successful-judgment retry."
        );
        for request in &f.server.requests()[24..] {
            assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
        }
        assert_eq!(f.server.remaining(), 0);
        assert!(f.server.failures().is_empty());
        f.unchanged();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oversized_support_request_stops_before_http_without_truncating_its_prompt() {
    let extra = "\nRetain this complete independent support instruction.".repeat(200);
    let f = fixture(|root| {
        super::guard_budget::setup(root);
        let path = root.join(".qboot/prompts/assurance-guard-evidence-reviewer.md");
        let mut text = qboot_core::assets::PROMPTS.iter()
            .find(|(name, _)| *name == "assurance-guard-evidence-reviewer.md")
            .unwrap().1.to_owned();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        text.push_str(&extra); fs::write(path, text).unwrap();
    }, |root, expected| {
        let chosen = candidate(root, &expected);
        let mut calls = complete_calls(&expected, &chosen);
        calls.push(call("assurance-guard-scope-reviewer", &json!({"field":"/applicability","assessed_scope":"applicable",
            "explanation":"The complete original sources establish this guard scope.","source_refs":[0]})));
        calls
    }).await;
    let classified = f.classify().await.unwrap();
    let result =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    assert_eq!(result["reviewed"], false);
    assert_eq!(f.server.requests().len(), 25);
    let logs = classification_call_logs(&f, "assurance-guard-evidence-reviewer");
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0]["error_code"], "model.input_budget");
    let attempts = logs[0]["attempts"].as_array().unwrap();
    assert_eq!(attempts.len(), 1);
    assert_eq!(attempts[0]["raw"], "");
    assert!(attempts[0]["usage"].is_null());
    assert!(qboot_model::tokens::estimate(&attempts[0]["request"].to_string()).tokens > 6000);
    assert!(request_text(&attempts[0]["request"]).contains(&extra));
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
