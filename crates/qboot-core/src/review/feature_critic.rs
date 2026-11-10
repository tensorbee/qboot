//! Complete admitted whole-design responses, including passes. These records
//! preserve review evidence; they confer no design or execution approval.
use crate::{error::CoreError, evidence::EvidenceContext};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::OnceLock;

const RULE: &str = "feature-critic-unit-v2";
const LIMIT: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FeatureCritic {
    pub lens: String,
    pub call_id: String,
    pub artifact_hash: String,
    pub inputs_hash: String,
    pub response_hash: String,
    pub schema_hash: String,
    pub rule: String,
    pub response_json: String,
    /// Keep ordinary records small; refined reviews retain actual field calls.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub refinement: Option<Box<super::CriticRefinement>>,
}

fn refused(message: impl Into<String>) -> CoreError {
    CoreError::Refused(format!("feature critic evidence: {}", message.into()))
}

impl FeatureCritic {
    #[cfg(test)]
    pub(crate) fn capture(
        lens: &str,
        call_id: &str,
        response: &Value,
        artifact: &Value,
        context: &EvidenceContext,
    ) -> Result<Self, CoreError> {
        Self::capture_for("feature_design", lens, call_id, response, artifact, context)
    }

    pub(crate) fn capture_for(
        kind: &str,
        lens: &str,
        call_id: &str,
        response: &Value,
        artifact: &Value,
        context: &EvidenceContext,
    ) -> Result<Self, CoreError> {
        let schema_name = super::critic_schema(kind);
        let kinds = if matches!(
            kind,
            "feature_tasks" | "feature_skill_applicability" | "feature_guard_applicability"
        ) {
            super::LITERAL_EVIDENCE
        } else {
            super::DOCUMENT_EVIDENCE
        };
        static SCHEMAS: OnceLock<Result<qboot_model::SchemaStore, String>> = OnceLock::new();
        let schemas = SCHEMAS
            .get_or_init(|| qboot_model::SchemaStore::builtin().map_err(|e| e.to_string()))
            .as_ref()
            .map_err(refused)?;
        let schema = schemas
            .bundled(schema_name)
            .ok_or_else(|| refused("the review schema is missing"))?;
        if call_id.is_empty()
            || call_id.len() > 160
            || response["lens"].as_str() != Some(lens)
            || schemas
                .validate(schema_name, response)
                .is_none_or(|issues| !issues.is_empty())
        {
            return Err(refused(
                "the response identity, lens or schema does not match its unit",
            ));
        }
        for finding in response["findings"].as_array().into_iter().flatten() {
            let evidence = &finding["evidence"];
            if !kinds.contains(&evidence["kind"].as_str().unwrap_or_default())
                || crate::evidence::verify(evidence, context) != crate::evidence::Verdict::Verified
            {
                return Err(refused(
                    "a retained finding does not have admissible evidence",
                ));
            }
        }
        let response_json = response.to_string();
        if response_json.len() > LIMIT {
            return Err(refused("the retained response exceeds its byte limit"));
        }
        Ok(Self {
            lens: lens.into(),
            call_id: call_id.into(),
            artifact_hash: super::artifact_hash(artifact),
            inputs_hash: Self::input_hash(context)?,
            response_hash: super::artifact_hash(response),
            schema_hash: super::artifact_hash(schema),
            rule: if kind == "feature_skill_applicability" {
                format!("{RULE}/skill-applicability-v1")
            } else if kind == "feature_guard_applicability" {
                format!("{RULE}/guard-applicability-v1")
            } else {
                RULE.into()
            },
            response_json,
            refinement: None,
        })
    }

    pub(super) fn input_hash(context: &EvidenceContext) -> Result<String, CoreError> {
        Ok(crate::hash::sha256_hex(
            &serde_json::to_vec(&(&context.inputs, &context.source_literals))
                .map_err(|e| refused(e.to_string()))?,
        ))
    }

    pub(super) fn capture_refined(
        lens: &str,
        call_id: &str,
        original: &Value,
        artifact: &Value,
        context: &EvidenceContext,
        refinement: super::CriticRefinement,
    ) -> Result<Self, CoreError> {
        let logical = super::critic_refinement::logical_response(
            lens,
            call_id,
            original,
            artifact,
            context,
            &refinement,
        )?;
        let mut record = Self::capture_for(
            super::critic_refinement::KIND,
            lens,
            call_id,
            &logical,
            artifact,
            context,
        )?;
        record.rule = super::critic_refinement::RULE.into();
        record.response_json = original.to_string();
        record.response_hash = super::artifact_hash(original);
        record.refinement = Some(Box::new(refinement));
        Ok(record)
    }

    pub(crate) fn call_ids(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.call_id.as_str()).chain(
            self.refinement
                .iter()
                .flat_map(|record| record.fields.iter().map(|field| field.call_id.as_str())),
        )
    }

    pub(crate) fn require_passing(
        &self,
        lens: &str,
        artifact: &Value,
        context: &EvidenceContext,
    ) -> Result<(), CoreError> {
        self.require_stage_passing("feature_design", lens, artifact, context)
    }

    pub(crate) fn require_task_passing(
        &self,
        lens: &str,
        artifact: &Value,
        context: &EvidenceContext,
    ) -> Result<(), CoreError> {
        self.require_stage_passing("feature_tasks", lens, artifact, context)
    }

    pub(crate) fn require_classification_passing(
        &self,
        lens: &str,
        artifact: &Value,
        context: &EvidenceContext,
    ) -> Result<(), CoreError> {
        self.require_stage_passing("feature_assurance_classification", lens, artifact, context)
    }

    pub(crate) fn require_skill_applicability_passing(
        &self,
        lens: &str,
        artifact: &Value,
        context: &EvidenceContext,
    ) -> Result<(), CoreError> {
        self.require_stage_passing("feature_skill_applicability", lens, artifact, context)
    }

    pub(crate) fn require_guard_applicability_passing(
        &self,
        lens: &str,
        artifact: &Value,
        context: &EvidenceContext,
    ) -> Result<(), CoreError> {
        self.require_stage_passing("feature_guard_applicability", lens, artifact, context)
    }

    pub(crate) fn require_question_unit_passing(
        &self,
        lens: &str,
        artifact: &Value,
        context: &EvidenceContext,
    ) -> Result<(), CoreError> {
        self.require_stage_passing("feature_question_unit", lens, artifact, context)
    }

    fn require_stage_passing(
        &self,
        kind: &str,
        lens: &str,
        artifact: &Value,
        context: &EvidenceContext,
    ) -> Result<(), CoreError> {
        if self.response_json.len() > LIMIT {
            return Err(refused("the retained response exceeds its byte limit"));
        }
        let original: Value = serde_json::from_str(&self.response_json)
            .map_err(|e| refused(format!("invalid retained JSON: {e}")))?;
        let (recreated, response) = match self.refinement.as_deref() {
            Some(refinement) if kind == super::critic_refinement::KIND => (
                Self::capture_refined(
                    lens,
                    &self.call_id,
                    &original,
                    artifact,
                    context,
                    refinement.clone(),
                )?,
                super::critic_refinement::logical_response(
                    lens,
                    &self.call_id,
                    &original,
                    artifact,
                    context,
                    refinement,
                )?,
            ),
            Some(_) => return Err(refused("refinement does not apply to this stage")),
            None => (
                Self::capture_for(kind, lens, &self.call_id, &original, artifact, context)?,
                original,
            ),
        };
        if &recreated != self {
            return Err(refused(
                "the recorded response or original bindings changed",
            ));
        }
        if response["findings"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|finding| finding["severity"] == "blocking")
        {
            return Err(refused(
                "the retained response still has a blocking finding",
            ));
        }
        if response["findings"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|finding| finding.get("question_for_user").is_some())
        {
            return Err(refused(
                "the retained response still has an unanswered operator question",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    fn context() -> EvidenceContext {
        EvidenceContext {
            source_literals: Vec::new(),
            docs: vec![(
                "artifact".into(),
                "The library adds two integers with checked overflow.".into(),
            )],
            inputs: "The approved operation adds two integers.".into(),
            active_ids: Default::default(),
            in_scope: Default::default(),
            cited: Default::default(),
            failing_checks: vec![],
        }
    }
    fn artifact() -> Value {
        json!({"summary":"The library adds two integers with checked overflow."})
    }
    #[test]
    fn retained_inputs_bind_exact_logical_source_values_without_changing_rendered_text() {
        let mut context = context();
        context
            .source_literals
            .push("Use the \"cargo test\" invocation.".into());
        let response = json!({"lens":"faithfulness","findings":[]});
        let record = FeatureCritic::capture(
            "faithfulness",
            "logical-source-call",
            &response,
            &artifact(),
            &context,
        )
        .unwrap();
        record
            .require_passing("faithfulness", &artifact(), &context)
            .unwrap();
        let rendered = context.inputs.clone();
        context.source_literals[0] = "Use a different invocation.".into();
        assert_eq!(context.inputs, rendered);
        assert!(
            record
                .require_passing("faithfulness", &artifact(), &context)
                .is_err()
        );
    }

    #[test]
    fn task_replay_uses_the_engine_stage_schema_not_the_recorded_schema_hash() {
        let response = json!({"lens":"faithfulness","findings":[]});
        let context = context();
        let artifact = artifact();
        let tasks = FeatureCritic::capture_for(
            "feature_tasks",
            "faithfulness",
            "task-call",
            &response,
            &artifact,
            &context,
        )
        .unwrap();
        tasks
            .require_task_passing("faithfulness", &artifact, &context)
            .unwrap();
        assert!(
            tasks
                .require_passing("faithfulness", &artifact, &context)
                .is_err()
        );
        let generic =
            FeatureCritic::capture("faithfulness", "task-call", &response, &artifact, &context)
                .unwrap();
        assert!(
            generic
                .require_task_passing("faithfulness", &artifact, &context)
                .is_err()
        );
        let mut substituted = tasks;
        substituted.schema_hash = generic.schema_hash;
        assert!(
            substituted
                .require_task_passing("faithfulness", &artifact, &context)
                .is_err()
        );
    }

    #[test]
    fn retained_passes_bind_the_complete_response_candidate_inputs_and_protocol() {
        let response = json!({"lens":"faithfulness","findings":[]});
        let context = context();
        let artifact = artifact();
        let record = FeatureCritic::capture(
            "faithfulness",
            "controlled-call",
            &response,
            &artifact,
            &context,
        )
        .unwrap();
        record
            .require_passing("faithfulness", &artifact, &context)
            .unwrap();
        assert_eq!(record.response_json, response.to_string());
        for field in ["candidate", "inputs", "schema", "rule", "response", "lens"] {
            let mut record = record.clone();
            let mut context = context.clone();
            let mut artifact = artifact.clone();
            match field {
                "candidate" => artifact["summary"] = "Another candidate".into(),
                "inputs" => context.inputs.push_str(" A new policy."),
                "schema" => record.schema_hash = "0".repeat(64),
                "rule" => record.rule = "invented-pass".into(),
                "response" => record.response_hash = "0".repeat(64),
                "lens" => record.lens = "gaps".into(),
                _ => unreachable!(),
            }
            assert!(
                record
                    .require_passing("faithfulness", &artifact, &context)
                    .is_err(),
                "{field}"
            );
        }
    }
    #[test]
    fn valid_negative_responses_are_retained_but_cannot_become_passes() {
        let response = json!({"lens":"faithfulness","findings":[{"severity":"blocking","claim":"The boundary needs repair.","evidence":{"kind":"excerpt","doc":"artifact","excerpt":"The library adds two integers with checked overflow."},"fix":"Clarify the checked overflow boundary."}]});
        let context = context();
        let record = FeatureCritic::capture(
            "faithfulness",
            "controlled-negative",
            &response,
            &artifact(),
            &context,
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&record.response_json).unwrap(),
            response
        );
        let error = record
            .require_passing("faithfulness", &artifact(), &context)
            .unwrap_err();
        assert!(error.to_string().contains("blocking finding"), "{error}");
    }
    #[test]
    fn a_retained_operator_question_cannot_be_hidden_by_a_pass_label() {
        let response = json!({"lens":"gaps","findings":[{
            "severity":"major","claim":"The overflow decision remains open.",
            "evidence":{"kind":"excerpt","doc":"artifact","excerpt":"The library adds two integers with checked overflow."},
            "question_for_user":{"question":"How should overflow be handled?","why":"The choice sets the arithmetic boundary.","options":["Return an error","Reject the operation"],"proposed_default":"Return an error","recommendation_reason":"An error lets the caller handle the boundary."}
        }]});
        let context = context();
        let record = FeatureCritic::capture(
            "gaps",
            "controlled-question",
            &response,
            &artifact(),
            &context,
        )
        .unwrap();
        let error = record
            .require_passing("gaps", &artifact(), &context)
            .unwrap_err();
        assert!(error.to_string().contains("operator question"), "{error}");
    }
    #[test]
    fn rehashing_a_response_cannot_admit_an_invented_source_quote() {
        let context = context();
        let mut record = FeatureCritic::capture(
            "faithfulness",
            "controlled-call",
            &json!({"lens":"faithfulness","findings":[]}),
            &artifact(),
            &context,
        )
        .unwrap();
        let response = json!({"lens":"faithfulness","findings":[{"severity":"minor","claim":"A source says otherwise.","evidence":{"kind":"excerpt","doc":"artifact","excerpt":"An invented policy that is absent from this unit."},"fix":"Choose another policy."}]});
        record.response_json = response.to_string();
        record.response_hash = super::super::artifact_hash(&response);
        let error = record
            .require_passing("faithfulness", &artifact(), &context)
            .unwrap_err();
        assert!(error.to_string().contains("admissible evidence"), "{error}");
    }
}
