//! Independent field meaning, not a reviewer severity or execution permission.
use super::*;
use qboot_model::{CallLimits, Issue, SemanticValidator};
use serde_json::Value;
use std::sync::OnceLock;

pub const ROLE: &str = "assurance-skill-meaning-reviewer";
pub const SCHEMA: &str = "feature_applicability_meaning";
pub const FIELDS: &[&str] = &["/applicability", "/clauses", "/reason", "/citations"];
const RULE: &str = "applicability-meaning-v1";
pub struct Config<'a> {
    pub prompt: Prompt,
    pub check: Check<'a>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(rename = "ApplicabilityMeaningRecord"))]
pub struct Record {
    pub field: String,
    pub call_id: String,
    pub artifact_hash: String,
    /// Engine-held candidate snapshot, never presented as a model response.
    pub candidate_json: String,
    pub field_hash: String,
    pub inputs_hash: String,
    pub schema_hash: String,
    pub response_hash: String,
    pub response_json: String,
    pub rule: String,
}
fn refused(s: impl Into<String>) -> CoreError {
    CoreError::Refused(format!("applicability meaning: {}", s.into()))
}
fn schemas() -> Result<&'static qboot_model::SchemaStore, CoreError> {
    static STORE: OnceLock<Result<qboot_model::SchemaStore, String>> = OnceLock::new();
    STORE
        .get_or_init(|| qboot_model::SchemaStore::builtin().map_err(|e| e.to_string()))
        .as_ref()
        .map_err(refused)
}
struct Admission<'cfg, 'a> {
    field: &'cfg str,
    config: &'cfg Config<'a>,
}
impl SemanticValidator<Value> for Admission<'_, '_> {
    fn validate(&self, value: &Value) -> Vec<Issue> {
        let mut result: Vec<_> = (self.config.check)(value)
            .into_iter()
            .map(|i| Issue::new(i.path, i.message))
            .collect();
        if value["field"].as_str() != Some(self.field) {
            result.push(Issue::new(
                "/field",
                "Retain the one exact field requested by the engine.",
            ));
        }
        if value["explanation"]
            .as_str()
            .is_none_or(|s| s.trim().is_empty())
        {
            result.push(Issue::new(
                "/explanation",
                "Explain the source-based meaning verdict.",
            ));
        }
        result
    }
}
impl Record {
    fn capture(
        field: &str,
        call: &str,
        response: &Value,
        artifact: &Value,
        inputs: &str,
        config: &Config<'_>,
    ) -> Result<Self, CoreError> {
        if call.is_empty()
            || call.len() > 160
            || !FIELDS.contains(&field)
            || schemas()?
                .validate(SCHEMA, response)
                .is_none_or(|v| !v.is_empty())
            || !(Admission { field, config }).validate(response).is_empty()
        {
            return Err(refused("invalid field, source evidence or actual call"));
        }
        let selected = artifact
            .pointer(field)
            .ok_or_else(|| refused("candidate field missing"))?;
        Ok(Self {
            field: field.into(),
            call_id: call.into(),
            artifact_hash: artifact_hash(artifact),
            candidate_json: artifact.to_string(),
            field_hash: artifact_hash(selected),
            inputs_hash: artifact_hash(&Value::String(inputs.into())),
            schema_hash: artifact_hash(
                schemas()?
                    .bundled(SCHEMA)
                    .ok_or_else(|| refused("schema absent"))?,
            ),
            response_hash: artifact_hash(response),
            response_json: response.to_string(),
            rule: RULE.into(),
        })
    }
    pub fn response(&self) -> Result<Value, CoreError> {
        serde_json::from_str(&self.response_json).map_err(|_| refused("invalid retained JSON"))
    }
    pub fn require_admitted(
        &self,
        field: &str,
        inputs: &str,
        config: &Config<'_>,
    ) -> Result<Value, CoreError> {
        let candidate: Value = serde_json::from_str(&self.candidate_json)
            .map_err(|_| refused("invalid original candidate snapshot"))?;
        let response = self.response()?;
        if &Self::capture(field, &self.call_id, &response, &candidate, inputs, config)? != self {
            return Err(refused(
                "original candidate, response or source bindings changed",
            ));
        }
        Ok(candidate)
    }
    pub fn require_supported(
        &self,
        field: &str,
        artifact: &Value,
        inputs: &str,
        config: &Config<'_>,
    ) -> Result<(), CoreError> {
        let value = self.response()?;
        if &Self::capture(field, &self.call_id, &value, artifact, inputs, config)? != self
            || value["ruling"] != "supported"
        {
            return Err(refused(
                "retained assessment is not a complete supported check",
            ));
        }
        Ok(())
    }
}
pub async fn run(
    client: &Client,
    spec: &Spec<'_>,
    ledger: &Ledger,
    config: &Config<'_>,
    artifact: &Value,
    events: &EventSink,
    cancel: CancellationToken,
) -> Result<Vec<Record>, CoreError> {
    if spec.kind != "feature_skill_applicability" {
        return Err(refused("this stage is not enabled for legacy artifacts"));
    }
    let mut records = Vec::new();
    for field in FIELDS {
        crate::execution::require_current(ledger, &spec.project.root)?;
        let mut prompt = config.prompt.clone();
        let criterion = match *field {
            "/applicability" => {
                "Decide whether the selected applicability status itself follows the whole task and actual skill scope. Evaluate that status independently: a defective reason or citation does not make an otherwise matching skill irrelevant. Do not reject this status merely because another field needs repair. An appropriately uncertain candidate status may be faithful when it asks the unresolved owner question; never choose that answer."
            }
            "/clauses" => {
                "Check these selected clauses for relevance, literal completeness and preservation of qualifications, numbers, negation and exceptions. Do not fail an otherwise faithful clause merely because another candidate field has a defect."
            }
            "/reason" => {
                "Check whether this reason follows the original sources and whole task. Reject invented facts, permissions, approvals or changed obligations. The observed skill cannot authorize behaviour forbidden by the approved contract. Check every factual file reference against the original source identity. A damaged or clipped reference is unsupported factual content, not merely a wording preference; cite the exact original source that disproves it."
            }
            "/citations" => {
                "Check citation identity, source version/basis, literal quotations and support for the actual candidate claims. An observed source does not by itself approve a policy change."
            }
            _ => return Err(refused("unknown engine-selected field")),
        };
        prompt.system.push_str(&format!("\nAssess only {field}. {criterion} Use every original source and the complete candidate. Independently check meaning, not style or reviewer severity. Supported requires source support for this field. Unsupported requires exact source evidence of the defect. Uncertain means support cannot be established: stop, never guess policy or an owner answer. Give a brief plain-English explanation as one complete sentence under 180 characters; never clip a word, path or claim to fit. Your verdict grants no coverage, promotion, approval or execution."));
        let params = Params {
            values: vec![
                ("layer", spec.scope.clone()),
                (
                    "story_id",
                    spec.scope
                        .strip_prefix("feature-skill-applicability:")
                        .and_then(|s| s.split('/').next())
                        .unwrap_or("")
                        .into(),
                ),
                ("lens", (*field).into()),
                ("artifact_kind", "one applicability field".into()),
            ],
        }
        .with_project(spec.project);
        let slots = ReviewSlots {
            inputs: spec.inputs.clone(),
            artifact: artifact.to_string(),
            ..Default::default()
        };
        let assembled = crate::context::assemble(
            spec.project,
            &prompt,
            &params,
            Some(&slots),
            client.config().prompt_budget(prompt.max_tokens),
        )?;
        crate::context::require_inputs(
            spec.project,
            &spec.metadata_inputs,
            &assembled.metadata_inputs,
        )?;
        let result = client
            .chat_json_with_limits::<Value>(
                ChatRequest {
                    role: ROLE.into(),
                    system: assembled.system,
                    user: assembled.user,
                    schema: Some(SCHEMA.into()),
                    temperature: prompt.temperature,
                    max_tokens: prompt.max_tokens,
                },
                &Admission { field, config },
                events,
                cancel.clone(),
                CallLimits {
                    scope: Some(&spec.scope),
                    input_tokens: Some(spec.input_limit.unwrap_or(6000).min(6000)),
                },
            )
            .await
            .map_err(|e| CoreError::Model(e.to_string(), e.code()))?;
        crate::execution::require_current(ledger, &spec.project.root)?;
        records.push(Record::capture(
            field,
            &result.call_id.0,
            &result.value,
            artifact,
            &spec.inputs,
            config,
        )?);
        if result.value["ruling"] == "uncertain" {
            break;
        }
    }
    Ok(records)
}
