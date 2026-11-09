//! M1 acceptance (spec/12, spec/13 §5 step 9): every schema compiles, and the
//! sample instances in `crates/qboot-testkit/fixtures/schemas/<schema>/` validate.
//! Run by `cargo xtask schemas --check`.

// Test helpers may panic on setup failure.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;

use qboot_model::SchemaStore;
use serde_json::Value;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../qboot-testkit/fixtures/schemas")
}

fn store() -> SchemaStore {
    SchemaStore::builtin().unwrap_or_else(|e| panic!("schemas do not compile: {e}"))
}

#[test]
fn skill_review_schema_preserves_all_literal_review_constraints_and_excludes_unexecuted_evidence() {
    let schemas = store();
    let mut expected = schemas
        .bundled("feature_assurance_findings")
        .unwrap()
        .clone();
    expected.as_object_mut().unwrap().remove("title");
    expected
        .pointer_mut("/properties/findings/items/properties/evidence/oneOf")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .retain(|variant| {
            matches!(
                variant["properties"]["kind"]["const"].as_str(),
                Some("excerpt" | "contradiction")
            )
        });
    let mut actual = schemas
        .bundled("feature_skill_findings")
        .expect("One-skill critics need their own literal-only schema.")
        .clone();
    actual.as_object_mut().unwrap().remove("title");
    assert_eq!(
        actual, expected,
        "Every remaining strict constraint and question field must be identical."
    );
    for evidence in [
        serde_json::json!({"kind":"missing_id","id":"R-CON-001"}),
        serde_json::json!({"kind":"check","check":"unexecuted"}),
    ] {
        let reply = serde_json::json!({"lens":"faithfulness","findings":[{"severity":"major","claim":"A claimed defect.","evidence":evidence}]});
        assert!(
            !schemas
                .validate("feature_skill_findings", &reply)
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn every_schema_compiles() {
    let s = store();
    assert!(s.names().count() >= 11);
}

#[test]
fn private_native_review_transport_preserves_every_historical_constraint() {
    fn strip_annotations(value: &mut Value) {
        match value {
            Value::Object(fields) => {
                for annotation in ["title", "description", "$comment"] {
                    fields.remove(annotation);
                }
                for child in fields.values_mut() {
                    strip_annotations(child);
                }
            }
            Value::Array(values) => values.iter_mut().for_each(strip_annotations),
            _ => {}
        }
    }
    let schemas = store();
    let mut historical: Value = serde_json::from_str(include_str!(
        "../../qboot-testkit/fixtures/model_wire/assurance-findings-native-with-annotations.json"
    ))
    .unwrap();
    assert!(historical.get("title").is_some());
    // This captured schema has no data property named title/description. The
    // separate synthetic vocabulary control protects such names and constants.
    strip_annotations(&mut historical);
    assert_eq!(
        schemas.server("feature_assurance_findings").unwrap(),
        &historical,
        "Only non-validating transport annotations may differ from the actual recorded schema."
    );
    assert!(
        schemas
            .bundled("feature_assurance_findings")
            .unwrap()
            .get("title")
            .is_some(),
        "The strict/prompt-only schema stays self-documenting."
    );
}

#[test]
fn a_scoped_field_reply_cannot_choose_another_target_or_return_a_batch() {
    let schemas = store();
    for value in [
        serde_json::json!({"replacement":"Exact offered option"}),
        serde_json::json!({"replacement":{"kind":"contradiction","excerpt":"Exact candidate text","against":"Exact source text"}}),
        serde_json::json!({"replacement":["Owner","Reviewer"]}),
        serde_json::json!({"remove":true}),
        serde_json::json!({"cannot_correct":"No source supports this unchanged claim."}),
    ] {
        assert!(
            schemas
                .validate("feature_critic_correction", &value)
                .unwrap()
                .is_empty(),
            "{value}"
        );
    }
    for value in [
        serde_json::json!({"replacement":"text","path":"/findings/1/evidence"}),
        serde_json::json!({"replacement":"text","id":1}),
        serde_json::json!({"edits":[{"action":"remove","id":0}]}),
        serde_json::json!({"remove":false}),
        serde_json::json!({"remove":true,"replacement":"text"}),
        serde_json::json!({"replacement":null}),
        serde_json::json!({"replacement":"x".repeat(301)}),
        serde_json::json!({"cannot_correct":""}),
    ] {
        assert!(
            !schemas
                .validate("feature_critic_correction", &value)
                .unwrap()
                .is_empty(),
            "{value}"
        );
    }
}

#[test]
fn critic_field_corrections_use_closed_bounded_edits_or_an_honest_refusal() {
    let schemas = store();
    let valid = [
        serde_json::json!({"replacement":"Exact offered option"}),
        serde_json::json!({"replacement":{"kind":"excerpt","doc":"artifact","excerpt":"Exact candidate text"}}),
        serde_json::json!({"replacement":["Owner","Reviewer"]}),
        serde_json::json!({"remove":true}),
        serde_json::json!({"cannot_correct":"No source supports this unchanged claim."}),
    ];
    for value in valid {
        assert!(
            schemas
                .validate("feature_critic_correction", &value)
                .expect("the compact correction schema is registered")
                .is_empty(),
            "{value}"
        );
    }
    let invalid = [
        serde_json::json!({"edits":[]}),
        serde_json::json!({"edits":[{"action":"remove","id":32}]}),
        serde_json::json!({"edits":[{"action":"remove","id":-1}]}),
        serde_json::json!({"edits":[{"action":"remove","id":0,"value":null}]}),
        serde_json::json!({"edits":[{"action":"replace","id":0}]}),
        serde_json::json!({"edits":[{"action":"replace","id":0,"value":true}]}),
        serde_json::json!({"edits":[{"action":"replace","id":0,"value":null}]}),
        serde_json::json!({"edits":[{"action":"replace","id":0,"value":"x".repeat(301)}]}),
        serde_json::json!({"edits":[{"action":"remove","id":0}],"approved":true}),
        serde_json::json!({"cannot_correct":""}),
        serde_json::json!({"cannot_correct":"No support.","edits":[{"action":"remove","id":0}]}),
    ];
    for value in invalid {
        assert!(
            !schemas
                .validate("feature_critic_correction", &value)
                .unwrap()
                .is_empty(),
            "{value}"
        );
    }
}

#[test]
fn private_assurance_questions_offer_options_before_generating_a_recommendation() {
    fn questions(value: &Value, found: &mut Vec<Value>) {
        match value {
            Value::Object(fields) => {
                if fields.get("properties").is_some_and(|properties| {
                    properties.get("question").is_some()
                        && properties.get("recommendation_reason").is_some()
                }) {
                    found.push(value.clone());
                }
                for child in fields.values() {
                    questions(child, found);
                }
            }
            Value::Array(values) => values.iter().for_each(|child| questions(child, found)),
            _ => {}
        }
    }
    let schemas = store();
    let mut native_questions = Vec::new();
    questions(
        schemas.server("feature_assurance_findings").unwrap(),
        &mut native_questions,
    );
    assert!(!native_questions.is_empty());
    for question in native_questions {
        // This is the serializer used by Client::stream_once for the actual body.
        let wire = qboot_model::schema::wire_json(&question);
        let options = wire.find("\"options\":{").unwrap();
        let recommendation = wire.find("\"proposed_default\":{").unwrap();
        assert!(
            options < recommendation,
            "Offered options must precede the exact selected wording on the native wire: {wire}"
        );
        assert_eq!(serde_json::from_str::<Value>(&wire).unwrap(), question);
    }
    // Existing protocols keep their original generation order.
    let legacy = schemas.bundled("review_findings").unwrap();
    assert_eq!(
        legacy["properties"]["findings"]["items"]["properties"]["question_for_user"]["required"],
        serde_json::json!([
            "question",
            "why",
            "proposed_default",
            "options",
            "recommendation_reason"
        ])
    );
}

#[test]
fn compact_assurance_annotations_preserve_documentary_review_constraints() {
    fn without_annotations(value: &mut Value) {
        match value {
            Value::Object(fields) => {
                for name in ["title", "description", "$comment"] {
                    fields.remove(name);
                }
                for child in fields.values_mut() {
                    without_annotations(child);
                }
            }
            Value::Array(values) => values.iter_mut().for_each(without_annotations),
            _ => {}
        }
    }
    let schemas = store();
    let mut expected = schemas.bundled("review_findings").unwrap().clone();
    expected["properties"]["lens"]["enum"] =
        serde_json::json!(["faithfulness", "gaps", "scope", "testability", "prose"]);
    expected["properties"]["findings"]["items"]["properties"]["evidence"]["oneOf"]
        .as_array_mut()
        .unwrap()
        .retain(|kind| kind["properties"]["kind"]["const"] != "counterexample");
    let required = &mut expected["properties"]["findings"]["items"]["properties"]["question_for_user"]
        ["required"];
    let generation_order = serde_json::json!([
        "question",
        "why",
        "options",
        "proposed_default",
        "recommendation_reason"
    ]);
    let original_fields = required.as_array().unwrap();
    let ordered_fields = generation_order.as_array().unwrap();
    assert_eq!(original_fields.len(), ordered_fields.len());
    assert!(
        ordered_fields
            .iter()
            .all(|field| original_fields.contains(field))
    );
    *required = generation_order;
    let mut actual = schemas
        .bundled("feature_assurance_findings")
        .unwrap()
        .clone();
    without_annotations(&mut expected);
    without_annotations(&mut actual);
    assert_eq!(
        actual, expected,
        "Only excluded code evidence, stage lenses, annotations and question generation order differ; every validation constraint remains."
    );
}

#[test]
fn feature_drafts_require_complete_design_and_framed_questions_without_execution_claims() {
    let s = store();
    let value: Value = serde_json::from_str(
        &fs::read_to_string(fixtures().join("feature_design/library.json")).unwrap(),
    )
    .unwrap();
    assert!(
        s.validate("feature_design", &value)
            .is_some_and(|issues| issues.is_empty()),
        "the dedicated feature draft schema must be registered"
    );
    for field in [
        "behaviour",
        "interfaces",
        "state_data",
        "errors",
        "boundaries",
        "test_intentions",
        "citations",
        "assurance_notes",
    ] {
        let mut missing = value.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(
            !s.validate("feature_design", &missing).unwrap().is_empty(),
            "{field}"
        );
    }
    let mut claimed = value.clone();
    claimed["approved"] = true.into();
    assert!(!s.validate("feature_design", &claimed).unwrap().is_empty());
    let mut unframed = value;
    unframed["questions"] = serde_json::json!([{"question":"May the interface change?"}]);
    assert!(!s.validate("feature_design", &unframed).unwrap().is_empty());
}

#[test]
fn assurance_drafts_reject_execution_authority_and_incomplete_surface_evidence() {
    let s = store();
    let value: Value = serde_json::from_str(
        &fs::read_to_string(fixtures().join("feature_assurance/library.json")).unwrap(),
    )
    .unwrap();
    assert!(s.validate("feature_assurance", &value).unwrap().is_empty());
    for field in ["approved", "command", "files", "runtime_grants", "executed"] {
        let mut bad = value.clone();
        bad[field] = true.into();
        assert!(
            !s.validate("feature_assurance", &bad).unwrap().is_empty(),
            "{field}"
        );
    }
    for field in [
        "task_key",
        "path",
        "domains",
        "traces",
        "reason",
        "citations",
        "guard_duties",
        "skills",
        "question_refs",
    ] {
        let mut bad = value.clone();
        bad["surfaces"][0].as_object_mut().unwrap().remove(field);
        assert!(
            !s.validate("feature_assurance", &bad).unwrap().is_empty(),
            "{field}"
        );
    }
    for field in ["sha256", "basis", "quote", "path"] {
        let mut bad = value.clone();
        bad["surfaces"][0]["citations"][0]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(
            !s.validate("feature_assurance", &bad).unwrap().is_empty(),
            "{field}"
        );
    }
    let mut bad = value;
    bad["questions"] = serde_json::json!([{"question":"May policy change?"}]);
    assert!(!s.validate("feature_assurance", &bad).unwrap().is_empty());
}

#[test]
fn audit_rulings_require_a_decision_without_requiring_one_from_a_repairer_dispute() {
    let s = store();
    let dispute = serde_json::json!({"test_name":"unicode_prefix", "spec_ref":"R-CON-001", "reason":"The byte boundary preserves the accent."});
    assert!(s.validate("test_dispute", &dispute).unwrap().is_empty());
    assert!(
        !s.validate("test_audit", &dispute)
            .expect("dedicated audit schema")
            .is_empty()
    );
    let mut ruling = dispute.clone();
    ruling["spec_excerpt"] = "Preserve every original byte.".into();
    ruling["ruling"] = "upheld".into();
    assert!(s.validate("test_audit", &ruling).unwrap().is_empty());
    for value in [
        serde_json::Value::Null,
        serde_json::json!(""),
        serde_json::json!("maybe"),
    ] {
        ruling["ruling"] = value;
        assert!(!s.validate("test_audit", &ruling).unwrap().is_empty());
    }
    ruling["ruling"] = "rejected".into();
    ruling["spec_excerpt"] = "".into();
    assert!(s.validate("test_audit", &ruling).unwrap().is_empty());
    ruling["unknown"] = true.into();
    assert!(!s.validate("test_audit", &ruling).unwrap().is_empty());
}

#[test]
fn proposed_task_reviews_offer_only_literal_evidence_without_execution_claims() {
    let s = store();
    let value: Value = serde_json::from_str(
        &fs::read_to_string(fixtures().join("feature_task_findings/literal-gap.json")).unwrap(),
    )
    .unwrap();
    assert!(
        s.validate("feature_task_findings", &value)
            .unwrap()
            .is_empty()
    );
    let mut contradiction = value.clone();
    contradiction["findings"][0]["evidence"] = serde_json::json!({
        "kind":"contradiction", "excerpt":"Always panic.", "against":"Wrap if overflow checks are disabled."
    });
    assert!(
        s.validate("feature_task_findings", &contradiction)
            .unwrap()
            .is_empty()
    );
    for evidence in [
        serde_json::json!({"kind":"missing_id","id":"R-CON-001"}),
        serde_json::json!({"kind":"check","check":"planned_test"}),
        serde_json::json!({"kind":"counterexample","test_name":"planned_test","test_code":"fn planned_test() {}"}),
    ] {
        let mut bad = value.clone();
        bad["findings"][0]["evidence"] = evidence;
        assert!(
            !s.validate("feature_task_findings", &bad)
                .unwrap()
                .is_empty()
        );
        assert!(
            s.validate("review_findings", &bad).unwrap().is_empty(),
            "legacy schema remains unchanged"
        );
    }
    for severity in ["blocking", "major", "minor"] {
        let mut valid = value.clone();
        valid["findings"][0]["severity"] = severity.into();
        assert!(
            s.validate("feature_task_findings", &valid)
                .unwrap()
                .is_empty()
        );
    }
    let mut bad = value;
    bad["findings"][0]["approved"] = true.into();
    assert!(
        !s.validate("feature_task_findings", &bad)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn every_output_schema_has_a_valid_sample() {
    let s = store();
    let mut checked = 0;
    for name in s.names().filter(|n| *n != "common") {
        let dir = fixtures().join(name);
        let entries = fs::read_dir(&dir)
            .unwrap_or_else(|_| panic!("no sample instances in {}", dir.display()));
        let mut count = 0;
        for entry in entries {
            let path = entry.expect("dir entry").path();
            let text = fs::read_to_string(&path).expect("read sample");
            let value: Value =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let issues = s.validate(name, &value).expect("known schema");
            assert!(issues.is_empty(), "{}: {issues:#?}", path.display());
            count += 1;
        }
        assert!(count > 0, "{name}: needs at least one sample");
        checked += count;
    }
    assert!(checked >= 10);
}

#[test]
fn samples_with_a_broken_field_are_rejected() {
    let s = store();
    let text = fs::read_to_string(fixtures().join("question_batch/round-architecture.json"))
        .expect("sample");
    let mut value: Value = serde_json::from_str(&text).expect("json");
    value["questions"][0]["priority"] = Value::from(9);
    value["questions"][1]["key"] = Value::from("Q-ARC-001");
    let issues = s.validate("question_batch", &value).expect("known schema");
    let paths: Vec<&str> = issues.iter().map(|i| i.path.as_str()).collect();
    assert!(paths.contains(&"/questions/0/priority"), "{issues:?}");
    assert!(paths.contains(&"/questions/1/key"), "{issues:?}");
}

#[test]
fn applicability_meaning_requires_scoped_verdicts_and_supporting_sources() {
    let schemas = store();
    assert!(
        schemas.bundled("feature_applicability_meaning").is_some(),
        "Mandatory applicability checks need their own schema."
    );
    let citation = serde_json::json!({"path":"docs/contracts/arithmetic.md","sha256":"0".repeat(64),"basis":"approved","quote":"The function performs no I/O."});
    for field in ["/applicability", "/clauses", "/reason", "/citations"] {
        for ruling in ["supported", "unsupported", "uncertain"] {
            let citations = if ruling == "uncertain" {
                serde_json::json!([])
            } else {
                serde_json::json!([citation.clone()])
            };
            let value = serde_json::json!({"field":field,"ruling":ruling,"explanation":"The exact contract determines whether this claim is supported.","citations":citations});
            assert!(
                schemas
                    .validate("feature_applicability_meaning", &value)
                    .unwrap()
                    .is_empty(),
                "{value}"
            );
        }
    }
    let base = serde_json::json!({"field":"/reason","ruling":"unsupported","explanation":"The claim contradicts the approved contract.","citations":[citation]});
    for fault in [
        "root",
        "unknown_field",
        "pass_flag",
        "severity",
        "no_support",
        "unknown_ruling",
    ] {
        let mut bad = base.clone();
        match fault {
            "root" => bad["field"] = "/".into(),
            "unknown_field" => bad["field"] = "/policy".into(),
            "pass_flag" => bad["passed"] = true.into(),
            "severity" => bad["severity"] = "minor".into(),
            "no_support" => bad["citations"] = serde_json::json!([]),
            "unknown_ruling" => bad["ruling"] = "looks_fine".into(),
            _ => unreachable!(),
        }
        assert!(
            !schemas
                .validate("feature_applicability_meaning", &bad)
                .unwrap()
                .is_empty(),
            "{fault}"
        );
    }
}

#[test]
fn generation_views_are_strict_subsets_of_their_canonical_shapes() {
    let schemas = store();
    let mut literal = schemas
        .bundled("feature_classification_literal_findings")
        .unwrap()
        .clone();
    let mut skill = schemas.bundled("feature_skill_findings").unwrap().clone();
    literal.as_object_mut().unwrap().remove("title");
    skill.as_object_mut().unwrap().remove("title");
    assert_eq!(
        literal, skill,
        "Every literal finding and question constraint is retained."
    );
    let base = schemas.bundled("feature_critic_correction").unwrap();
    let expected = base["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["properties"].get("cannot_correct").is_some())
        .unwrap();
    let mut actual = schemas.bundled("feature_critic_refusal").unwrap().clone();
    actual.as_object_mut().unwrap().remove("title");
    assert_eq!(
        &actual, expected,
        "Refusal is an unchanged canonical alternative, never a new acceptance."
    );
    for reason in ["x".into(), "x".repeat(300)] {
        let value = serde_json::json!({"cannot_correct":reason});
        assert!(
            schemas
                .validate("feature_critic_refusal", &value)
                .unwrap()
                .is_empty()
        );
        assert!(
            schemas
                .validate("feature_critic_correction", &value)
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn generation_view_negative_samples_are_rejected() {
    let schemas = store();
    for name in [
        "feature_critic_refusal",
        "feature_classification_literal_findings",
    ] {
        let dir = fixtures()
            .parent()
            .unwrap()
            .join("schema_rejections")
            .join(name);
        for file in fs::read_dir(dir).unwrap() {
            let file = file.unwrap().path();
            let value: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
            assert!(
                !schemas.validate(name, &value).unwrap().is_empty(),
                "{}",
                file.display()
            );
        }
    }
}
