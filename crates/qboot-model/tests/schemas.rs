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
fn every_schema_compiles() {
    let s = store();
    assert!(s.names().count() >= 11);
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
    let mut actual = schemas
        .bundled("feature_assurance_findings")
        .unwrap()
        .clone();
    without_annotations(&mut expected);
    without_annotations(&mut actual);
    assert_eq!(
        actual, expected,
        "Only the already-excluded code evidence and stage lenses differ; no validation constraint may be shortened away."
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
