//! Synthetic shape controls; source binding/meaning require separate core checks.
#![allow(clippy::unwrap_used)]
use qboot_model::SchemaStore;
use serde_json::{Value, json};

fn candidate() -> Value {
    json!({
        "guard_id":"arithmetic-contract", "definition_sha256":"b".repeat(64),
        "applicability":"applicable", "traces":["R-CON-001"],
        "reason":"This guard declares the arithmetic contract checked by this task.",
        "citations":[{"path":".qboot/guards/registry.toml", "sha256":"a".repeat(64),
            "basis":"observed", "quote":"Check the approved arithmetic contract."}],
        "questions":[]
    })
}

#[test]
fn guard_applicability_has_a_strict_shape_without_proof_or_approval_fields() {
    let schemas = SchemaStore::builtin().unwrap();
    let base = candidate();
    let check = |value: &Value| {
        schemas
            .validate("feature_guard_applicability", value)
            .expect("The guard applicability contract must be registered.")
    };
    assert!(check(&base).is_empty());
    let mut not_applicable = base.clone();
    not_applicable["applicability"] = json!("not_applicable");
    not_applicable["traces"] = json!([]);
    assert!(check(&not_applicable).is_empty());
    let mut uncertain = not_applicable;
    uncertain["applicability"] = json!("uncertain");
    uncertain["questions"] = json!([{
        "question":"Should this declared guard cover this test-only path?",
        "options":["Keep its current scope", "Propose a reviewed scope update"],
        "proposed_default":"Keep its current scope",
        "recommendation_reason":"Preserve the current declaration until a scope update is reviewed.",
        "why":"The declaration lists production subjects only."
    }]);
    assert!(check(&uncertain).is_empty());
    for field in [
        "accepted", "promoted", "proof", "coverage", "approved", "execute",
    ] {
        let mut forged = base.clone();
        forged[field] = json!(true);
        assert!(
            !check(&forged).is_empty(),
            "Reject invented authority field {field}."
        );
    }
    for (field, value) in [
        ("guard_id", json!("../other")),
        ("definition_sha256", json!("not-a-hash")),
        ("applicability", json!("proven")),
        ("traces", json!(["AC1"])),
        ("citations", json!([])),
        ("questions", json!([{}, {}])),
    ] {
        let mut invalid = base.clone();
        invalid[field] = value;
        assert!(!check(&invalid).is_empty(), "Reject malformed {field}.");
    }
}

#[test]
fn guard_review_keeps_literal_evidence_and_skill_meaning_remains_separate() {
    let mut skill: Value = serde_json::from_str(include_str!(
        "../../../assets/schemas/feature_skill_findings.schema.json"
    ))
    .unwrap();
    let mut guard: Value = serde_json::from_str(include_str!(
        "../../../assets/schemas/feature_guard_findings.schema.json"
    ))
    .unwrap();
    for value in [&mut skill, &mut guard] {
        value.as_object_mut().unwrap().remove("$id");
        value.as_object_mut().unwrap().remove("title");
    }
    assert_eq!(
        guard, skill,
        "All literal evidence, severity, question and field constraints must remain identical."
    );
    let legacy: Value = serde_json::from_str(include_str!(
        "../../../assets/schemas/feature_applicability_meaning.schema.json"
    ))
    .unwrap();
    let mut expected = legacy.clone();
    expected["properties"]["field"]["enum"] =
        json!(["/applicability", "/traces", "/reason", "/citations"]);
    let mut actual: Value = serde_json::from_str(include_str!(
        "../../../assets/schemas/feature_guard_applicability_meaning.schema.json"
    ))
    .unwrap();
    for value in [&mut expected, &mut actual] {
        value.as_object_mut().unwrap().remove("$id");
        value.as_object_mut().unwrap().remove("title");
    }
    assert_eq!(actual, expected);
    assert_eq!(
        legacy["properties"]["field"]["enum"],
        json!(["/applicability", "/clauses", "/reason", "/citations"])
    );
}
