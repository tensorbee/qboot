//! A reviewed LLD remains a private proposal. No task IDs, approved design,
//! sprint state or execution authority is written here.
use super::*;
use crate::{
    context::{self, Params, ReviewSlots},
    prompts::Prompt,
    review::{self, Critique, End, Ledger, RenderedDoc, ReviewStatus, Spec},
    validators::SemanticIssue,
};
use qboot_model::{ChatRequest, Client};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
mod retained;
mod tasks;
pub use retained::RetainedDraft;
pub use tasks::{
    ApplicabilityPopulation, AssuranceClassificationProposal, GuardApplicabilityInputs,
    GuardApplicabilityProposal, GuardFocusInputs, RetainedClassifications,
    RetainedGuardApplicability, RetainedSkillApplicability, SkillApplicabilityInputs,
    SkillApplicabilityProposal, SurfaceAssuranceInputs,
};
pub use tasks::{
    AssuranceInputs, AssuranceProposal, FeatureTaskProposal, RetainedAssurance, RetainedTasks,
};

const LIMIT: usize = 4 * 1024 * 1024;
const REVIEW_GUIDANCE: &str = "\nReview every proposed section shown in this unit. Whole-design units cover behaviour, interfaces, errors, state/data, boundaries, tests and source citations. A question-only unit covers just its named question; do not require absent draft sections. Source roles matter: an observed implementation or manifest cannot establish an approved contract or owner policy. A requirement mentioning an operation does not by itself approve every detail of its observed signature or behavior. Challenge universal claims such as all inputs, always, total, none and no errors: try a boundary case consistent with the actual approved text. Absence of a stated policy is unknown, not approval of the language default or current implementation. If a claim exceeds approved evidence, quote its exact candidate passage and explain the gap or concrete counter-scenario. Do not invent an opposite source quotation or decide new behavior. Ask a fully framed operator question when product policy is needed. Do not demand changes that are already settled by an exact approved source. Keep explanations below 180 characters where possible; preserve complete sentences and exact excerpts. Unsupported claims that an approved requirement mandates a public signature or policy are blocking correctness defects, not minor wording issues. A universal return/result claim that fails a compatible boundary case is also blocking even when another section acknowledges that case. Check numeric limits, empty/missing values and error paths when applicable. Report these as excerpt-supported gaps; do not fabricate an opposite requirement. A fix must remove the unsupported approval claim, bound the behaviour to what is established, or propose a complete owner question/upstream change for unsettled product policy. Observed code and general conventions cannot supply missing approval. Internal implementation choices may be proposed as choices; never relabel them approved facts. Report genuine defects only.";
const LENSES: &[&str] = &[
    "faithfulness",
    "gaps",
    "interface_consistency",
    "testability",
    "prose",
];

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureProposal {
    pub version: u32,
    pub story: String,
    pub packet: Value,
    pub candidate: Option<Value>,
    pub ledger: Ledger,
    pub blockers: Vec<String>,
}

fn issue(path: impl Into<String>, message: impl Into<String>) -> SemanticIssue {
    SemanticIssue {
        code: "feature_design.invalid".into(),
        path: path.into(),
        message: message.into(),
    }
}
fn array<'a>(v: &'a Value, field: &str) -> &'a [Value] {
    v[field].as_array().map_or(&[], Vec::as_slice)
}
fn text<'a>(v: &'a Value, field: &str) -> &'a str {
    v[field].as_str().unwrap_or_default()
}
fn path(story: &str, run: &str) -> Result<String, CoreError> {
    if !planning::numbered(story, "STORY-")
        || run.is_empty()
        || run.len() > 160
        || !run
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(fail("invalid feature proposal identity"));
    }
    Ok(format!(".qboot/features/{story}/proposals/{run}.json"))
}

fn render_feature(value: &Value) -> Vec<RenderedDoc> {
    vec![RenderedDoc {
        name: "feature LLD proposal".into(),
        head: "# Proposed feature design; not approved".into(),
        sections: value
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, value)| {
                format!(
                    "## {key}\n{}",
                    value
                        .as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| value.to_string())
                )
            })
            .collect(),
    }]
}

fn proposal_blockers(candidate: Option<&Value>, reviewed: bool) -> Vec<String> {
    let mut blockers = vec![
        "Draft only: feature-plan approval and guard applicability/execution are not established."
            .into(),
    ];
    if !reviewed {
        blockers.push("The bounded design review needs attention.".into());
    }
    if let Some(v) = candidate {
        if !array(v, "questions").is_empty() {
            blockers.push(
                "Answer the proposed operator questions through the canonical question workflow."
                    .into(),
            );
        }
        if !array(v, "upstream_changes").is_empty() {
            blockers.push(
                "Review and approve the proposed upstream changes before implementation.".into(),
            );
        }
    }
    blockers
}

impl FeaturePacket<'_, '_> {
    fn review_sources(&self) -> Result<(Prompt, Params, ReviewSlots), CoreError> {
        let owner = self.owner();
        let project = owner.project;
        let params = Params {
            values: vec![
                ("layer", format!("feature-design:{}", owner.id)),
                ("story_id", owner.id.clone()),
                ("project_name", project.name.clone()),
            ],
        }
        .with_project(project);
        let mut author = Prompt::load(&project.root, "feature-designer")?;
        if author.role != "feature-designer" || author.schema.as_deref() != Some("feature_design") {
            return Err(fail(
                "the feature designer must retain its role and output schema",
            ));
        }
        author.require_review_inputs();
        let slots = ReviewSlots {
            inputs: serde_json::to_string_pretty(self.body()).map_err(|e| fail(e.to_string()))?,
            ..Default::default()
        };
        Ok((author, params, slots))
    }

    fn review_ids(&self) -> BTreeSet<String> {
        let owner = self.owner();
        let mut ids: BTreeSet<String> = [
            "requirements",
            "unconfirmed_assumptions",
            "canonical_questions",
        ]
        .iter()
        .flat_map(|field| array(self.body(), field))
        .map(|row| text(row, "id").to_string())
        .collect();
        ids.extend(owner.doc.acceptance.iter().map(|a| a.id.clone()));
        ids.extend(
            owner
                .doc
                .acceptance
                .iter()
                .map(|a| format!("{}/{}", owner.id, a.id)),
        );
        ids
    }

    fn recorded_evidence(
        &self,
        value: &Value,
        ledger: &Ledger,
    ) -> Result<crate::evidence::EvidenceContext, CoreError> {
        let (author, params, slots) = self.review_sources()?;
        let (inputs, versions) =
            context::inputs_observed_with(self.owner().project, &author, &params, Some(&slots))?;
        context::require_inputs(self.owner().project, &ledger.metadata_inputs, &versions)?;
        let mut evidence = review::contextual_evidence(
            &render_feature(value),
            &inputs,
            &self.review_ids(),
            None,
            &ledger.scope,
        );
        review::augment_literal_evidence(&mut evidence, value, Some(self.body()), None);
        Ok(evidence)
    }
    /// Mechanical trace/coverage/provenance checks. Meaning still needs blind review.
    pub fn check_draft(&self, value: &Value) -> Vec<SemanticIssue> {
        let mut issues = match qboot_model::SchemaStore::builtin() {
            Ok(s) => match s.validate("feature_design", value) {
                Some(found) => found
                    .into_iter()
                    .map(|e| issue(e.path, e.message))
                    .collect::<Vec<_>>(),
                None => vec![issue("", "feature-design schema is missing")],
            },
            Err(e) => vec![issue("", e.to_string())],
        };
        if !issues.is_empty() {
            return issues;
        }
        let owner = self.owner();
        if text(value, "story_id") != owner.id {
            issues.push(issue("/story_id", "Use this exact approved story."));
        }
        let acs: BTreeSet<_> = owner.doc.acceptance.iter().map(|a| a.id.as_str()).collect();
        let active: BTreeSet<_> = ["requirements", "unconfirmed_assumptions"]
            .iter()
            .flat_map(|field| array(self.body(), field))
            .map(|r| text(r, "id"))
            .collect();
        for field in ["behaviour", "test_intentions"] {
            let mut covered = BTreeSet::new();
            let mut names = BTreeSet::new();
            for (n, row) in array(value, field).iter().enumerate() {
                for ac in array(row, "covers").iter().filter_map(Value::as_str) {
                    if !acs.contains(ac) {
                        issues.push(issue(
                            format!("/{field}/{n}/covers"),
                            format!("Unknown criterion {ac}."),
                        ));
                    }
                    covered.insert(ac);
                }
                for id in array(row, "traces").iter().filter_map(Value::as_str) {
                    if !active.contains(id) {
                        issues.push(issue(
                            format!("/{field}/{n}/traces"),
                            format!("Unknown or out-of-scope trace {id}."),
                        ));
                    }
                }
                if field == "test_intentions" && !names.insert(text(row, "name")) {
                    issues.push(issue(
                        format!("/{field}/{n}/name"),
                        "Test intention names must be unique.",
                    ));
                }
            }
            for missing in acs.difference(&covered) {
                issues.push(issue(
                    format!("/{field}"),
                    format!("Cover the exact criterion {missing}."),
                ));
            }
        }
        for (n, citation) in array(value, "citations").iter().enumerate() {
            let valid =
                self.citation_source(text(citation, "path"))
                    .is_some_and(|(source, basis)| {
                        let quote = text(citation, "quote");
                        !quote.trim().is_empty()
                            && source.contains(quote)
                            && text(citation, "sha256")
                                == crate::hash::sha256_hex(source.as_bytes())
                            && text(citation, "basis") == basis
                    });
            if !valid {
                issues.push(issue(format!("/citations/{n}"), "Cite an exact visible source version, literal excerpt and its approved/observed status."));
            }
        }
        for (n, change) in array(value, "upstream_changes").iter().enumerate() {
            let p = text(change, "path");
            if confined::validate_relative_path(p).is_err()
                || !(p == "docs/vision.md"
                    || p == "docs/architecture.md"
                    || p == "docs/glossary.md"
                    || p.starts_with("docs/contracts/")
                    || p.starts_with("docs/adr/"))
            {
                issues.push(issue(
                    format!("/upstream_changes/{n}/path"),
                    "Propose changes only to canonical vision, architecture or contract documents.",
                ));
            }
        }
        issues.extend(crate::operator_question::check_array(value, "questions"));
        issues
    }

    /// Prepare a source-bound review loop. This data grants no proposal-writing
    /// or implementation authority; the Engine owns publication.
    pub fn review_spec<'a>(&'a self, client: &Client, run: String) -> Result<Spec<'a>, CoreError> {
        self.require_current()?;
        let owner = self.owner();
        let project = owner.project;
        let scope = format!("feature-design:{}", owner.id);
        let artifact = path(&owner.id, &run)?;
        let (author, params, slots) = self.review_sources()?;
        let budget = client.config().prompt_budget(author.max_tokens);
        let asm = context::assemble(project, &author, &params, Some(&slots), budget)?;
        let mut metadata = self.metadata_inputs().clone();
        context::merge_inputs(&mut metadata, asm.metadata_inputs)?;
        let (inputs, input_versions) =
            context::inputs_observed_with(project, &author, &params, Some(&slots))?;
        context::merge_inputs(&mut metadata, input_versions)?;
        let mut repairer = Prompt::load(&project.root, "repairer")?;
        repairer.require_review_inputs();
        repairer.require_repair_context();
        let mut reviewer = Prompt::load(&project.root, "reviewer")?;
        reviewer.require_review_inputs();
        reviewer.require_review_artifact();
        reviewer.system.push_str(REVIEW_GUIDANCE);
        for prompt in [&repairer, &reviewer] {
            context::merge_inputs(
                &mut metadata,
                context::declared_inputs(project, prompt, &params)?,
            )?;
        }
        let active_ids = self.review_ids();
        self.require_current()?;
        publication::require_metadata(&project.root, &metadata)?;
        Ok(Spec {
            project,
            frozen_inputs: Some(owner.inputs.clone()),
            metadata_inputs: metadata,
            run_id: run,
            kind: "feature_design",
            kind_text: "feature LLD proposal",
            artifact,
            author_role: author.role.clone(),
            scope,
            project_name: project.name.clone(),
            max_attempts: project.config_u32("review", "max_attempts", 4).clamp(2, 6),
            author: ChatRequest {
                role: author.role,
                system: asm.system,
                user: asm.user,
                schema: Some("feature_design".into()),
                temperature: author.temperature,
                max_tokens: author.max_tokens,
            },
            budget,
            repair_budget: client.config().prompt_budget(repairer.max_tokens),
            input_limit: None,
            repair_temperature: repairer.temperature,
            repairer,
            inputs,
            author_admission: None,
            precheck: Box::new(move |v| self.check_draft(v)),
            verify: Box::new(|_| vec![]),
            critique: Some(Critique {
                literal_artifact: None,
                meaning: None,
                question_projector: None,
                literal_inputs: Some(self.body().clone()),
                question_reviewer: None,
                question_review: true,
                lenses: LENSES.iter().map(|s| (*s).into()).collect(),
                temperature: reviewer.temperature,
                budget: client.config().prompt_budget(reviewer.max_tokens),
                reviewer,
                artifact_kind: "feature LLD proposal and its unanswered operator questions".into(),
                evidence_kinds: review::DOCUMENT_EVIDENCE,
                render: Box::new(render_feature),
                active_ids,
                in_scope: None,
            }),
            resume: None,
            resume_by_user: false,
            repair_first: vec![],
            code_evidence: None,
        })
    }

    fn validate_saved_review(
        &self,
        candidate: &Option<Value>,
        ledger: &Ledger,
        reviewed: bool,
    ) -> Result<(), CoreError> {
        let owner = self.owner();
        if ledger.kind != "feature_design"
            || ledger.scope != format!("feature-design:{}", owner.id)
            || ledger.frozen_inputs.as_ref() != Some(&owner.inputs)
            || ledger.artifact != path(&owner.id, &ledger.run_id)?
        {
            return Err(fail("feature review identity or original witnesses differ"));
        }
        for (p, version) in self.metadata_inputs() {
            if ledger.metadata_inputs.get(p) != Some(version) {
                return Err(fail("feature review lost a packet source witness"));
            }
        }
        crate::execution::require_current(ledger, &owner.project.root)?;
        if (reviewed && ledger.status != ReviewStatus::Accepted)
            || (!reviewed && ledger.status != ReviewStatus::NeedsHuman)
        {
            return Err(fail("the review result and ledger status differ"));
        }
        if reviewed
            && candidate
                .as_ref()
                .is_none_or(|v| !self.check_draft(v).is_empty())
        {
            return Err(fail(
                "the accepted candidate no longer passes its input checks",
            ));
        }
        if reviewed
            && ledger.attempts.last().is_none_or(|last| {
                !last.passed
                    || last.failing_checks != 0
                    || candidate
                        .as_ref()
                        .is_none_or(|v| last.artifact_hash != review::artifact_hash(v))
                    || last.lenses != LENSES
                    || review::awaiting_operator_decision(ledger)
            })
        {
            return Err(fail(
                "the accepted candidate lacks its complete mandatory review",
            ));
        }
        if reviewed {
            let value = candidate
                .as_ref()
                .ok_or_else(|| fail("missing accepted candidate"))?;
            let expected: BTreeSet<_> = (0..array(value, "questions").len())
                .map(|n| format!("/questions/{n}"))
                .collect();
            let last = ledger
                .attempts
                .last()
                .ok_or_else(|| fail("missing accepted review"))?;
            let actual: BTreeSet<_> = last
                .question_assessments
                .iter()
                .filter_map(|r| r.question_path.clone())
                .collect();
            if actual != expected
                || last.question_assessments.len() != expected.len()
                || last
                    .question_assessments
                    .iter()
                    .any(|r| r.artifact_hash != review::artifact_hash(value))
            {
                return Err(fail(
                    "accepted feature questions lack their complete version-bound review units",
                ));
            }
            if last.feature_critics.len() != LENSES.len() {
                return Err(fail(
                    "the accepted feature lacks its complete retained critic responses",
                ));
            }
            let context = self.recorded_evidence(value, ledger)?;
            let mut calls = BTreeSet::from([last.call_id.as_str()]);
            for (record, lens) in last.feature_critics.iter().zip(LENSES) {
                if !calls.insert(&record.call_id) {
                    return Err(fail(
                        "a retained critic reuses another unit's call identity",
                    ));
                }
                record.require_passing(lens, value, &context)?;
            }
            for record in &last.question_assessments {
                if !calls.insert(&record.call_id) {
                    return Err(fail(
                        "a question assessment reuses another unit's call identity",
                    ));
                }
                review::question_assessment::require_passing_unit(
                    record,
                    value,
                    &context.inputs,
                    &self.review_ids(),
                    &context.source_literals,
                )?;
            }
        }
        Ok(())
    }

    /// Save one complete reviewed draft without updating canonical design/state.
    pub(crate) fn save_review(&self, end: End) -> Result<(String, String, bool), CoreError> {
        self.require_current()?;
        let (candidate, ledger, reviewed) = match end {
            End::Accepted { value, ledger } => (Some(value), ledger, true),
            End::Escalated { value, ledger } => (value, ledger, false),
        };
        self.validate_saved_review(&candidate, &ledger, reviewed)?;
        let owner = self.owner();
        let blockers = proposal_blockers(candidate.as_ref(), reviewed);
        let proposal = FeatureProposal {
            version: 1,
            story: owner.id.clone(),
            packet: self.body().clone(),
            candidate,
            ledger,
            blockers,
        };
        let bytes = serde_json::to_vec_pretty(&proposal).map_err(|e| fail(e.to_string()))?;
        if bytes.len() > LIMIT {
            return Err(fail("feature proposal exceeds its storage budget"));
        }
        let hash = crate::hash::sha256_hex(&bytes);
        self.require_current()?;
        crate::execution::require_current(&proposal.ledger, &owner.project.root)?;
        confined::write_new(
            &owner.project.root,
            &proposal.ledger.artifact,
            &bytes,
            0o600,
            None,
        )?;
        Ok((proposal.ledger.artifact, hash, reviewed))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_complete_design_review_cannot_publish_unreviewed_questions() {
        let dir = tempfile::tempdir().unwrap();
        qboot_testkit::sprint0::write_project(dir.path()).unwrap();
        let project = Project::load(dir.path()).unwrap();
        let owner = ApprovedStory::resolve(&project, "STORY-001").unwrap();
        let packet = owner.packet(12_000).unwrap();
        let mut value: Value = serde_json::from_str(include_str!(
            "../../../qboot-testkit/fixtures/schemas/feature_design/library.json"
        ))
        .unwrap();
        value["citations"][0]["sha256"] = crate::hash::sha256_hex(owner.doc.text.as_bytes()).into();
        value["questions"] = serde_json::json!([{"question":"Who calls the library?","why":"This determines the caller.","recommendation_reason":"Shared access suits a web service.","proposed_default":"Web service","options":["Web service","Command-line client"]}]);
        assert!(packet.check_draft(&value).is_empty());
        let mut ledger:Ledger=serde_json::from_value(serde_json::json!({
            "runId":"coverage-control","artifact":path("STORY-001","coverage-control").unwrap(),
            "kind":"feature_design","scope":"feature-design:STORY-001","authorRole":"feature-designer",
            "startedAt":"2026-11-07T00:00:00Z","maxAttempts":2,"status":"accepted",
            "attempts":[{"n":1,"role":"feature-designer","callId":"synthetic-design-review","artifactHash":review::artifact_hash(&value),"summary":"controlled complete whole-design review","failingChecks":0,"signature":null,"passed":true,"digest":[],"lenses":LENSES}]
        })).unwrap();
        ledger.frozen_inputs = Some(owner.inputs.clone());
        ledger.metadata_inputs = packet.metadata_inputs().clone();
        let error = packet
            .save_review(End::Accepted { value, ledger })
            .unwrap_err();
        assert!(
            error.to_string().contains(
                "accepted feature questions lack their complete version-bound review units"
            ),
            "whole-design passes cannot replace missing question-unit evidence: {error}"
        );
        assert!(!dir.path().join(".qboot/features").exists());
    }
}
