//! The model selects individual source blocks, never file-spanning ranges.
use qboot_model::SchemaStore;
use serde_json::json;
#[test]
fn guard_wire_selects_individual_ids_and_refuses_legacy_ranges() {
    let store = SchemaStore::builtin().expect("builtin schemas");
    for (schema, key, verdict) in [
        ("feature_guard_meaning_refs", "ruling", "unsupported"),
        (
            "feature_guard_scope_assessment",
            "assessed_scope",
            "applicable",
        ),
    ] {
        let mut response = json!({"field":"/applicability","explanation":"The original sources establish this scope.","source_refs":[0,7]});
        response[key] = json!(verdict);
        assert!(
            store
                .validate(schema, &response)
                .expect("fixed schema")
                .is_empty(),
            "{schema}: individual blocks must be selectable"
        );
        for refs in [
            json!([{"first":0,"last":7}]),
            json!([-1]),
            json!([4096]),
            json!([0.5]),
            json!(["0"]),
            json!([0, 1, 2, 3, 4]),
            json!([0, 0]),
        ] {
            response["source_refs"] = refs;
            assert!(
                !store
                    .validate(schema, &response)
                    .expect("fixed schema")
                    .is_empty(),
                "{schema}: {}",
                response["source_refs"]
            );
        }
    }
}
