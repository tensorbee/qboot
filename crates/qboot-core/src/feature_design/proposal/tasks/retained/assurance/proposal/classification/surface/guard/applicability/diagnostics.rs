//! Independent holdout for the existing SemanticIssue JSON-pointer protocol.
use super::*;
#[test]
fn guard_selection_diagnostics_locate_the_failed_candidate_field() {
    let definition = serde_json::json!({"id":"arithmetic-contract","traces":["R-CON-001"]});
    let hash = serde_json::json!("b".repeat(64));
    let base = serde_json::json!({"guard_id":"arithmetic-contract","definition_sha256":hash,
        "applicability":"applicable","traces":["R-CON-001"],"reason":"The declared guard covers this path.","questions":[]});
    for (field, value) in [
        ("guard_id", serde_json::json!("another-guard")),
        ("definition_sha256", serde_json::json!("a".repeat(64))),
        ("traces", serde_json::json!(["R-CON-999"])),
        ("reason", serde_json::json!("   ")),
        ("questions", serde_json::json!([{}])),
        ("applicability", serde_json::json!("invented")),
    ] {
        let mut invalid = base.clone();
        invalid[field] = value;
        let issues = selection::check_selection(&invalid, &definition, &hash);
        assert!(!issues.is_empty());
        for issue in issues {
            assert_eq!(
                issue.path,
                format!("/{field}"),
                "Use the existing candidate JSON-pointer protocol."
            );
            assert!(invalid.pointer(&issue.path).is_some());
        }
    }
}
