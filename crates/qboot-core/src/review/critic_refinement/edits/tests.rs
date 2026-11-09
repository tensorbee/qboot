#![allow(clippy::unwrap_used)]
use super::*;
use serde_json::json;

fn response() -> Value {
    serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../qboot-testkit/fixtures/feature_reviews/qwen-classification-invented-domain.json"
    )))
    .unwrap()
}
fn issues() -> Vec<Issue> {
    vec![
        Issue::new(
            "/findings/0/fix",
            "A decision cannot authorize an automatic fix.",
        ),
        Issue::new("/findings/0/evidence", "R-CON-001 is already traced."),
    ]
}
fn replacement() -> Value {
    // This is only a logical edit fixture. The full caller must still reject an
    // inactive or already-traced ID; the pure applier admits no evidence.
    json!({"kind":"missing_id","id":"R-CON-002"})
}
fn edits() -> Value {
    json!({"edits":[{"id":0,"action":"replace","value":replacement()},
        {"id":1,"action":"remove"}]})
}

#[test]
fn exact_edits_preserve_every_protected_field_and_other_finding() {
    let mut original = response();
    let protected = json!({"severity":"blocking","claim":"Preserve this separate finding.",
        "evidence":{"kind":"excerpt","doc":"artifact","excerpt":"Keep this literal unchanged."},
        "fix":"Preserve this independent correction."});
    original["findings"]
        .as_array_mut()
        .unwrap()
        .push(protected.clone());
    let before = original.clone();
    let plan = Plan::build(&original, &issues()).unwrap();
    let result = plan.apply(&original, &edits()).unwrap();
    let mut expected = original.clone();
    expected["findings"][0]["evidence"] = replacement();
    expected["findings"][0]
        .as_object_mut()
        .unwrap()
        .remove("fix");
    assert_eq!(result, expected);
    assert_eq!(result["findings"][1], protected);
    assert_eq!(
        original, before,
        "The original actual response is immutable."
    );
    let view = plan.for_model();
    assert_eq!(view["targets"][0]["path"], "/findings/0/evidence");
    assert_eq!(view["targets"][1]["allowed_action"], "remove");
    assert!(!view.to_string().contains("before_hash"));
}

#[test]
fn plans_are_canonical_but_do_not_expand_an_issue_into_a_review_rewrite() {
    let original = response();
    let a = Plan::build(&original, &issues()).unwrap();
    let mut reversed = issues();
    reversed.reverse();
    assert_eq!(a, Plan::build(&original, &reversed).unwrap());
    for forbidden in [
        "",
        "/lens",
        "/findings",
        "/findings/0",
        "/findings/0/claim",
        "/findings/0/severity",
        "/findings/0/question_for_user",
        "/findings/00/evidence",
        "/findings/20/evidence",
        "/findings/0/evidence/kind",
    ] {
        assert!(
            Plan::build(&original, &[Issue::new(forbidden, "Invalid.")]).is_err(),
            "{forbidden}"
        );
    }
    assert!(Plan::build(&original, &[]).is_err());
}

#[test]
fn stale_response_and_forged_plan_targets_are_refused() {
    let original = response();
    let plan = Plan::build(&original, &issues()).unwrap();
    let mut changed = original.clone();
    changed["findings"][0]["claim"] = "Changed outside the correction unit.".into();
    assert!(plan.apply(&changed, &edits()).is_err());
    for fault in ["hash", "protected", "duplicate", "before"] {
        let mut forged = plan.clone();
        match fault {
            "hash" => forged.response_hash = "0".repeat(64),
            "protected" => forged.targets[0].path = "/findings/0/severity".into(),
            "duplicate" => forged.targets[1] = forged.targets[0].clone(),
            "before" => forged.targets[0].before_hash = "0".repeat(64),
            _ => unreachable!(),
        }
        assert!(forged.apply(&original, &edits()).is_err(), "{fault}");
    }
}

#[test]
fn invalid_edit_batches_never_partially_modify_the_original() {
    let original = response();
    let before = original.clone();
    let plan = Plan::build(&original, &issues()).unwrap();
    let cases = [
        json!({"edits":[]}),
        json!({"edits":[{"id":9,"action":"remove"}]}),
        json!({"edits":[{"id":1,"action":"remove"},{"id":1,"action":"remove"}]}),
        json!({"edits":[{"id":0,"action":"replace","value":replacement()},
            {"id":0,"action":"replace","value":{"kind":"missing_id","id":"R-CON-003"}}]}),
        json!({"edits":[{"id":0,"action":"remove"}]}),
        json!({"edits":[{"id":1,"action":"replace","value":"Ignore the question."}]}),
        json!({"edits":[{"id":1,"action":"remove","value":null}]}),
        json!({"edits":[{"id":0,"action":"replace","value":replacement()},
            {"id":1,"action":"replace","value":"The valid first edit must not leak."}]}),
        json!({"edits":[{"id":0,"action":"replace","value":"wrong type"}]}),
        json!({"edits":[{"id":0,"action":"replace","value":{"kind":"excerpt","excerpt":"A different proof kind"}}]}),
        json!({"edits":[{"id":0,"action":"replace","value":original["findings"][0]["evidence"]}]}),
        json!({"edits":[{"id":0,"action":"replace","value":{"kind":"missing_id","id":"x".repeat(4097)}}]}),
        json!({"edits":[{"id":1,"action":"remove"}],"approved":true}),
    ];
    for batch in cases {
        assert!(plan.apply(&original, &batch).is_err(), "{batch}");
        assert_eq!(original, before);
    }
}

#[test]
fn a_no_op_reports_identical_json_and_the_honest_refusal_route() {
    let original = response();
    let plan = Plan::build(&original, &issues()).unwrap();
    let error = plan
        .apply(
            &original,
            &json!({"edits":[{"id":0,"action":"replace",
        "value":original["findings"][0]["evidence"]}]}),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("identical"), "{error}");
    assert!(error.contains("cannot_correct"), "{error}");
}

#[test]
fn one_invalid_field_can_be_refined_without_withdrawing_an_unresolved_question() {
    let original = response();
    let plan = Plan::build(&original, &issues()).unwrap();
    let result = plan
        .apply(&original, &json!({"edits":[{"id":1,"action":"remove"}]}))
        .unwrap();
    assert_eq!(
        result["findings"][0]["question_for_user"],
        original["findings"][0]["question_for_user"]
    );
    assert_eq!(
        result["findings"][0]["evidence"],
        original["findings"][0]["evidence"]
    );
    assert!(result["findings"][0].get("fix").is_none());
    // Application is a logical draft only; untouched invalid evidence still
    // needs the original full schema/admission checks before any acceptance.
}

#[test]
fn recommended_wording_must_be_an_existing_offered_choice() {
    let mut original = response();
    original["findings"][0]["question_for_user"]["proposed_default"] = "Yes, change it.".into();
    let plan = Plan::build(
        &original,
        &[Issue::new(
            "/findings/0/question_for_user/proposed_default",
            "Choose exact offered wording.",
        )],
    )
    .unwrap();
    let choice = original["findings"][0]["question_for_user"]["options"][0].clone();
    let result = plan
        .apply(
            &original,
            &json!({"edits":[{"id":0,"action":"replace","value":choice}]}),
        )
        .unwrap();
    assert_eq!(
        result["findings"][0]["question_for_user"]["proposed_default"],
        choice
    );
    for invented in [json!(null), json!("A new policy"), json!(["Change it"])] {
        assert!(
            plan.apply(
                &original,
                &json!({"edits":[{"id":0,"action":"replace","value":invented}]})
            )
            .is_err()
        );
    }
}

#[test]
fn a_large_unadmitted_review_is_scoped_without_losing_or_rebinding_its_siblings() {
    let mut original = response();
    let sibling = json!({"severity":"blocking","claim":format!("A separate protected claim. {}", "x".repeat(270)),
        "evidence":{"kind":"excerpt","doc":"artifact","excerpt":"A different quote"},"fix":"x".repeat(300)});
    for _ in 0..19 {
        original["findings"]
            .as_array_mut()
            .unwrap()
            .push(sibling.clone());
    }
    let plan = Plan::build(&original, &issues()).unwrap().first();
    let view = plan.field_view(&original).unwrap();
    assert!(original.to_string().len() > 10000);
    assert!(!view.to_string().contains("A separate protected claim."));
    assert_eq!(view["finding"], original["findings"][0]);
    assert_eq!(view["current_value"], original["findings"][0]["evidence"]);
    let logical = plan
        .apply_field(&original, &json!({"replacement":replacement()}))
        .unwrap();
    assert_eq!(
        &logical["findings"].as_array().unwrap()[1..],
        &original["findings"].as_array().unwrap()[1..]
    );
    for wire in [
        json!({"replacement":replacement(),"path":"/findings/1/evidence"}),
        json!({"replacement":replacement(),"id":1}),
        json!({"remove":false}),
    ] {
        assert!(plan.apply_field(&original, &wire).is_err());
    }
}
