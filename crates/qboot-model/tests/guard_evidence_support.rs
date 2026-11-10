//! A support assessment binds the exact primary claim and individual sources.
use qboot_model::SchemaStore;
use serde_json::json;
#[test]
fn evidence_support_shape_keeps_the_primary_claim_literal_and_closed() {
    let schemas = SchemaStore::builtin().expect("builtin schemas");
    let good = json!({"field":"/reason","ruling":"supported","explanation":"The selected clause establishes the stated fact.","source_refs":[7]});
    let check = |value: &serde_json::Value| {
        schemas
            .validate("feature_guard_evidence_support", value)
            .expect("The fixed evidence-support schema must exist.")
    };
    assert!(check(&good).is_empty());
    for (key, value) in [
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
