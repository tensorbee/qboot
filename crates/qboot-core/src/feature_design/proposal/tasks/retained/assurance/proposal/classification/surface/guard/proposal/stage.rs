//! Five mandatory blind lenses and independent review of each original question.
use super::*;

const GUIDE: &str = "\nPropose relevance of this exact observed guard for the selected planned path and whole task. Copy guard_id and definition_sha256 exactly. Applicable needs relevant active declared requirement traces and no question; not applicable needs neither; uncertain needs one complete owner question with useful options, exact recommendation and reason. Cite original source versions/bases and literal quotes. Write a short complete reason under 180 characters; never clip. A declaration, subject selector or labelled fixture proves no executed enforcement. Never waive required duties or choose policy, owner answers, approval or execution. Free text remains available.";
const REVIEW_GUIDE: &str = "\nReview this guard/path against all original sources and the whole task. Check status, declared traces, support and owner decisions. Fixture meaning/proof is a later gate unless claimed here. Quote exact text, never rebuilt JSON fragments; analysis in claim. Preserve severity; fix or one framed question, never both. Defects only, else findings:[]. Relevance grants no waiver, coverage, promotion or execution.";
const QUESTION_GUIDE: &str = "\nReview lens: prose. Review only this original owner question. Check one decision, plain English, useful distinct options, exact recommended option and specific reason. Preserve meaning, numbers, negation and exceptions. Recommendation is not an answer; free text stays available. Defects only, using exact question/source evidence; no invented facts.";

fn render(value: &Value) -> Vec<RenderedDoc> {
    vec![RenderedDoc {
        name: "guard applicability proposal".into(),
        head: "# Proposed relevance; no coverage or execution authority".into(),
        sections: vec![value.to_string()],
    }]
}

impl GuardApplicabilityInputs<'_, '_, '_, '_, '_, '_, '_, '_> {
    pub(super) fn prompts(&self) -> Result<(Prompt, Prompt, Prompt, Prompt, Prompt), CoreError> {
        let project = self.project();
        let mut author = Prompt::load(&project.root, AUTHOR)?;
        let mut repairer = Prompt::load(&project.root, REPAIRER)?;
        let mut reviewer = Prompt::load(&project.root, REVIEWER)?;
        let mut questions = Prompt::load(&project.root, QUESTIONS)?;
        let mut projector = Prompt::load(&project.root, PROJECTOR)?;
        for (prompt, role, schema) in [
            (&mut author, AUTHOR, SCHEMA),
            (&mut repairer, REPAIRER, SCHEMA),
            (&mut reviewer, REVIEWER, GUARD_FINDINGS),
            (&mut questions, QUESTIONS, FINDINGS),
            (&mut projector, PROJECTOR, "question_projection"),
        ] {
            if prompt.role != role || prompt.schema.as_deref() != Some(schema) {
                return Err(fail(
                    "guard applicability actors must retain their stage roles and schemas",
                ));
            }
            prompt.require_review_inputs();
            if role != AUTHOR {
                prompt.require_review_artifact();
            }
            if role == REPAIRER {
                prompt.require_repair_context();
            }
            mandatory(prompt);
        }
        author.system.push_str(GUIDE);
        repairer.system.push_str(GUIDE);
        reviewer.system.push_str(REVIEW_GUIDE);
        questions.system.push_str(QUESTION_GUIDE);
        Ok((author, repairer, reviewer, questions, projector))
    }
    pub(super) fn meaning_config(
        &self,
    ) -> Result<review::applicability_meaning::Config<'_>, CoreError> {
        let mut prompt = Prompt::load(
            &self.project().root,
            review::applicability_meaning::Stage::Guard.role(),
        )?;
        if prompt.role != review::applicability_meaning::Stage::Guard.role()
            || prompt.schema.as_deref()
                != Some(review::applicability_meaning::Stage::Guard.schema())
        {
            return Err(fail("Meaning review requires its fixed role/schema."));
        }
        prompt.require_review_inputs();
        prompt.require_review_artifact();
        mandatory(&mut prompt);
        let stage = review::applicability_meaning::Stage::Guard;
        let mut scope_prompt =
            Prompt::load(&self.project().root, stage.role_for("/applicability"))?;
        if scope_prompt.role != stage.role_for("/applicability")
            || scope_prompt.schema.as_deref() != Some(stage.schema_for("/applicability"))
        {
            return Err(fail("Scope assessment requires its fixed role/schema."));
        }
        scope_prompt.require_review_inputs();
        scope_prompt.require_review_artifact();
        mandatory(&mut scope_prompt);
        let mut evidence_prompt = Prompt::load(
            &self.project().root,
            review::applicability_meaning::EVIDENCE_ROLE,
        )?;
        if evidence_prompt.role != review::applicability_meaning::EVIDENCE_ROLE
            || evidence_prompt.schema.as_deref()
                != Some(review::applicability_meaning::EVIDENCE_SCHEMA)
        {
            return Err(fail("Evidence support requires its fixed role/schema."));
        }
        evidence_prompt.require_review_inputs();
        evidence_prompt.require_review_artifact();
        mandatory(&mut evidence_prompt);
        Ok(review::applicability_meaning::Config {
            stage: review::applicability_meaning::Stage::Guard,
            input_view: Some(self.review_inputs_for_meaning()?),
            scope_prompt: Some(scope_prompt),
            evidence_prompt: Some(evidence_prompt),
            source_evidence: Some(Box::new(move |value| {
                super::source_view::resolve(&self.model_inputs, value)
            })),
            prompt,
            check: Box::new(move |value| {
                let mut issues = Vec::new();
                match super::source_view::resolve(&self.model_inputs, value) {
                    Ok(rows) => self
                        .assurance()
                        .citations(&rows, "/source_refs", &mut issues),
                    Err(error) => issues.push(issue("/source_refs", error)),
                }
                issues
            }),
        })
    }
    pub(super) fn review_inputs_for_meaning(&self) -> Result<String, CoreError> {
        let (author, _, _, _, _) = self.prompts()?;
        let slots = ReviewSlots {
            inputs: super::source_view::render(&self.model_inputs).map_err(fail)?,
            ..Default::default()
        };
        Ok(context::inputs_observed_with(self.project(), &author, &self.params(), Some(&slots))?.0)
    }
    pub(super) fn params(&self) -> Params {
        Params {
            values: vec![
                ("layer", self.scope()),
                ("story_id", self.story().into()),
                ("artifact_kind", "one guard applicability proposal".into()),
            ],
        }
        .with_project(self.project())
    }
    pub(super) fn metadata(&self) -> Result<BTreeMap<String, String>, CoreError> {
        self.require_current()?;
        let mut metadata = self
            .surface
            .parent
            .proposal()
            .ledger
            .metadata_inputs
            .clone();
        let parent = self.surface.parent;
        let file = confined::inspect(&self.project().root, parent.path(), RECORD_BYTES)?
            .ok_or_else(|| fail("the retained classification disappeared"))?;
        if crate::hash::sha256_hex(&file.bytes) != parent.hash() {
            return Err(fail("the exact retained classification changed"));
        }
        context::merge_inputs(
            &mut metadata,
            BTreeMap::from([(parent.path().into(), publication::metadata_token(&file))]),
        )?;
        let (author, repairer, reviewer, questions, projector) = self.prompts()?;
        let params = self.params();
        let meaning = self.meaning_config()?;
        for prompt in [
            &author,
            &repairer,
            &reviewer,
            &questions,
            &projector,
            &meaning.prompt,
        ] {
            context::merge_inputs(
                &mut metadata,
                context::declared_inputs(self.project(), prompt, &params)?,
            )?;
        }
        let scope_prompt = meaning
            .scope_prompt
            .as_ref()
            .ok_or_else(|| fail("Scope actor missing"))?;
        context::merge_inputs(
            &mut metadata,
            context::declared_inputs(self.project(), scope_prompt, &params)?,
        )?;
        let evidence_prompt = meaning
            .evidence_prompt
            .as_ref()
            .ok_or_else(|| fail("Evidence support actor missing"))?;
        context::merge_inputs(
            &mut metadata,
            context::declared_inputs(self.project(), evidence_prompt, &params)?,
        )?;
        self.require_current()?;
        publication::require_metadata(&self.project().root, &metadata)?;
        Ok(metadata)
    }
    pub fn review_spec<'a>(&'a self, client: &Client, run: String) -> Result<Spec<'a>, CoreError> {
        self.require_current()?;
        let (author, repairer, reviewer, questions, projector) = self.prompts()?;
        let params = self.params();
        let slots = ReviewSlots {
            inputs: self.model_inputs.to_string(),
            ..Default::default()
        };
        let budget = client.config().prompt_budget(author.max_tokens);
        let assembled = context::assemble(self.project(), &author, &params, Some(&slots), budget)?;
        let mut metadata = self.metadata()?;
        context::merge_inputs(&mut metadata, assembled.metadata_inputs)?;
        let (inputs, versions) =
            context::inputs_observed_with(self.project(), &author, &params, Some(&slots))?;
        context::merge_inputs(&mut metadata, versions)?;
        self.require_current()?;
        publication::require_metadata(&self.project().root, &metadata)?;
        let owner = self.assurance().tasks.design.packet.owner();
        Ok(Spec {
            project: self.project(),
            frozen_inputs: Some(owner.inputs.clone()),
            metadata_inputs: metadata,
            run_id: run.clone(),
            kind: KIND,
            kind_text: "guard applicability proposal",
            artifact: self.record_path(&run)?,
            author_role: AUTHOR.into(),
            scope: self.scope(),
            project_name: self.project().name.clone(),
            max_attempts: self
                .project()
                .config_u32("review", "max_attempts", 4)
                .clamp(2, 6),
            author: ChatRequest {
                role: AUTHOR.into(),
                system: assembled.system,
                user: assembled.user,
                schema: Some(SCHEMA.into()),
                temperature: author.temperature,
                max_tokens: author.max_tokens,
            },
            budget,
            repair_budget: client.config().prompt_budget(repairer.max_tokens),
            input_limit: Some(6000),
            repair_temperature: repairer.temperature,
            repairer,
            inputs,
            author_admission: None,
            precheck: Box::new(move |v| self.check(v)),
            verify: Box::new(|_| vec![]),
            critique: Some(Critique {
                literal_artifact: None,
                meaning: Some(self.meaning_config()?),
                question_projector: Some(projector),
                literal_inputs: Some(self.model_inputs.clone()),
                question_reviewer: Some(questions),
                question_review: true,
                lenses: LENSES.iter().map(|s| (*s).into()).collect(),
                temperature: reviewer.temperature,
                budget: client.config().prompt_budget(reviewer.max_tokens),
                reviewer,
                artifact_kind: "one observed guard's proposed relevance".into(),
                evidence_kinds: review::LITERAL_EVIDENCE,
                render: Box::new(render),
                active_ids: self.assurance().tasks.design.packet.review_ids(),
                in_scope: None,
            }),
            resume: None,
            resume_by_user: false,
            repair_first: vec![],
            code_evidence: None,
        })
    }
    pub(super) fn evidence(
        &self,
        value: &Value,
        ledger: &Ledger,
    ) -> Result<crate::evidence::EvidenceContext, CoreError> {
        let (author, _, _, _, _) = self.prompts()?;
        let slots = ReviewSlots {
            inputs: self.model_inputs.to_string(),
            ..Default::default()
        };
        let (inputs, versions) =
            context::inputs_observed_with(self.project(), &author, &self.params(), Some(&slots))?;
        context::require_inputs(self.project(), &ledger.metadata_inputs, &versions)?;
        let mut evidence = review::contextual_evidence(
            &render(value),
            &inputs,
            &self.assurance().tasks.design.packet.review_ids(),
            None,
            &self.scope(),
        );
        review::augment_literal_evidence(&mut evidence, value, Some(&self.model_inputs), None);
        Ok(evidence)
    }
}
