use qboot_model::SchemaStore;
use serde_json::json;
#[test]
fn scope_assessment_is_a_fact_not_a_model_verdict() {
    let store = SchemaStore::builtin().unwrap();
    for scope in ["applicable", "not_applicable", "uncertain"] {
        let good = json!({"field":"/applicability","assessed_scope":scope,"explanation":"The source defines this scope.","source_refs":[{"first":0,"last":0}]});
        assert!(
            store
                .validate("feature_guard_scope_assessment", &good)
                .expect("Fixed scope schema must exist.")
                .is_empty()
        );
        let mut verdict = good.clone();
        verdict["ruling"] = "supported".into();
        assert!(
            !store
                .validate("feature_guard_scope_assessment", &verdict)
                .unwrap()
                .is_empty()
        );
        let mut wrong = good.clone();
        wrong["field"] = "/reason".into();
        assert!(
            !store
                .validate("feature_guard_scope_assessment", &wrong)
                .unwrap()
                .is_empty()
        );
        let mut empty = good;
        empty["source_refs"] = json!([]);
        assert_eq!(
            store
                .validate("feature_guard_scope_assessment", &empty)
                .unwrap()
                .is_empty(),
            scope == "uncertain"
        );
    }
}
