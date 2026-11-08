//! Complete admitted whole-design responses, including passes. These records
//! preserve review evidence; they confer no design or execution approval.
use crate::{error::CoreError, evidence::EvidenceContext};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::OnceLock;

const RULE: &str = "feature-critic-unit-v1";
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
}

fn refused(message: impl Into<String>) -> CoreError {
    CoreError::Refused(format!("feature critic evidence: {}", message.into()))
}

impl FeatureCritic {
    pub(crate) fn capture(
        lens: &str,
        call_id: &str,
        response: &Value,
        artifact: &Value,
        context: &EvidenceContext,
    ) -> Result<Self, CoreError> {
        static SCHEMAS: OnceLock<Result<qboot_model::SchemaStore, String>> = OnceLock::new();
        let schemas = SCHEMAS
            .get_or_init(|| qboot_model::SchemaStore::builtin().map_err(|e| e.to_string()))
            .as_ref()
            .map_err(refused)?;
        let schema = schemas
            .bundled("review_findings")
            .ok_or_else(|| refused("the review schema is missing"))?;
        if call_id.is_empty()
            || call_id.len() > 160
            || response["lens"].as_str() != Some(lens)
            || schemas
                .validate("review_findings", response)
                .is_none_or(|issues| !issues.is_empty())
        {
            return Err(refused(
                "the response identity, lens or schema does not match its unit",
            ));
        }
        for finding in response["findings"].as_array().into_iter().flatten() {
            let evidence = &finding["evidence"];
            if !super::DOCUMENT_EVIDENCE.contains(&evidence["kind"].as_str().unwrap_or_default())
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
            inputs_hash: crate::hash::sha256_hex(context.inputs.as_bytes()),
            response_hash: super::artifact_hash(response),
            schema_hash: super::artifact_hash(schema),
            rule: RULE.into(),
            response_json,
        })
    }

    pub(crate) fn require_passing(
        &self,
        lens: &str,
        artifact: &Value,
        context: &EvidenceContext,
    ) -> Result<(), CoreError> {
        if self.response_json.len() > LIMIT {
            return Err(refused("the retained response exceeds its byte limit"));
        }
        let response = serde_json::from_str(&self.response_json)
            .map_err(|e| refused(format!("invalid retained JSON: {e}")))?;
        if &Self::capture(lens, &self.call_id, &response, artifact, context)? != self {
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
