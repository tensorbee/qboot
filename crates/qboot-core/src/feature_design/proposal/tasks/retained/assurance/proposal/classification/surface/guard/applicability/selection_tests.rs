//! Synthetic field controls; real source/provenance bindings are checked by Engine integration.
use super::*;
#[test]
fn selected_guard_fields_cannot_borrow_identity_scope_or_status() {
    let definition = serde_json::json!({"id":"arithmetic-contract","traces":["R-CON-001"]});
    let hash = serde_json::json!("b".repeat(64));
    let base = serde_json::json!({"guard_id":"arithmetic-contract","definition_sha256":hash,
        "applicability":"applicable","traces":["R-CON-001"],"reason":"The declared guard covers this path.","questions":[]});
    let check = |value: &Value| check_selection(value, &definition, &hash);
    assert!(check(&base).is_empty());
    let mut wrong = base.clone();
    wrong["guard_id"] = serde_json::json!("another-guard");
    assert!(
        !check(&wrong).is_empty(),
        "Do not borrow another selected guard."
    );
    let mut no = base.clone();
    no["applicability"] = serde_json::json!("not_applicable");
    no["traces"] = serde_json::json!([]);
    assert!(check(&no).is_empty());
    let mut uncertain = no.clone();
    uncertain["applicability"] = serde_json::json!("uncertain");
    uncertain["questions"] =
        serde_json::json!([{"question":"A framed question is validated by the caller."}]);
    assert!(check(&uncertain).is_empty());
    for (field, value) in [
        ("definition_sha256", serde_json::json!("a".repeat(64))),
        ("traces", serde_json::json!([])),
        ("traces", serde_json::json!(["R-CON-999"])),
        ("reason", serde_json::json!("   ")),
        ("questions", serde_json::json!([{}])),
    ] {
        let mut invalid = base.clone();
        invalid[field] = value;
        assert!(!check(&invalid).is_empty(), "Reject invalid {field}.");
    }
    for status in ["not_applicable", "uncertain", "invented"] {
        let mut invalid = base.clone();
        invalid["applicability"] = serde_json::json!(status);
        assert!(!check(&invalid).is_empty(), "Reject incompatible {status}.");
    }
    let mut no_question = uncertain.clone();
    no_question["questions"] = serde_json::json!([]);
    assert!(!check(&no_question).is_empty());
    let mut extra = uncertain;
    extra["questions"] = serde_json::json!([{}, {}]);
    assert!(!check(&extra).is_empty());
}
