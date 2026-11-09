//! Generation views are transport hints, not new acceptance or review policy.
use super::*;
fn actual() -> (Value, Value) {
    let author: Value = serde_json::from_str(include_str!(
        "../../../qboot-testkit/fixtures/feature_tasks/guard-classification-author-call.json"
    ))
    .unwrap();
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
    (
        author["parsed"].clone(),
        original["selected_field"]["finding"].clone(),
    )
}
fn kinds(value: &Value, out: &mut std::collections::BTreeSet<String>) {
    if let Some(kind) = value.get("properties").and_then(|v| v.get("kind")) {
        if let Some(name) = kind.get("const").and_then(Value::as_str) {
            out.insert(name.into());
        }
        if let Some(names) = kind.get("enum").and_then(Value::as_array) {
            for name in names {
                out.insert(name.as_str().unwrap().into());
            }
        }
    }
    match value {
        Value::Object(rows) => {
            for v in rows.values() {
                kinds(v, out);
            }
        }
        Value::Array(rows) => {
            for v in rows {
                kinds(v, out);
            }
        }
        _ => {}
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_impossible_missing_id_edit_has_a_refusal_only_generation_view() {
    let (candidate, finding) = actual();
    let f = fixture(super::guard_budget::setup, |_, _| {
        vec![
            call("assurance-classifier", &candidate),
            call(
                "assurance-classification-reviewer",
                &json!({"lens":"faithfulness","findings":[]}),
            ),
            call(
                "assurance-classification-reviewer",
                &json!({"lens":"gaps","findings":[finding.clone()]}),
            ),
            call(
                "assurance-critic-corrector",
                &json!({"cannot_correct":"No permitted requirement ID is absent."}),
            ),
        ]
    })
    .await;
    let outcome = f.classify().await.unwrap();
    assert_eq!(outcome["reviewed"], false);
    let logs = classification_call_logs(&f, "assurance-critic-corrector");
    assert_eq!(logs.len(), 1);
    let wire = &logs[0]["attempts"][0]["request"]["response_format"]["json_schema"]["schema"];
    assert_eq!(
        wire["required"],
        json!(["cannot_correct"]),
        "No replacement is admissible for this unchanged evidence kind."
    );
    assert_eq!(
        wire["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec!["cannot_correct"]
    );
    assert_eq!(
        logs[0]["schema"], "feature_critic_correction",
        "Canonical validation remains unchanged."
    );
    assert_eq!(logs[0]["schema_view"], "critic_refusal");
    assert_eq!(f.record(&outcome)["candidate"], candidate);
    assert_eq!(
        f.server.requests().len(),
        16,
        "A mock ignoring the initial literal view still follows original evidence correction."
    );
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn complete_trace_critics_generate_only_literal_evidence_without_changing_canonical_schema() {
    let (candidate, _) = actual();
    let f = fixture(super::guard_budget::setup, |_, _| {
        let mut calls = vec![call("assurance-classifier", &candidate)];
        calls.extend(classification_critics());
        calls
    })
    .await;
    let outcome = f.classify().await.unwrap();
    assert_eq!(outcome["reviewed"], true);
    let logs = classification_call_logs(&f, "assurance-classification-reviewer");
    assert_eq!(logs.len(), 5);
    for log in logs {
        let wire = &log["attempts"][0]["request"]["response_format"]["json_schema"]["schema"];
        let evidence = &wire["properties"]["findings"]["items"]["properties"]["evidence"];
        assert!(
            evidence.is_object(),
            "Inspect the actual evidence grammar, not an absent field."
        );
        let mut actual = std::collections::BTreeSet::new();
        kinds(evidence, &mut actual);
        assert_eq!(
            actual,
            std::collections::BTreeSet::from(["excerpt".into(), "contradiction".into()])
        );
        assert_eq!(log["schema"], "feature_assurance_findings");
        assert_eq!(log["schema_view"], "classification_literal");
    }
    assert_eq!(f.record(&outcome)["candidate"], candidate);
    assert_eq!(f.server.requests().len(), 18);
    assert_eq!(f.server.remaining(), 0);
    assert!(f.server.failures().is_empty());
    f.unchanged();
}
