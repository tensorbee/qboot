//! Synthetic set-algebra controls, never model or approval evidence.
use super::*;
use std::collections::BTreeSet;
fn response() -> Value {
    json!({"lens":"gaps","findings":[{
    "severity":"minor","claim":"A required trace is missing.",
    "evidence":{"kind":"missing_id","id":"R-CON-999"},"fix":"Keep this exact fix.",
    "details":{"eligible_ids":"This domain value must stay exact."}}]})
}
fn context() -> EvidenceContext {
    let set = |items: &[&str]| -> BTreeSet<String> { items.iter().map(|s| (*s).into()).collect() };
    EvidenceContext {
        docs: vec![],
        active_ids: set(&["AC1", "R-CON-004", "R-CON-001", "R-CON-002"]),
        in_scope: set(&["R-CON-999", "R-CON-004", "R-CON-002", "R-CON-001"]),
        cited: set(&["R-CON-001"]),
        inputs: "Complete original source Ω, never changed.".into(),
        source_literals: vec!["Original literal.".into()],
        failing_checks: vec![],
    }
}
#[test]
fn eligible_choices_are_complete_sorted_active_in_scope_and_not_cited() {
    let original = response();
    let artifact = json!({"full":"candidate"});
    let mut ctx = context();
    let plan = edits::Plan::build(
        &original,
        &[Issue::new("/findings/0/evidence", "Invalid original ID.")],
    )
    .unwrap()
    .first();
    let base = packet("gaps", &artifact, &original, &plan).unwrap();
    let mut result = constrained_packet("gaps", &artifact, &original, &plan, &ctx).unwrap();
    assert_eq!(
        result["selected_field"]["eligible_ids"],
        json!(["R-CON-002", "R-CON-004"])
    );
    assert_eq!(result["selected_field"]["finding"], original["findings"][0]);
    assert_eq!(result["candidate"], artifact);
    result["selected_field"]
        .as_object_mut()
        .unwrap()
        .remove("eligible_ids");
    assert_eq!(
        result, base,
        "No other field may be changed, omitted or summarized."
    );
    assert_eq!(ctx.inputs, "Complete original source Ω, never changed.");
    assert_eq!(ctx.active_ids, context().active_ids);
    assert_eq!(ctx.cited, context().cited);
    ctx.in_scope = BTreeSet::from(["R-CON-001".into()]);
    assert_eq!(
        constrained_packet("gaps", &artifact, &original, &plan, &ctx).unwrap()["selected_field"]["eligible_ids"],
        json!([])
    );
}
#[test]
fn other_kinds_and_other_selected_fields_keep_the_base_packet_exactly() {
    let artifact = json!({"full":"candidate"});
    let ctx = context();
    let mut excerpt = response();
    excerpt["findings"][0]["evidence"] =
        json!({"kind":"excerpt","doc":"artifact","excerpt":"An exact complete quote."});
    let plan = edits::Plan::build(
        &excerpt,
        &[Issue::new(
            "/findings/0/evidence",
            "Invalid original quote.",
        )],
    )
    .unwrap()
    .first();
    assert_eq!(
        constrained_packet("gaps", &artifact, &excerpt, &plan, &ctx).unwrap(),
        packet("gaps", &artifact, &excerpt, &plan).unwrap()
    );
    let mut decision = response();
    decision["findings"][0]["question_for_user"] = json!({"question":"An unanswered decision.","options":["Keep","Change"],"proposed_default":"Keep","recommendation_reason":"Preserve the contract.","why":"Approval is unresolved."});
    let plan = edits::Plan::build(
        &decision,
        &[Issue::new("/findings/0/fix", "Conflicting fix.")],
    )
    .unwrap()
    .first();
    assert_eq!(
        constrained_packet("gaps", &artifact, &decision, &plan, &ctx).unwrap(),
        packet("gaps", &artifact, &decision, &plan).unwrap()
    );
}

#[test]
fn generation_views_never_suppress_an_admissible_missing_id_or_current_check() {
    let mut ctx = context();
    assert_eq!(
        initial_schema_view(&ctx),
        None,
        "Uncited active requirements retain the full grammar."
    );
    ctx.cited.extend(["R-CON-002".into(), "R-CON-004".into()]);
    assert_eq!(
        initial_schema_view(&ctx),
        Some(SchemaView::ClassificationLiteral)
    );
    assert!(
        ctx.active_ids.contains("AC1"),
        "Global AC facts remain visible."
    );
    ctx.failing_checks.push("a_real_current_check".into());
    assert_eq!(
        initial_schema_view(&ctx),
        None,
        "Current check evidence remains available."
    );
}
