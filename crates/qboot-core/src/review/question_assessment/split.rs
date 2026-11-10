//! One logical question, two real blind calls. The normalized projection DTO
//! is internal derivation input; response_json always retains actual wire output.
use super::*;
use crate::review::{
    self, AssessedLens, CoreError, Critique, End, EventSink, FeatureCritic, Params, ReviewSlots,
    Spec,
};
use qboot_model::{ChatRequest, Client};
use tokio_util::sync::CancellationToken;

pub const KIND: &str = "feature_question_unit";
pub const SCHEMA: &str = "question_projection";
const SPLIT_RULE: &str = "question-projection-v2/split-question-unit-v1";
const SINGLE_QUESTION_INSTRUCTIONS: &str = "Return question_projection JSON: one check at the exact question pointer, every option once by index. Copy the exact question into primary_axis; never broaden or reinterpret it. primary_answer contains short literal labels from that SAME option (case-insensitive), on that axis only; reuse identical labels for identical answers. For Who questions, labels name only responsible people/groups/roles, not actions, capabilities, interaction or login/viewing conditions. Several actor labels/conjunction alone add no decision. In extra_commitments quote exact option-local text for each additional unsettled permission, mechanism or policy and explain it; settled input context adds no decision. Same primary answer with different extra decisions needs repair. Proposed tradeoffs are not settled owner intent. Give pass/repair/uncertain and a short complete plain-English explanation. Honest negatives/uncertainty are valid; never regrade for pass, choose an owner answer or invent defects.";
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SplitReview {
    pub prose: FeatureCritic,
}
fn normalized(value: &Value) -> Value {
    serde_json::json!({"lens":"prose","findings":[],"question_checks":value["question_checks"]})
}
fn scoped_inputs(inputs: &str, artifact: &Value, path: &str) -> String {
    format!(
        "{inputs}\nEngine review scope: original question {path}; parent candidate SHA256 {}.\n",
        artifact_hash(artifact)
    )
}
struct ProjectionCheck<'a>(&'a Value, &'a str);
impl SemanticValidator<Value> for ProjectionCheck<'_> {
    fn validate(&self, value: &Value) -> Vec<Issue> {
        ScopedCheck(self.0, self.1).validate(&normalized(value))
    }
}
fn projector_schema() -> Result<Value, CoreError> {
    let schemas =
        qboot_model::SchemaStore::builtin().map_err(|e| CoreError::Refused(e.to_string()))?;
    schemas
        .bundled(SCHEMA)
        .cloned()
        .ok_or_else(|| CoreError::Refused("question projection schema missing".into()))
}
fn complete_record(
    value: &Value,
    artifact: &Value,
    inputs: &str,
    call_id: &str,
    path: &str,
    prose: FeatureCritic,
) -> Result<(AssessmentRecord, Vec<FindingRecord>), CoreError> {
    let (mut record, findings) =
        derive_question(&normalized(value), artifact, inputs, call_id, path)
            .map_err(CoreError::Refused)?;
    record.rule = SPLIT_RULE.into();
    record.schema_hash = artifact_hash(&projector_schema()?);
    record.response_json = value.to_string();
    record.response_hash = artifact_hash(value);
    record.split_review = Some(SplitReview { prose });
    Ok((record, findings))
}

pub(in crate::review) async fn run(
    client: &Client,
    spec: &Spec<'_>,
    c: &Critique<'_>,
    artifact: &Value,
    path: &str,
    events: &EventSink,
    cancel: CancellationToken,
) -> Result<AssessedLens, CoreError> {
    let projector = c
        .question_projector
        .as_ref()
        .ok_or_else(|| CoreError::Refused("missing question projector".into()))?;
    let reviewer = c
        .question_reviewer
        .as_ref()
        .ok_or_else(|| CoreError::Refused("missing question prose reviewer".into()))?;
    let question_role = if spec.kind == "feature_skill_applicability" {
        "assurance-skill-question-reviewer"
    } else if spec.kind == "feature_guard_applicability" {
        "assurance-guard-question-reviewer"
    } else {
        "assurance-classification-question-reviewer"
    };
    if projector.role != "assurance-question-projector"
        || projector.schema.as_deref() != Some(SCHEMA)
        || reviewer.role != question_role
        || reviewer.schema.as_deref() != Some("feature_assurance_findings")
    {
        return Err(CoreError::Refused(
            "split question review must retain both stage roles and schemas".into(),
        ));
    }
    let question = artifact
        .pointer(path)
        .cloned()
        .ok_or_else(|| CoreError::Refused("missing original question".into()))?;
    let reserve = question_output_reserve(artifact, path).map_err(CoreError::Refused)?;
    if reserve > projector.max_tokens {
        return Err(CoreError::OverBudget {
            tokens: reserve,
            budget: projector.max_tokens,
            slots: vec![],
        });
    }
    let inputs = scoped_inputs(&spec.inputs, artifact, path);
    let mut author = projector.clone();
    author.require_review_inputs();
    author.require_review_artifact();
    for slot in &mut author.slots {
        slot.priority = 1;
        slot.truncate = None;
    }
    let guide = if matches!(
        spec.kind,
        "feature_guard_applicability" | "feature_assurance_classification"
    ) {
        SINGLE_QUESTION_INSTRUCTIONS.to_string()
    } else {
        INSTRUCTIONS.replace(
            "Return question_assessment JSON for the prose lens.",
            "Return question_projection JSON containing only question_checks.",
        )
    };
    author.system.push_str(&format!("\n{guide}\nOnly original question {path} is in this unit. Return one check covering every option."));
    let params = Params {
        values: vec![
            ("layer", spec.scope.clone()),
            ("project_name", spec.project_name.clone()),
            ("lens", "prose".into()),
            (
                "story_id",
                artifact["story_id"].as_str().unwrap_or("").into(),
            ),
        ],
    }
    .with_project(spec.project);
    let slots = ReviewSlots {
        inputs: inputs.clone(),
        artifact: question.to_string(),
        ..Default::default()
    };
    let budget = client.config().prompt_budget(author.max_tokens);
    let assembled = crate::context::assemble(spec.project, &author, &params, Some(&slots), budget)?;
    let mut metadata = spec.metadata_inputs.clone();
    crate::context::merge_inputs(&mut metadata, assembled.metadata_inputs)?;
    let q = question.clone();
    let name = format!("question:{path}");
    let nested = Spec {
        project: spec.project,
        frozen_inputs: spec.frozen_inputs.clone(),
        metadata_inputs: metadata,
        run_id: review::new_run_id("question-unit"),
        kind: KIND,
        kind_text: "question projection and prose",
        artifact: format!(
            "{}.question-{}",
            spec.artifact,
            path.rsplit('/').next().unwrap_or("invalid")
        ),
        author_role: author.role.clone(),
        scope: spec.scope.clone(),
        project_name: spec.project_name.clone(),
        max_attempts: 1,
        author: ChatRequest {
            role: author.role.clone(),
            system: assembled.system,
            user: assembled.user,
            schema: Some(SCHEMA.into()),
            temperature: author.temperature,
            max_tokens: author.max_tokens,
        },
        budget,
        repair_budget: budget,
        input_limit: spec.input_limit,
        repair_temperature: author.temperature,
        repairer: author,
        inputs: inputs.clone(),
        author_admission: Some(Box::new(ProjectionCheck(artifact, path))),
        precheck: Box::new(move |v| {
            ProjectionCheck(artifact, path)
                .validate(v)
                .into_iter()
                .map(|i| crate::code_loop::issue("question.projection", i.path, i.message))
                .collect()
        }),
        verify: Box::new(|_| vec![]),
        critique: Some(Critique {
            reviewer: reviewer.clone(),
            literal_inputs: c.literal_inputs.clone(),
            literal_artifact: Some(question),
            meaning: None,
            question_projector: None,
            question_reviewer: None,
            question_review: false,
            lenses: vec!["prose".into()],
            temperature: reviewer.temperature,
            budget: client.config().prompt_budget(reviewer.max_tokens),
            artifact_kind:
                "one original operator question; no other candidate fields or projection verdict"
                    .into(),
            evidence_kinds: review::DOCUMENT_EVIDENCE,
            render: Box::new(move |_| {
                vec![review::RenderedDoc {
                    name: name.clone(),
                    head: "# Original operator question".into(),
                    sections: vec![q.to_string()],
                }]
            }),
            active_ids: c.active_ids.clone(),
            in_scope: Some(BTreeSet::new()),
        }),
        resume: None,
        resume_by_user: false,
        repair_first: vec![],
        code_evidence: None,
    };
    // This nested unit has no question enumeration and exactly one attempt.
    // A negative is returned to the outer candidate repair, never repaired here.
    let end = Box::pin(review::run(client, nested, events, cancel, &|_| {})).await?;
    let (projection, ledger) = match end {
        End::Accepted { value, ledger } => (Some(value), ledger),
        End::Escalated { value, ledger } => (value, ledger),
    };
    crate::execution::require_current(&ledger, &spec.project.root)?;
    let last = ledger.attempts.last().ok_or_else(|| {
        CoreError::Model(
            "question unit did not complete".into(),
            "model.semantic_invalid",
        )
    })?;
    if last.lenses != ["prose"] || last.feature_critics.len() != 1 {
        let code = if ledger.stop == Some(review::StopReason::TooLarge) {
            "model.input_budget"
        } else {
            "model.semantic_invalid"
        };
        return Err(CoreError::Model(
            format!("incomplete split question review: {:?}", ledger.notes),
            code,
        ));
    }
    let value =
        projection.ok_or_else(|| CoreError::Refused("missing admitted projection".into()))?;
    let (record, mut findings) = complete_record(
        &value,
        artifact,
        &inputs,
        &last.call_id,
        path,
        last.feature_critics[0].clone(),
    )?;
    findings.extend(last.findings.clone());
    Ok(AssessedLens {
        findings,
        assessment: Some(record),
        feature_critic: None,
    })
}

pub(crate) fn require_passing_unit(
    record: &AssessmentRecord,
    artifact: &Value,
    inputs: &str,
    active_ids: &BTreeSet<String>,
    source_literals: &[String],
) -> Result<(), CoreError> {
    let refused = |s: &str| CoreError::Refused(format!("split question evidence: {s}"));
    let path = record
        .question_path
        .as_deref()
        .ok_or_else(|| refused("missing original pointer"))?;
    let parts = record
        .split_review
        .as_ref()
        .ok_or_else(|| refused("missing independent prose component"))?;
    if record.call_id.is_empty()
        || record.call_id.len() > 160
        || record.call_id == parts.prose.call_id
        || record.response_json.len() > 256 * 1024
    {
        return Err(refused("invalid or reused unit identity"));
    }
    let value: Value = serde_json::from_str(&record.response_json)
        .map_err(|_| refused("invalid raw projection"))?;
    let schemas = qboot_model::SchemaStore::builtin()
        .map_err(|_| refused("projection schema unavailable"))?;
    if schemas
        .validate(SCHEMA, &value)
        .is_none_or(|issues| !issues.is_empty())
        || !ProjectionCheck(artifact, path).validate(&value).is_empty()
    {
        return Err(refused("projection is not complete and anchored"));
    }
    let inputs = scoped_inputs(inputs, artifact, path);
    let (derived, findings) = complete_record(
        &value,
        artifact,
        &inputs,
        &record.call_id,
        path,
        parts.prose.clone(),
    )?;
    if &derived != record || findings.iter().any(|f| f.blocks() || f.asks()) {
        return Err(refused("projection or original bindings do not pass"));
    }
    let question = artifact
        .pointer(path)
        .ok_or_else(|| refused("question no longer exists"))?;
    let docs = vec![review::RenderedDoc {
        name: format!("question:{path}"),
        head: "# Original operator question".into(),
        sections: vec![question.to_string()],
    }];
    let mut evidence = review::evidence_context(&docs, &inputs, active_ids);
    evidence.in_scope.clear();
    evidence.source_literals = source_literals.to_vec();
    review::augment_literal_evidence(&mut evidence, question, None, None);
    parts
        .prose
        .require_question_unit_passing("prose", &value, &evidence)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;
    fn question() -> Value {
        json!({"question":"Who can approve?","why":"Independent review is needed.","options":["Author","Reviewer"],"proposed_default":"Reviewer","recommendation_reason":"This keeps review independent."})
    }
    fn projection(path: &str) -> Value {
        json!({"question_checks":[{"question_path":path,"primary_axis":"Who can approve?","options":[{"index":0,"primary_answer":["Author"],"extra_commitments":[]},{"index":1,"primary_answer":["Reviewer"],"extra_commitments":[]}],"ruling":"pass","explanation":"Only the projector supplies this explanation."}]})
    }
    fn context(artifact: &Value, path: &str) -> crate::evidence::EvidenceContext {
        let q = artifact.pointer(path).unwrap();
        let docs = vec![review::RenderedDoc {
            name: format!("question:{path}"),
            head: "# Original operator question".into(),
            sections: vec![q.to_string()],
        }];
        let mut ctx = review::evidence_context(
            &docs,
            &scoped_inputs("Exact original sources.", artifact, path),
            &BTreeSet::new(),
        );
        ctx.in_scope.clear();
        review::augment_literal_evidence(&mut ctx, q, None, None);
        ctx
    }
    fn record(artifact: &Value, path: &str, suffix: &str) -> AssessmentRecord {
        let value = projection(path);
        let prose = FeatureCritic::capture_for(
            KIND,
            "prose",
            &format!("prose-{suffix}"),
            &json!({"lens":"prose","findings":[]}),
            &value,
            &context(artifact, path),
        )
        .unwrap();
        complete_record(
            &value,
            artifact,
            &scoped_inputs("Exact original sources.", artifact, path),
            &format!("projection-{suffix}"),
            path,
            prose,
        )
        .unwrap()
        .0
    }
    #[test]
    fn identical_question_text_cannot_substitute_a_different_pointers_prose_call() {
        let artifact = json!({"questions":[question(),question()]});
        let first = record(&artifact, "/questions/0", "first");
        let second = record(&artifact, "/questions/1", "second");
        for value in [&first, &second] {
            require_passing_unit(
                value,
                &artifact,
                "Exact original sources.",
                &BTreeSet::new(),
                &[],
            )
            .unwrap();
        }
        assert_ne!(first.inputs_hash, second.inputs_hash);
        let mut replaced = second.clone();
        replaced.split_review = first.split_review.clone();
        // Rehash the projection witness too: the original prose scope must still bind.
        let raw: Value = serde_json::from_str(&replaced.response_json).unwrap();
        replaced.split_review.as_mut().unwrap().prose.artifact_hash = artifact_hash(&raw);
        assert!(
            require_passing_unit(
                &replaced,
                &artifact,
                "Exact original sources.",
                &BTreeSet::new(),
                &[]
            )
            .is_err()
        );
    }
    #[test]
    fn prose_evidence_cannot_quote_unseen_projection_rationale_or_sibling_content() {
        let artifact = json!({"questions":[question(),question()],"other":"Only the sibling contains this exact passage."});
        let path = "/questions/0";
        let projected = projection(path);
        let ctx = context(&artifact, path);
        for text in [
            "Only the projector supplies this explanation.",
            "Only the sibling contains this exact passage.",
        ] {
            let response = json!({"lens":"prose","findings":[{"severity":"blocking","claim":"This passage exceeds the intended scope.","evidence":{"kind":"excerpt","doc":"question:/questions/0","excerpt":text},"fix":"Review only the original question."}]});
            assert!(
                FeatureCritic::capture_for(
                    KIND,
                    "prose",
                    "prose-negative",
                    &response,
                    &projected,
                    &ctx
                )
                .is_err(),
                "{text}"
            );
        }
    }
}
