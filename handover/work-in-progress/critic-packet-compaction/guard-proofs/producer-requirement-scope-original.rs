use super::*;
impl AssuranceInputs<'_, '_, '_, '_, '_> {
    pub(super) fn classification_sources(
        &self,
    ) -> Result<(Prompt, Params, ReviewSlots), CoreError> {
        self.require_current()?;
        let owner = self.tasks.design.packet.owner();
        let params = Params {
            values: vec![
                (
                    "layer",
                    format!("feature-assurance-classification:{}", owner.id),
                ),
                ("story_id", owner.id.clone()),
            ],
        }
        .with_project(owner.project);
        let mut author = Prompt::load(&owner.project.root, AUTHOR)?;
        if author.role != AUTHOR || author.schema.as_deref() != Some(SCHEMA) {
            return Err(fail(
                "classification author must retain its role and schema",
            ));
        }
        author.require_review_inputs();
        mandatory(&mut author);
        author.system.push_str(GUIDANCE);
        let slots = ReviewSlots {
            inputs: serde_json::to_string(&self.classification_model_inputs()?)
                .map_err(|e| fail(e.to_string()))?,
            ..Default::default()
        };
        Ok((author, params, slots))
    }
    pub(super) fn classification_critics(
        &self,
    ) -> Result<(Prompt, Prompt, Prompt, Prompt, Prompt), CoreError> {
        let root = &self.tasks.design.packet.owner().project.root;
        let mut repairer = Prompt::load(root, REPAIRER)?;
        let mut reviewer = Prompt::load(root, REVIEWER)?;
        let mut questions = Prompt::load(root, "assurance-classification-question-reviewer")?;
        let mut projector = Prompt::load(root, "assurance-question-projector")?;
        let corrector =
            review::critic_refinement::prompt(self.tasks.design.packet.owner().project)?;
        for (prompt, role, schema) in [
            (&repairer, REPAIRER, SCHEMA),
            (&reviewer, REVIEWER, FINDINGS),
            (
                &questions,
                "assurance-classification-question-reviewer",
                FINDINGS,
            ),
            (
                &projector,
                "assurance-question-projector",
                "question_projection",
            ),
        ] {
            if prompt.role != role || prompt.schema.as_deref() != Some(schema) {
                return Err(fail(
                    "classification review/repair must retain its stage role and schema",
                ));
            }
        }
        repairer.require_review_inputs();
        repairer.require_repair_context();
        mandatory(&mut repairer);
        repairer.system.push_str(GUIDANCE);
        reviewer.system.push_str(REVIEW_GUIDANCE);
        questions.system.push_str(QUESTION_GUIDANCE);
        const FINDING_GUIDANCE: &str = "\nReport defects only; otherwise return findings: []. No praise. Evidence must quote exact candidate/source text or permitted active IDs. A contradiction must conflict, not agree. Put reasoning in claim, never in quotation fields.";
        questions.system.push_str(FINDING_GUIDANCE);
        for prompt in [&mut reviewer, &mut questions, &mut projector] {
            prompt.require_review_inputs();
            prompt.require_review_artifact();
            mandatory(prompt);
        }
        Ok((repairer, reviewer, questions, projector, corrector))
    }
    pub(super) fn classification_metadata(&self) -> Result<BTreeMap<String, String>, CoreError> {
        let project = self.tasks.design.packet.owner().project;
        let (author, params, slots) = self.classification_sources()?;
        let (repairer, reviewer, questions, projector, corrector) =
            self.classification_critics()?;
        let mut metadata = self.metadata()?;
        context::merge_inputs(
            &mut metadata,
            context::inputs_observed_with(project, &author, &params, Some(&slots))?.1,
        )?;
        for prompt in [&repairer, &reviewer, &questions, &projector, &corrector] {
            context::merge_inputs(
                &mut metadata,
                context::declared_inputs(project, prompt, &params)?,
            )?;
        }
        Ok(metadata)
    }
    pub fn classification_review_spec<'a>(
        &'a self,
        client: &Client,
        run: String,
    ) -> Result<Spec<'a>, CoreError> {
        let owner = self.tasks.design.packet.owner();
        let project = owner.project;
        let (author, params, slots) = self.classification_sources()?;
        let (repairer, reviewer, questions, projector, _corrector) =
            self.classification_critics()?;
        let budget = client.config().prompt_budget(author.max_tokens);
        let assembled = context::assemble(project, &author, &params, Some(&slots), budget)?;
        let mut metadata = self.classification_metadata()?;
        context::merge_inputs(&mut metadata, assembled.metadata_inputs)?;
        let (inputs, versions) =
            context::inputs_observed_with(project, &author, &params, Some(&slots))?;
        context::merge_inputs(&mut metadata, versions)?;
        self.require_current()?;
        publication::require_metadata(&project.root, &metadata)?;
        Ok(Spec {
            project,
            frozen_inputs: Some(owner.inputs.clone()),
            metadata_inputs: metadata,
            run_id: run.clone(),
            kind: KIND,
            kind_text: "feature assurance classifications",
            artifact: classification_path(&owner.id, &run)?,
            author_role: author.role.clone(),
            scope: format!("feature-assurance-classification:{}", owner.id),
            project_name: project.name.clone(),
            max_attempts: project.config_u32("review", "max_attempts", 4).clamp(2, 6),
            author: ChatRequest {
                role: author.role,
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
            precheck: Box::new(move |v| self.check_classifications(v)),
            verify: Box::new(|_| vec![]),
            critique: Some(Critique {
                literal_artifact: None,
                meaning: None,
                question_projector: Some(projector),
                literal_inputs: Some(self.classification_model_inputs()?),
                question_reviewer: Some(questions),
                question_review: true,
                lenses: LENSES.iter().map(|s| (*s).into()).collect(),
                temperature: reviewer.temperature,
                budget: client.config().prompt_budget(reviewer.max_tokens),
                reviewer,
                artifact_kind: "proposed surface classifications".into(),
                evidence_kinds: review::DOCUMENT_EVIDENCE,
                render: Box::new(render_classifications),
                active_ids: self.tasks.design.packet.review_ids(),
                in_scope: Some(self.active_requirements()),
            }),
            resume: None,
            resume_by_user: false,
            repair_first: vec![],
            code_evidence: None,
        })
    }
}
