//! Independent field meaning, not a reviewer severity or execution permission.
use super::*;
mod guard_view;
#[cfg(test)]
mod guard_view_tests;
mod prose;
mod scope_compare;
mod stage;
mod support;
use qboot_model::{CallLimits, Issue, SemanticValidator};
use serde_json::Value;
pub use stage::Stage;
use std::sync::OnceLock;
pub use support::EvidenceSupportRecord;

pub const ROLE: &str = "assurance-skill-meaning-reviewer";
pub const SCHEMA: &str = "feature_applicability_meaning";
pub const FIELDS: &[&str] = &["/applicability", "/clauses", "/reason", "/citations"];
const RULE: &str = "applicability-meaning-v1";
pub const EVIDENCE_ROLE: &str = "assurance-guard-evidence-reviewer";
pub const EVIDENCE_SCHEMA: &str = "feature_guard_evidence_support";
pub type SourceEvidence<'a> = Box<dyn Fn(&Value) -> Result<Vec<Value>, String> + Send + Sync + 'a>;
pub struct Config<'a> {
    pub stage: Stage,
    /// Guard-only full source rendering, chosen by the engine; never deserialized.
    pub input_view: Option<String>,
    /// Fixed additional Guard scope actor, never chosen by saved data.
    pub scope_prompt: Option<Prompt>,
    /// Guard-only independent support actor, never chosen by saved data.
    pub evidence_prompt: Option<Prompt>,
    /// Engine-derived original evidence, separate from the raw model response.
    pub source_evidence: Option<SourceEvidence<'a>>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    #[cfg_attr(
        feature = "ts",
        ts(
            type = "Array<{ path: string; sha256: string; basis: 'approved' | 'observed'; quote: string }>"
        )
    )]
    pub source_evidence: Option<Vec<Value>>,
    /// Engine comparison only; response_json remains the actual scope assessment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub derived_ruling: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub evidence_review: Option<EvidenceSupportRecord>,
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
        if self.config.stage == Stage::Guard
            && let Some(text) = value["explanation"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
            && let Some(message) = prose::issue(text)
        {
            result.push(Issue::new("/explanation", message));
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
        evidence_review: Option<&EvidenceSupportRecord>,
    ) -> Result<Self, CoreError> {
        if call.is_empty()
            || call.len() > 160
            || !config.stage.fields().contains(&field)
            || schemas()?
                .validate(config.stage.schema_for(field), response)
                .is_none_or(|v| !v.is_empty())
            || !(Admission { field, config }).validate(response).is_empty()
        {
            return Err(refused("invalid field, source evidence or actual call"));
        }
        let selected = artifact
            .pointer(field)
            .ok_or_else(|| refused("candidate field missing"))?;
        let primary_ruling = primary_ruling(config.stage, field, artifact, response)?;
        match (config.stage, primary_ruling.as_str(), evidence_review) {
            (Stage::Skill, _, None) | (Stage::Guard, "uncertain", None) => {}
            (Stage::Guard, "supported" | "unsupported", Some(record)) => {
                record.require_admitted(
                    support::Subject {
                        field,
                        primary_call: call,
                        primary: response,
                        artifact,
                        inputs,
                    },
                    config,
                )?;
            }
            _ => return Err(refused("mandatory independent evidence support differs")),
        }
        Ok(Self {
            field: field.into(),
            call_id: call.into(),
            artifact_hash: artifact_hash(artifact),
            candidate_json: artifact.to_string(),
            field_hash: artifact_hash(selected),
            inputs_hash: artifact_hash(&Value::String(inputs.into())),
            schema_hash: artifact_hash(
                schemas()?
                    .bundled(config.stage.schema_for(field))
                    .ok_or_else(|| refused("schema absent"))?,
            ),
            response_hash: artifact_hash(response),
            response_json: response.to_string(),
            source_evidence: config
                .source_evidence
                .as_ref()
                .map(|resolve| resolve(response))
                .transpose()
                .map_err(refused)?,
            derived_ruling: if config.stage == Stage::Guard && field == "/applicability" {
                Some(
                    scope_compare::compare(
                        selected
                            .as_str()
                            .ok_or_else(|| refused("proposed applicability is not an enum"))?,
                        response["assessed_scope"]
                            .as_str()
                            .ok_or_else(|| refused("actual scope assessment is missing"))?,
                    )
                    .map_err(refused)?
                    .into(),
                )
            } else {
                None
            },
            rule: config.stage.rule().into(),
            evidence_review: evidence_review.cloned(),
        })
    }
    pub fn ruling(&self) -> Result<String, CoreError> {
        if let Some(support) = &self.evidence_review
            && !support.supported()?
        {
            return Ok("uncertain".into());
        }
        if let Some(ruling) = &self.derived_ruling {
            return Ok(ruling.clone());
        }
        self.response()?["ruling"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| refused("meaning ruling is missing"))
    }
    pub fn explanation(&self) -> Result<String, CoreError> {
        let value = if let Some(support) = &self.evidence_review
            && !support.supported()?
        {
            support.response()?
        } else {
            self.response()?
        };
        Ok(value["explanation"]
            .as_str()
            .unwrap_or("Meaning not established.")
            .into())
    }
    pub(crate) fn call_ids(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.call_id.as_str())
            .chain(self.evidence_review.iter().map(|r| r.call_id.as_str()))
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
        if &Self::capture(
            field,
            &self.call_id,
            &response,
            &candidate,
            inputs,
            config,
            self.evidence_review.as_ref(),
        )? != self
        {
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
        if &Self::capture(
            field,
            &self.call_id,
            &value,
            artifact,
            inputs,
            config,
            self.evidence_review.as_ref(),
        )? != self
            || self.ruling()? != "supported"
        {
            return Err(refused(
                "retained assessment is not a complete supported check",
            ));
        }
        Ok(())
    }
}
fn primary_ruling(
    stage: Stage,
    field: &str,
    artifact: &Value,
    response: &Value,
) -> Result<String, CoreError> {
    if stage == Stage::Guard && field == "/applicability" {
        scope_compare::compare(
            artifact
                .pointer(field)
                .and_then(Value::as_str)
                .ok_or_else(|| refused("proposed enum missing"))?,
            response["assessed_scope"]
                .as_str()
                .ok_or_else(|| refused("scope assessment missing"))?,
        )
        .map(str::to_owned)
        .map_err(refused)
    } else {
        response["ruling"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| refused("primary ruling missing"))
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
    if spec.kind != config.stage.kind()
        || config.prompt.role != config.stage.role()
        || config.prompt.schema.as_deref() != Some(config.stage.schema())
    {
        return Err(refused("this stage is not enabled for legacy artifacts"));
    }
    match (config.stage, config.scope_prompt.as_ref()) {
        (Stage::Skill, None) => {}
        (Stage::Guard, Some(prompt))
            if prompt.role == config.stage.role_for("/applicability")
                && prompt.schema.as_deref() == Some(config.stage.schema_for("/applicability")) => {}
        _ => return Err(refused("fixed scope assessment protocol differs")),
    }
    match (config.stage, config.evidence_prompt.as_ref()) {
        (Stage::Skill, None) => {}
        (Stage::Guard, Some(prompt))
            if prompt.role == EVIDENCE_ROLE
                && prompt.schema.as_deref() == Some(EVIDENCE_SCHEMA) => {}
        _ => return Err(refused("fixed independent evidence actor differs")),
    }
    let inputs = match (
        config.stage,
        config.input_view.as_deref(),
        config.source_evidence.is_some(),
    ) {
        (Stage::Skill, None, false) => spec.inputs.as_str(),
        (Stage::Guard, Some(inputs), true) => inputs,
        _ => return Err(refused("fixed stage and source-view protocol differ")),
    };
    let mut records = Vec::new();
    for field in config.stage.fields() {
        crate::execution::require_current(ledger, &spec.project.root)?;
        let mut prompt = if config.stage == Stage::Guard && *field == "/applicability" {
            config
                .scope_prompt
                .as_ref()
                .ok_or_else(|| refused("scope prompt missing"))?
                .clone()
        } else {
            config.prompt.clone()
        };
        let criterion = config.stage.criterion(field)?;
        if config.stage == Stage::Guard {
            prompt.system.push_str("\nsource_refs is an array of distinct integer @source IDs, one block per ID; never ranges or metadata lengths. Frame text rule is local; preserve other slots.");
            if *field == "/applicability" {
                prompt.system.push_str(&format!("\n{criterion} Use every original source and the whole task. Return assessed_scope, never a supported/unsupported verdict; the engine compares actual scope with the proposed value. Explain in one complete plain-English sentence under 180 characters without clipping. No coverage, promotion, approval or execution authority."));
            } else {
                prompt.system.push_str(&format!("\nAssess only {field}. {criterion} Judge selected_value in the complete candidate using all original sources, not style or reviewer severity. Supported means that value is justified by those sources; unsupported needs exact evidence of its defect. Unestablished support means uncertain: stop, never guess policy or owner answers. Use one complete plain-English sentence under 180 characters; never clip words, paths or claims. No coverage, promotion, approval or execution authority."));
            }
        } else {
            prompt.system.push_str(&format!("\nAssess only {field}. {criterion} Use every original source and the complete candidate. Independently check meaning, not style or reviewer severity. Supported requires source support for this field. Unsupported requires exact source evidence of the defect. Uncertain means support cannot be established: stop, never guess policy or an owner answer. Give a brief plain-English explanation as one complete sentence under 180 characters; never clip a word, path or claim to fit. Your verdict grants no coverage, promotion, approval or execution."));
        }
        let params = Params {
            values: vec![
                ("layer", spec.scope.clone()),
                (
                    "story_id",
                    spec.scope
                        .strip_prefix(config.stage.scope_prefix())
                        .and_then(|s| s.split('/').next())
                        .unwrap_or("")
                        .into(),
                ),
                ("lens", (*field).into()),
                (
                    "artifact_kind",
                    if config.stage == Stage::Guard {
                        "the shown value"
                    } else {
                        "one applicability field"
                    }
                    .into(),
                ),
            ],
        }
        .with_project(spec.project);
        let slots = ReviewSlots {
            inputs: inputs.into(),
            artifact: if config.stage == Stage::Guard {
                guard_view::render(artifact, field)
                    .map_err(refused)?
                    .to_string()
            } else {
                artifact.to_string()
            },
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
                    role: config.stage.role_for(field).into(),
                    system: assembled.system,
                    user: assembled.user,
                    schema: Some(config.stage.schema_for(field).into()),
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
        let evidence_review = if config.stage == Stage::Guard
            && primary_ruling(config.stage, field, artifact, &result.value)? != "uncertain"
        {
            Some(
                support::run(
                    client,
                    spec,
                    ledger,
                    config,
                    support::Subject {
                        field,
                        primary_call: &result.call_id.0,
                        primary: &result.value,
                        artifact,
                        inputs,
                    },
                    events,
                    cancel.clone(),
                )
                .await?,
            )
        } else {
            None
        };
        let record = Record::capture(
            field,
            &result.call_id.0,
            &result.value,
            artifact,
            inputs,
            config,
            evidence_review.as_ref(),
        )?;
        let uncertain = record.ruling()? == "uncertain";
        records.push(record);
        if uncertain {
            break;
        }
    }
    Ok(records)
}
