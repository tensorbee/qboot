//! One actual invalid critic response and separately logged field corrections.
mod edits;
mod records;
pub(in crate::review) use records::logical_response;

use super::{CoreError, EvidenceContext, FeatureCritic, Params, ReviewSlots};
use crate::{project::Project, prompts::Prompt};
use qboot_model::{
    AttemptBudget, CallLimits, ChatRequest, ChatResult, Client, EventSink, Issue, SchemaView,
    SchemaViewCall, SemanticValidator,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, num::NonZeroU8, sync::OnceLock};
use tokio_util::sync::CancellationToken;

pub(crate) const ROLE: &str = "assurance-critic-corrector";
pub(crate) const SCHEMA: &str = "feature_critic_correction";
pub(super) const KIND: &str = "feature_assurance_classification";
pub(super) const FINDINGS: &str = "feature_assurance_findings";
pub(super) const RULE: &str = "feature-critic-unit-v6/scoped-field-refinement-v3";
const GUIDE: &str = "\nCorrect only the engine-selected invalid field in the shown finding. Preserve candidate, sources, claims, severity and all other fields. Keep evidence kind. Evidence quotes must copy exact candidate/source text or permitted IDs; no analysis. Remove only a conflicting fix; never resolve its question. Recommend an offered option exactly. Return replacement, remove:true, or cannot_correct with a reason. Do not seek a passing verdict. Surface traces use active requirement IDs, never AC labels; fixed schema rules are not owner choices. Missing-ID evidence edits: use only eligible_ids; [] means cannot_correct.";

/// A compound derivation, never a synthesized actual model response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CriticRefinement {
    pub output_limit: u8,
    pub transport_limit: usize,
    pub original_attempts: u8,
    pub original_transport_retries: usize,
    pub logical_response_hash: String,
    pub fields: Vec<CriticFieldCorrection>,
}

/// One actual field call, bound to the prior complete logical response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CriticFieldCorrection {
    pub call_id: String,
    pub role: String,
    pub field_path: String,
    pub prior_response_hash: String,
    pub artifact_hash: String,
    pub inputs_hash: String,
    pub packet_hash: String,
    pub plan_hash: String,
    pub response_hash: String,
    pub schema_hash: String,
    pub response_json: String,
    pub logical_response_hash: String,
    pub attempts: u8,
    pub transport_retries: usize,
}

pub(crate) fn prompt(project: &Project) -> Result<Prompt, CoreError> {
    let mut prompt = Prompt::load(&project.root, ROLE)?;
    if prompt.role != ROLE || prompt.schema.as_deref() != Some(SCHEMA) {
        return Err(CoreError::Refused(
            "critic corrector must retain its stage role and schema".into(),
        ));
    }
    prompt.require_review_inputs();
    prompt.require_review_artifact();
    for slot in &mut prompt.slots {
        slot.priority = 1;
        slot.truncate = None;
    }
    prompt.system.push_str(GUIDE);
    Ok(prompt)
}

fn schemas() -> Result<&'static qboot_model::SchemaStore, CoreError> {
    static SCHEMAS: OnceLock<Result<qboot_model::SchemaStore, String>> = OnceLock::new();
    SCHEMAS
        .get_or_init(|| qboot_model::SchemaStore::builtin().map_err(|e| e.to_string()))
        .as_ref()
        .map_err(|e| CoreError::Refused(e.clone()))
}

fn admission(
    value: &Value,
    lens: &str,
    context: &EvidenceContext,
) -> Result<Vec<Issue>, CoreError> {
    let issues = schemas()?
        .validate(FINDINGS, value)
        .ok_or_else(|| CoreError::Refused("critic schema missing".into()))?;
    if !issues.is_empty() {
        return Ok(issues);
    }
    Ok(super::feature_admission::wrap(
        KIND,
        Box::new(super::LensCheck(lens.into())),
        context,
        super::DOCUMENT_EVIDENCE,
        None,
    )
    .validate(value))
}

fn packet(
    lens: &str,
    artifact: &Value,
    response: &Value,
    plan: &edits::Plan,
) -> Result<Value, CoreError> {
    Ok(json!({"lens":lens,"candidate":artifact,"selected_field":plan.model_field_view(response)?}))
}

fn eligible_ids(context: &EvidenceContext) -> Vec<Value> {
    context
        .in_scope
        .intersection(&context.active_ids)
        .filter(|id| !context.cited.contains(*id))
        .cloned()
        .map(Value::String)
        .collect()
}
fn initial_schema_view(context: &EvidenceContext) -> Option<SchemaView> {
    (eligible_ids(context).is_empty() && context.failing_checks.is_empty())
        .then_some(SchemaView::ClassificationLiteral)
}

// Expose existing evidence constraints; this adds no correction authority.
fn constrained_packet(
    lens: &str,
    artifact: &Value,
    response: &Value,
    plan: &edits::Plan,
    context: &EvidenceContext,
) -> Result<Value, CoreError> {
    let mut body = packet(lens, artifact, response, plan)?;
    if !plan.path()?.ends_with("/evidence")
        || body
            .pointer("/selected_field/finding/evidence/kind")
            .and_then(Value::as_str)
            != Some("missing_id")
    {
        return Ok(body);
    }
    let eligible = eligible_ids(context);
    let field = body
        .get_mut("selected_field")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| CoreError::Refused("corrector field namespace is not an object".into()))?;
    if field.contains_key("eligible_ids") {
        return Err(CoreError::Refused(
            "corrector eligible-ID namespace is already occupied".into(),
        ));
    }
    field.insert("eligible_ids".into(), Value::Array(eligible));
    Ok(body)
}

fn packet_hash(
    lens: &str,
    artifact: &Value,
    response: &Value,
    plan: &edits::Plan,
    context: &EvidenceContext,
) -> Result<String, CoreError> {
    Ok(super::artifact_hash(
        &json!({"original_inputs":context.inputs,"source_literals":context.source_literals,
        "packet":constrained_packet(lens,artifact,response,plan,context)?}),
    ))
}

fn model_error(error: qboot_model::ModelError) -> CoreError {
    CoreError::Model(error.to_string(), error.code())
}
fn unreviewed(message: impl Into<String>) -> CoreError {
    CoreError::Model(message.into(), "model.semantic_invalid")
}

struct LensIdentity<'a>(&'a str);
impl SemanticValidator<Value> for LensIdentity<'_> {
    fn validate(&self, value: &Value) -> Vec<Issue> {
        if value["lens"].as_str() == Some(self.0) {
            vec![]
        } else {
            vec![Issue::new(
                "/lens",
                format!(
                    "Review the requested {} lens; do not relabel another lens's reasoning.",
                    self.0
                ),
            )]
        }
    }
}

/// Every step must fix its selected failure without opening any new field.
fn apply_checked(
    original: &Value,
    plan: &edits::Plan,
    wire: &Value,
    lens: &str,
    evidence: &EvidenceContext,
) -> Result<Value, CoreError> {
    let before = admission(original, lens, evidence)?;
    let canonical = edits::Plan::build(original, &before)?.first();
    if &canonical != plan {
        return Err(unreviewed(
            "field plan differs from the first current invalid field",
        ));
    }
    let logical = plan.apply_field(original, wire)?;
    if schemas()?
        .validate(FINDINGS, &logical)
        .is_none_or(|issues| !issues.is_empty())
    {
        return Err(unreviewed(
            "field correction violates the complete original schema",
        ));
    }
    let after = admission(&logical, lens, evidence)?;
    let selected = plan.path()?;
    for issue in after {
        if issue.path == selected || !before.iter().any(|old| old.path == issue.path) {
            return Err(unreviewed(format!(
                "Correction must resolve its field and preserve all other valid fields: {}",
                issue.line()
            )));
        }
    }
    Ok(logical)
}

struct CorrectionCheck<'a> {
    original: &'a Value,
    plan: &'a edits::Plan,
    lens: &'a str,
    evidence: &'a EvidenceContext,
}
impl SemanticValidator<Value> for CorrectionCheck<'_> {
    fn validate(&self, value: &Value) -> Vec<Issue> {
        if let Some(reason) = value.get("cannot_correct").and_then(Value::as_str) {
            return if reason.trim().is_empty() {
                vec![Issue::new(
                    "/cannot_correct",
                    "Explain why the unchanged claim cannot be supported.",
                )]
            } else {
                vec![]
            };
        }
        match apply_checked(self.original, self.plan, value, self.lens, self.evidence) {
            Ok(_) => vec![],
            Err(error) => vec![Issue::new("/replacement", error.to_string())],
        }
    }
}

pub(super) struct Admitted {
    pub logical_response: Value,
    pub call_id: String,
    pub record: FeatureCritic,
}
pub(super) struct Unit<'a> {
    pub project: &'a Project,
    pub scope: &'a str,
    pub metadata: &'a BTreeMap<String, String>,
    pub frozen: &'a Option<crate::execution::StageInputs>,
    pub inputs: &'a str,
    pub artifact: &'a Value,
    pub evidence: &'a EvidenceContext,
    pub lens: &'a str,
    pub input_limit: Option<u32>,
}
impl Unit<'_> {
    fn fresh(&self) -> Result<(), CoreError> {
        crate::execution::publication::require_metadata(&self.project.root, self.metadata)?;
        if self
            .frozen
            .as_ref()
            .is_none_or(|inputs| !inputs.matches_fresh(&self.project.root))
        {
            return Err(CoreError::Refused(
                "critic refinement sources changed or lack their original witness".into(),
            ));
        }
        Ok(())
    }
    pub(super) async fn run(
        &self,
        client: &Client,
        request: ChatRequest,
        events: &EventSink,
        cancel: CancellationToken,
    ) -> Result<Admitted, CoreError> {
        self.fresh()?;
        if request.role != "assurance-classification-reviewer"
            || request.schema.as_deref() != Some(FINDINGS)
            || self.inputs != self.evidence.inputs
            || !request.user.contains(self.inputs)
            || !request.user.contains(&self.artifact.to_string())
        {
            return Err(CoreError::Refused(
                "classification critic lost its complete stage request".into(),
            ));
        }
        let limits = CallLimits {
            scope: Some(self.scope),
            input_tokens: Some(self.input_limit.unwrap_or(6000).min(6000)),
        };
        let budget = client.attempt_budget();
        let original = client
            .chat_json_with_schema_view::<Value>(
                request,
                &LensIdentity(self.lens),
                events,
                cancel.clone(),
                SchemaViewCall {
                    limits,
                    attempt_budget: budget,
                    view: initial_schema_view(self.evidence),
                },
            )
            .await
            .map_err(model_error)?;
        self.fresh()?;
        let issues = admission(&original.value, self.lens, self.evidence)?;
        if issues.is_empty() {
            let record = FeatureCritic::capture_for(
                KIND,
                self.lens,
                &original.call_id.0,
                &original.value,
                self.artifact,
                self.evidence,
            )?;
            return Ok(Admitted {
                logical_response: original.value,
                call_id: original.call_id.0,
                record,
            });
        }
        let mut used_outputs = original.attempts;
        let mut used_transport = original.transport_retries;
        let mut logical = original.value.clone();
        let mut fields = Vec::new();
        while !admission(&logical, self.lens, self.evidence)?.is_empty() {
            let remaining = remaining_budget(budget, used_outputs, used_transport)?;
            let plan =
                edits::Plan::build(&logical, &admission(&logical, self.lens, self.evidence)?)
                    .map_err(|error| unreviewed(error.to_string()))?
                    .first();
            let corrector = prompt(self.project)?;
            let params = Params {
                values: vec![
                    ("layer", self.scope.into()),
                    ("lens", self.lens.into()),
                    (
                        "artifact_kind",
                        "invalid classification critic fields".into(),
                    ),
                    (
                        "story_id",
                        self.artifact["story_id"].as_str().unwrap_or("").into(),
                    ),
                ],
            }
            .with_project(self.project);
            let correction_packet =
                constrained_packet(self.lens, self.artifact, &logical, &plan, self.evidence)?;
            let view = correction_packet["selected_field"]
                .get("eligible_ids")
                .and_then(Value::as_array)
                .filter(|ids| ids.is_empty())
                .map(|_| SchemaView::CriticRefusal);
            let slots = ReviewSlots {
                inputs: self.inputs.into(),
                artifact: correction_packet.to_string(),
                ..Default::default()
            };
            let assembled = crate::context::assemble(
                self.project,
                &corrector,
                &params,
                Some(&slots),
                client.config().prompt_budget(corrector.max_tokens),
            )?;
            crate::context::require_inputs(
                self.project,
                self.metadata,
                &assembled.metadata_inputs,
            )?;
            self.fresh()?;
            let patch = client
                .chat_json_with_schema_view::<Value>(
                    ChatRequest {
                        role: ROLE.into(),
                        system: assembled.system,
                        user: assembled.user,
                        schema: Some(SCHEMA.into()),
                        temperature: corrector.temperature,
                        max_tokens: corrector.max_tokens,
                    },
                    &CorrectionCheck {
                        original: &logical,
                        plan: &plan,
                        lens: self.lens,
                        evidence: self.evidence,
                    },
                    events,
                    cancel.clone(),
                    SchemaViewCall {
                        limits,
                        attempt_budget: remaining,
                        view,
                    },
                )
                .await
                .map_err(model_error)?;
            self.fresh()?;
            if let Some(reason) = patch.value.get("cannot_correct").and_then(Value::as_str) {
                return Err(unreviewed(format!(
                    "critic could not supply an admissible correction: {reason}"
                )));
            }
            let after = apply_checked(&logical, &plan, &patch.value, self.lens, self.evidence)?;
            fields.push(self.record_field(&logical, &patch, &plan, &after)?);
            used_outputs = used_outputs
                .checked_add(patch.attempts)
                .ok_or_else(|| unreviewed("output accounting overflow"))?;
            used_transport = used_transport
                .checked_add(patch.transport_retries)
                .ok_or_else(|| unreviewed("transport accounting overflow"))?;
            logical = after;
        }
        let refinement = CriticRefinement {
            output_limit: budget.output_attempts.get(),
            transport_limit: budget.transport_retries,
            original_attempts: original.attempts,
            original_transport_retries: original.transport_retries,
            logical_response_hash: super::artifact_hash(&logical),
            fields,
        };
        let record = FeatureCritic::capture_refined(
            self.lens,
            &original.call_id.0,
            &original.value,
            self.artifact,
            self.evidence,
            refinement,
        )?;
        Ok(Admitted {
            logical_response: logical,
            call_id: original.call_id.0,
            record,
        })
    }

    fn record_field(
        &self,
        original: &Value,
        patch: &ChatResult<Value>,
        plan: &edits::Plan,
        logical: &Value,
    ) -> Result<CriticFieldCorrection, CoreError> {
        Ok(CriticFieldCorrection {
            call_id: patch.call_id.0.clone(),
            role: ROLE.into(),
            field_path: plan.path()?.into(),
            prior_response_hash: super::artifact_hash(original),
            artifact_hash: super::artifact_hash(self.artifact),
            inputs_hash: FeatureCritic::input_hash(self.evidence)?,
            packet_hash: packet_hash(self.lens, self.artifact, original, plan, self.evidence)?,
            plan_hash: super::artifact_hash(
                &serde_json::to_value(plan).map_err(|e| CoreError::Refused(e.to_string()))?,
            ),
            response_hash: super::artifact_hash(&patch.value),
            schema_hash: super::artifact_hash(
                schemas()?
                    .bundled(SCHEMA)
                    .ok_or_else(|| CoreError::Refused("critic correction schema missing".into()))?,
            ),
            response_json: patch.value.to_string(),
            logical_response_hash: super::artifact_hash(logical),
            attempts: patch.attempts,
            transport_retries: patch.transport_retries,
        })
    }
}

fn remaining_budget(
    budget: AttemptBudget,
    used_outputs: u8,
    used_transport: usize,
) -> Result<AttemptBudget, CoreError> {
    Ok(AttemptBudget {
        output_attempts: budget
            .output_attempts
            .get()
            .checked_sub(used_outputs)
            .and_then(NonZeroU8::new)
            .ok_or_else(|| {
                unreviewed("critic evidence remains invalid after its output-attempt limit")
            })?,
        transport_retries: budget
            .transport_retries
            .checked_sub(used_transport)
            .ok_or_else(|| unreviewed("critic transport-attempt accounting is invalid"))?,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod packet_budget;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod constraint_controls;
