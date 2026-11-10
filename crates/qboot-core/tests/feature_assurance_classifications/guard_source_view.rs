//! Controlled Engine wire/version admission; not a live semantic calibration.
use super::guard_producer::{candidate, command, complete_calls, supported_meanings};
use super::*;
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn guard_meanings_use_exact_original_source_frames_with_separate_versions() {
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
    assert_eq!(
        record["version"], 10,
        "Old guard records must not silently acquire new meaning inputs."
    );
    let framed = record["meaning_inputs"].as_str().unwrap();
    assert!(framed.contains("qboot-guard-meaning-sources-v1\n"));
    let registry = record["model_inputs"]["inputs"]["feature_sources"]["assurance_registries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["path"] == ".qboot/guards/registry.toml")
        .unwrap();
    assert!(
        registry["text"]
            .as_str()
            .unwrap()
            .split_inclusive("\n\n")
            .all(|part| framed.contains(part)),
        "Original registry text stays literal, not reconstructed TOML."
    );
    let meanings = record["ledger"]["attempts"][0]["meaningAssessments"]
        .as_array()
        .unwrap();
    for meaning in meanings {
        let evidence = meaning["sourceEvidence"].as_array().unwrap();
        assert_eq!(evidence.len(), 1);
        let response: Value =
            serde_json::from_str(meaning["responseJson"].as_str().unwrap()).unwrap();
        assert!(response.get("citations").is_none());
        if meaning["field"] == "/applicability" {
            assert_eq!(response["assessed_scope"], "applicable");
            assert!(
                response.get("ruling").is_none(),
                "Never present an engine comparison as an actual model verdict."
            );
            assert_eq!(meaning["derivedRuling"], "supported");
        } else {
            assert!(meaning.get("derivedRuling").is_none());
        }
        assert_eq!(response["source_refs"], json!([0]));
        assert_eq!(
            meaning["inputsHash"],
            qboot_core::review::artifact_hash(&Value::String(framed.into()))
        );
        assert_eq!(
            meaning["rule"],
            "guard-applicability-meaning-v10/scope-comparison-v1/source-ids-v3/evidence-support-v3"
        );
    }
    let requests = f.server.requests();
    assert_eq!(requests.len(), 32);
    for (request, field) in
        requests[24..]
            .iter()
            .step_by(2)
            .zip(["/applicability", "/traces", "/reason", "/citations"])
    {
        let wire = request_text(&request.body);
        let view = wire
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .find(|value| value["selected_field"] == field)
            .expect("Guard meaning must display the exact selected candidate value.");
        assert_eq!(
            &view["selected_value"],
            record["candidate"].pointer(field).unwrap()
        );
        let mut restored = view["other_fields"].as_object().unwrap().clone();
        assert!(
            restored
                .insert(
                    field.strip_prefix('/').unwrap().into(),
                    view["selected_value"].clone()
                )
                .is_none()
        );
        assert_eq!(
            Value::Object(restored),
            record["candidate"],
            "Whole original candidate remains reconstructable from the actual wire view."
        );
        assert!(wire.contains(framed));
        assert!(
            !wire.contains(&record["model_inputs"].to_string()),
            "Meaning calls must use the admitted framed view, not the old JSON text."
        );
        assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
    }
    for request in &requests[18..24] {
        assert!(
            request_text(&request.body).contains(&record["model_inputs"].to_string()),
            "Ordinary guard actor/critic views remain unchanged."
        );
    }
    for (request, meaning) in requests[25..].iter().step_by(2).zip(meanings) {
        let text = request_text(&request.body);
        assert!(
            text.contains(framed),
            "Support retains every complete original source."
        );
        let payload = text
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .find(|value| value.get("primary").is_some())
            .unwrap();
        let primary: Value =
            serde_json::from_str(meaning["responseJson"].as_str().unwrap()).unwrap();
        assert_eq!(
            payload["primary"], primary,
            "Support sees the actual primary assessment, never a reconstructed verdict."
        );
        assert_eq!(payload["candidate"]["selected_field"], meaning["field"]);
        assert!(qboot_model::tokens::estimate(&request.body.to_string()).tokens <= 6000);
    }
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn guard_scope_fact_is_compared_to_wrong_proposed_enum_without_model_verdict() {
    let f = fixture(super::guard_budget::setup, |root, expected| {
        let mut chosen = candidate(root, &expected);
        chosen["applicability"] = "not_applicable".into();
        chosen["traces"] = json!([]);
        let mut calls = complete_calls(&expected, &chosen);
        let mut meanings = supported_meanings(&chosen);
        let actual_scope = json!({"field":"/applicability","assessed_scope":"applicable",
            "explanation":"The guard subject and purpose match this planned library path.","source_refs":[0]});
        meanings[0] = call("assurance-guard-scope-reviewer", &actual_scope);
        meanings[1] = super::guard_producer::support_call(&actual_scope);
        calls.extend(meanings);
        // Either the unchanged bounded repair is attempted and cycle-refused,
        // or complete-request preflight stops it before HTTP. Neither is a pass.
        calls.push(call("assurance-guard-repairer", &chosen));
        calls
    }).await;
    let classified = f.classify().await.unwrap();
    let outcome =
        serde_json::to_value(f.engine.run(command(&f, &classified)).await.unwrap()).unwrap();
    assert_eq!(outcome["reviewed"], false);
    let record = f.record(&outcome);
    assert_ne!(record["ledger"]["status"], "accepted");
    let meaning = record["ledger"]["attempts"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|attempt| attempt["meaningAssessments"].as_array().unwrap())
        .find(|meaning| meaning["field"] == "/applicability")
        .unwrap();
    let raw: Value = serde_json::from_str(meaning["responseJson"].as_str().unwrap()).unwrap();
    assert_eq!(raw["assessed_scope"], "applicable");
    assert!(raw.get("ruling").is_none());
    assert_eq!(meaning["derivedRuling"], "unsupported");
    let candidate: Value =
        serde_json::from_str(meaning["candidateJson"].as_str().unwrap()).unwrap();
    assert_eq!(candidate["applicability"], "not_applicable");
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
