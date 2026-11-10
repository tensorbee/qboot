//! A support assessment binds the exact primary claim and individual sources.
use qboot_model::SchemaStore;
use serde_json::json;
#[test]
fn evidence_support_shape_keeps_the_primary_claim_literal_and_closed() {
    let schemas = SchemaStore::builtin().expect("builtin schemas");
    let good = json!({"field":"/reason","ruling":"supported","source_refs":[7]});
    let check = |value: &serde_json::Value| {
        schemas
            .validate("feature_guard_evidence_support", value)
            .expect("The fixed evidence-support schema must exist.")
    };
    assert!(check(&good).is_empty());
    for (key, value) in [
        ("explanation", json!("An extra factual claim.")),
        ("claim_quote", json!("A model-selected replacement.")),
        ("reviewedClaim", json!("A forged derived value.")),
        ("field", json!("/questions")),
        ("source_refs", json!([7, 7])),
        ("source_refs", json!([{"first":7,"last":7}])),
        ("ruling", json!("accepted")),
    ] {
        let mut bad = good.clone();
        bad[key] = value;
        assert!(!check(&bad).is_empty());
    }
    let mut forged = good.clone();
    forged["candidate"] = json!({"approved":true});
    assert!(!check(&forged).is_empty());
    let mut uncertain = good;
    uncertain["ruling"] = json!("uncertain");
    uncertain["source_refs"] = json!([]);
    assert!(check(&uncertain).is_empty());
}

#[test]
fn support_verdict_leaves_explanatory_wording_to_the_engine() {
    let schemas = SchemaStore::builtin().expect("builtin schemas");
    let check = |value: &serde_json::Value| {
        schemas
            .validate("feature_guard_evidence_support", value)
            .expect("The fixed support schema exists.")
    };
    for ruling in ["supported", "unsupported", "uncertain"] {
        let good = json!({"field":"/reason","ruling":ruling,"source_refs":[7,13]});
        assert!(
            check(&good).is_empty(),
            "A verdict needs no redundant model prose: {ruling}"
        );
        let mut invented = good;
        let original: serde_json::Value = serde_json::from_str(include_str!(
            "../../qboot-testkit/fixtures/feature_tasks/guard-support-extra-factual-claim.json"
        ))
        .expect("actual failed native response fixture");
        invented["explanation"] = original["response"]["explanation"].clone();
        assert!(
            !check(&invented).is_empty(),
            "The model cannot add a new factual explanation."
        );
        for key in ["claim_quote", "reviewedClaim", "engineExplanation"] {
            let mut forged = invented.clone();
            forged
                .as_object_mut()
                .expect("object")
                .remove("explanation");
            forged[key] = json!("A replacement derived explanation.");
            assert!(!check(&forged).is_empty(), "{key}");
        }
    }
}
