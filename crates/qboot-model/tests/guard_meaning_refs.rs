//! Closed wire shape; actual corpus membership and quotation derivation are core checks.
#![allow(clippy::unwrap_used)]
use qboot_model::SchemaStore;
use serde_json::{Value, json};
#[test]
fn guard_meaning_references_cannot_invent_source_identity_or_quotation() {
    let schemas = SchemaStore::builtin().unwrap();
    let good = json!({"field":"/reason","ruling":"unsupported","explanation":"The original source does not support executed proof.","source_refs":[{"first":0,"last":0}]});
    let check = |v: &Value| {
        schemas
            .validate("feature_guard_meaning_refs", v)
            .expect("The closed Guard source-reference schema must be registered.")
    };
    assert!(check(&good).is_empty());
    for field in [
        "path",
        "sha256",
        "basis",
        "quote",
        "citations",
        "proof",
        "accepted",
    ] {
        let mut bad = good.clone();
        bad[field] = json!("invented");
        assert!(!check(&bad).is_empty(), "{field}");
        let mut bad = good.clone();
        bad["source_refs"][0][field] = json!("invented");
        assert!(!check(&bad).is_empty(), "{field}");
    }
    for refs in [
        json!([]),
        json!([{"first":-1,"last":0}]),
        json!([{"first":0,"last":"0"}]),
        json!([{"first":4096,"last":4096}]),
    ] {
        let mut bad = good.clone();
        bad["source_refs"] = refs;
        assert!(!check(&bad).is_empty());
    }
    let mut uncertain = good.clone();
    uncertain["ruling"] = "uncertain".into();
    uncertain["source_refs"] = json!([]);
    assert!(check(&uncertain).is_empty());
    let mut unresolved = good;
    unresolved["source_refs"] = json!([{"first":4095,"last":4095}]);
    assert!(
        check(&unresolved).is_empty(),
        "Source membership is independently checked against the original corpus."
    );
}
