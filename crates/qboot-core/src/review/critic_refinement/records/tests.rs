//! Synthetic wire controls; no actual model or whole-feature result is claimed.
#![allow(clippy::unwrap_used)]
use super::*;
use qboot_model::{CallId, Usage};

fn result(id: &str, value: Value) -> ChatResult<Value> {
    ChatResult {
        raw: value.to_string(),
        value,
        reasoning: String::new(),
        usage: Usage::default(),
        attempts: 1,
        transport_retries: 0,
        call_id: CallId(id.into()),
        log_path: None,
    }
}

fn fixture(severity: &str) -> (FeatureCritic, Value, EvidenceContext) {
    fixture_fields(severity, 1)
}
fn fixture_fields(severity: &str, count: usize) -> (FeatureCritic, Value, EvidenceContext) {
    let artifact = json!({"summary":"The library returns a sum for every input."});
    let mut context = super::super::super::evidence_context(
        &[super::super::super::RenderedDoc {
            name: "artifact".into(),
            head: artifact.to_string(),
            sections: vec![],
        }],
        "Return the exact sum when representable.",
        &Default::default(),
    );
    super::super::super::augment_literal_evidence(&mut context, &artifact, None, None);
    let mut original = result(
        "original-critic",
        json!({"lens":"faithfulness","findings":[{
            "severity":severity,"claim":"The universal guarantee exceeds its source.",
            "evidence":{"kind":"contradiction","excerpt":"The library returns a sum for every input.","against":"An invented source statement."},
            "fix":"Limit the statement to representable results."
        }]}),
    );
    let patch = result(
        "actual-correction",
        json!({"replacement":{
            "kind":"contradiction","excerpt":"The library returns a sum for every input.","against":"Return the exact sum when representable."
        }}),
    );
    let finding = original.value["findings"][0].clone();
    for index in 1..count {
        let mut other = finding.clone();
        other["claim"] =
            format!("Independent defect number {index} in the universal guarantee.").into();
        original.value["findings"]
            .as_array_mut()
            .unwrap()
            .push(other);
    }
    let dir = tempfile::tempdir().unwrap();
    qboot_testkit::sprint0::write_project(dir.path()).unwrap();
    let project = Project::load(dir.path()).unwrap();
    let metadata = BTreeMap::new();
    let frozen = None;
    let unit = Unit {
        project: &project,
        scope: "feature-assurance-classification:STORY-001",
        metadata: &metadata,
        frozen: &frozen,
        inputs: &context.inputs,
        artifact: &artifact,
        evidence: &context,
        lens: "faithfulness",
        input_limit: Some(6000),
    };
    let mut logical = original.value.clone();
    let mut fields = Vec::new();
    for index in 0..count {
        let plan = edits::Plan::build(
            &logical,
            &admission(&logical, "faithfulness", &context).unwrap(),
        )
        .unwrap()
        .first();
        let mut patch = patch.clone();
        patch.call_id = CallId(format!("actual-correction-{index}"));
        let after = apply_checked(&logical, &plan, &patch.value, "faithfulness", &context).unwrap();
        fields.push(unit.record_field(&logical, &patch, &plan, &after).unwrap());
        logical = after;
    }
    let correction = CriticRefinement {
        output_limit: u8::try_from(count + 1).unwrap(),
        transport_limit: 2,
        original_attempts: 1,
        original_transport_retries: 0,
        logical_response_hash: super::super::super::artifact_hash(&logical),
        fields,
    };
    let record = FeatureCritic::capture_refined(
        "faithfulness",
        &original.call_id.0,
        &original.value,
        &artifact,
        &context,
        correction,
    )
    .unwrap();
    (record, artifact, context)
}

#[test]
fn replay_retains_actual_responses_and_negative_severities() {
    for severity in ["blocking", "major", "minor"] {
        let (record, artifact, context) = fixture(severity);
        let original: Value = serde_json::from_str(&record.response_json).unwrap();
        assert_eq!(
            original["findings"][0]["evidence"]["against"],
            "An invented source statement."
        );
        let logical = replay(
            "faithfulness",
            &record.call_id,
            &original,
            &artifact,
            &context,
            record.refinement.as_ref().unwrap(),
        )
        .unwrap();
        assert_eq!(logical["findings"][0]["severity"], severity);
        assert_eq!(
            logical["findings"][0]["claim"],
            original["findings"][0]["claim"]
        );
        assert_eq!(
            record
                .require_classification_passing("faithfulness", &artifact, &context)
                .is_ok(),
            severity != "blocking"
        );
        assert!(
            record
                .require_task_passing("faithfulness", &artifact, &context)
                .is_err()
        );
    }
}

#[test]
fn component_bindings_and_shared_limits_survive_rehashed_record_changes() {
    let (original, artifact, context) = fixture("major");
    for fault in [
        "role",
        "same_call",
        "empty_call",
        "long_call",
        "schema",
        "source",
        "artifact",
        "packet",
        "plan",
        "response_hash",
        "logical_hash",
        "zero_limit",
        "zero_original",
        "zero_correction",
        "original_over_limit",
        "correction_over_limit",
        "original_transport",
        "correction_transport",
        "main_rule",
        "missing_component",
    ] {
        let mut changed = original.clone();
        let compound = changed.refinement.as_mut().unwrap();
        let record = &mut compound.fields[0];
        match fault {
            "role" => record.role = "reviewer".into(),
            "same_call" => record.call_id = changed.call_id.clone(),
            "empty_call" => record.call_id.clear(),
            "long_call" => record.call_id = "x".repeat(161),
            "schema" => record.schema_hash = "0".repeat(64),
            "source" => record.inputs_hash = "0".repeat(64),
            "artifact" => record.artifact_hash = "0".repeat(64),
            "packet" => record.packet_hash = "0".repeat(64),
            "plan" => record.plan_hash = "0".repeat(64),
            "response_hash" => record.response_hash = "0".repeat(64),
            "logical_hash" => record.logical_response_hash = "0".repeat(64),
            "zero_limit" => compound.output_limit = 0,
            "zero_original" => compound.original_attempts = 0,
            "zero_correction" => record.attempts = 0,
            "original_over_limit" => compound.original_attempts = 3,
            "correction_over_limit" => record.attempts = 2,
            "original_transport" => compound.original_transport_retries = 3,
            "correction_transport" => record.transport_retries = 3,
            "main_rule" => changed.rule = "feature-critic-unit-v2".into(),
            "missing_component" => {
                changed.refinement = None;
                changed.rule = "feature-critic-unit-v2".into();
            }
            _ => unreachable!(),
        }
        assert!(
            changed
                .require_classification_passing("faithfulness", &artifact, &context)
                .is_err(),
            "{fault}"
        );
    }
}

#[test]
fn schema_valid_corrections_cannot_borrow_evidence_or_edit_protected_fields() {
    let (original, artifact, context) = fixture("major");
    for patch in [
        json!({"cannot_correct":"The claim has no support."}),
        json!({"replacement":"wrong JSON type"}),
        json!({"remove":true}),
        json!({"replacement":{"kind":"excerpt","doc":"artifact","excerpt":"The library returns a sum for every input."}}),
        json!({"replacement":{"kind":"contradiction","excerpt":"The library returns a sum for every input.","against":"Another invented source clause."}}),
    ] {
        let mut changed = original.clone();
        let compound = changed.refinement.as_mut().unwrap();
        let record = &mut compound.fields[0];
        record.response_json = patch.to_string();
        record.response_hash = super::super::super::artifact_hash(&patch);
        assert!(
            changed
                .require_classification_passing("faithfulness", &artifact, &context)
                .is_err()
        );
    }
    let mut noncanonical = original.clone();
    noncanonical.refinement.as_mut().unwrap().fields[0]
        .response_json
        .push('\n');
    assert!(
        noncanonical
            .require_classification_passing("faithfulness", &artifact, &context)
            .is_err()
    );
}

#[test]
fn an_already_valid_negative_cannot_be_regraded_through_refinement() {
    let (mut record, artifact, context) = fixture("major");
    let mut response: Value = serde_json::from_str(&record.response_json).unwrap();
    response["findings"][0]["evidence"]["against"] =
        "Return the exact sum when representable.".into();
    assert!(
        admission(&response, "faithfulness", &context)
            .unwrap()
            .is_empty()
    );
    record.response_json = response.to_string();
    record.response_hash = super::super::super::artifact_hash(&response);
    assert!(
        record
            .require_classification_passing("faithfulness", &artifact, &context)
            .is_err()
    );
}

#[test]
fn sequential_field_replay_rejects_missing_reordered_and_reused_components() {
    let (original, artifact, context) = fixture_fields("major", 2);
    original
        .require_classification_passing("faithfulness", &artifact, &context)
        .unwrap();
    for fault in [
        "swap",
        "omit_first",
        "omit_last",
        "repeat",
        "reuse_call",
        "path",
        "prior",
        "total_outputs",
        "total_transport",
        "final",
    ] {
        let mut changed = original.clone();
        let record = changed.refinement.as_mut().unwrap();
        match fault {
            "swap" => record.fields.swap(0, 1),
            "omit_first" => {
                record.fields.remove(0);
            }
            "omit_last" => {
                record.fields.pop();
            }
            "repeat" => record.fields.push(record.fields[1].clone()),
            "reuse_call" => record.fields[1].call_id = record.fields[0].call_id.clone(),
            "path" => record.fields[1].field_path = "/findings/0/evidence".into(),
            "prior" => {
                record.fields[1].prior_response_hash = record.fields[0].prior_response_hash.clone()
            }
            "total_outputs" => record.fields[0].attempts = 2,
            "total_transport" => {
                record.fields[0].transport_retries = 2;
                record.fields[1].transport_retries = 1;
            }
            "final" => record.logical_response_hash = "0".repeat(64),
            _ => unreachable!(),
        }
        assert!(
            changed
                .require_classification_passing("faithfulness", &artifact, &context)
                .is_err(),
            "{fault}"
        );
    }
}

#[test]
fn a_field_cannot_unlock_a_previously_valid_recommendation() {
    let (record, artifact, context) = fixture("major");
    let mut response: Value = serde_json::from_str(&record.response_json).unwrap();
    response["findings"][0]["evidence"]["against"] =
        "Return the exact sum when representable.".into();
    response["findings"][0]
        .as_object_mut()
        .unwrap()
        .remove("fix");
    response["findings"][0]["question_for_user"] = json!({
        "question":"Who approves the arithmetic policy?", "why":"The choice assigns approval responsibility.",
        "options":["Owner","owner"], "proposed_default":"Owner",
        "recommendation_reason":"The owner is responsible for the arithmetic contract."
    });
    let issues = admission(&response, "faithfulness", &context).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].path, "/findings/0/question_for_user/options");
    let plan = edits::Plan::build(&response, &issues).unwrap().first();
    let before = response.clone();
    assert!(
        apply_checked(
            &response,
            &plan,
            &json!({"replacement":["Maintainer","Reviewer"]}),
            "faithfulness",
            &context
        )
        .is_err()
    );
    let logical = apply_checked(
        &response,
        &plan,
        &json!({"replacement":["Owner","Reviewer"]}),
        "faithfulness",
        &context,
    )
    .unwrap();
    assert_eq!(response, before);
    assert_eq!(
        logical["findings"][0]["question_for_user"]["proposed_default"],
        "Owner"
    );
    assert_eq!(logical["findings"][0]["severity"], "major");
    assert_eq!(
        artifact["summary"],
        "The library returns a sum for every input."
    );
}
