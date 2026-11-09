//! Immutable classification storage and exact stage-bound replay; no plan authority.
use super::*;
impl AssuranceInputs<'_, '_, '_, '_, '_> {
    fn classification_evidence(
        &self,
        value: &Value,
        ledger: &Ledger,
    ) -> Result<crate::evidence::EvidenceContext, CoreError> {
        let (author, params, slots) = self.classification_sources()?;
        let project = self.tasks.design.packet.owner().project;
        let (inputs, versions) =
            context::inputs_observed_with(project, &author, &params, Some(&slots))?;
        context::require_inputs(project, &ledger.metadata_inputs, &versions)?;
        let mut evidence = review::contextual_evidence(
            &render_classifications(value),
            &inputs,
            &self.tasks.design.packet.review_ids(),
            Some(&self.active_requirements()),
            &ledger.scope,
        );
        review::augment_literal_evidence(
            &mut evidence,
            value,
            Some(&self.classification_model_inputs()?),
            None,
        );
        Ok(evidence)
    }
    fn validate_classification_review(
        &self,
        candidate: &Option<Value>,
        ledger: &Ledger,
        reviewed: bool,
    ) -> Result<(), CoreError> {
        let owner = self.tasks.design.packet.owner();
        let mut author_calls = BTreeSet::new();
        if ledger.kind != KIND
            || ledger.author_role != AUTHOR
            || ledger.attempts.iter().enumerate().any(|(i, a)| {
                a.role != if i == 0 { AUTHOR } else { REPAIRER }
                    || a.call_id.is_empty()
                    || a.call_id.len() > 160
                    || !author_calls.insert(a.call_id.as_str())
            })
            || ledger.scope != format!("feature-assurance-classification:{}", owner.id)
            || ledger.artifact != classification_path(&owner.id, &ledger.run_id)?
            || ledger.frozen_inputs.as_ref() != Some(&owner.inputs)
        {
            return Err(fail(
                "assurance review identity or original feature witnesses differ",
            ));
        }
        for (p, version) in self.classification_metadata()? {
            if ledger.metadata_inputs.get(&p) != Some(&version) {
                return Err(fail("assurance review lost an original source witness"));
            }
        }
        crate::execution::require_current(ledger, &owner.project.root)?;
        if (reviewed && ledger.status != ReviewStatus::Accepted)
            || (!reviewed && ledger.status != ReviewStatus::NeedsHuman)
        {
            return Err(fail("assurance review result and ledger status differ"));
        }
        if !reviewed {
            return Ok(());
        }
        let mut candidates = BTreeSet::new();
        if ledger
            .attempts
            .iter()
            .any(|attempt| !candidates.insert(&attempt.artifact_hash))
        {
            return Err(fail(
                "a repeated classification must stop as a cycle, not a passing regrade",
            ));
        }
        let value = candidate
            .as_ref()
            .ok_or_else(|| fail("missing reviewed assurance candidate"))?;
        if !self.check_classifications(value).is_empty() {
            return Err(fail(
                "reviewed assurance no longer passes deterministic checks",
            ));
        }
        let last = ledger
            .attempts
            .last()
            .ok_or_else(|| fail("missing assurance review attempt"))?;
        if !last.passed
            || last.failing_checks != 0
            || last.artifact_hash != review::artifact_hash(value)
            || last.lenses != LENSES
            || ledger.stop.is_some()
            || ledger.finished_at.is_none()
            || review::awaiting_operator_decision(ledger)
            || last.feature_critics.len() != LENSES.len()
        {
            return Err(fail(
                "assurance lacks its complete admitted mandatory review",
            ));
        }
        let evidence = self.classification_evidence(value, ledger)?;
        let mut calls = author_calls;
        for (record, lens) in last.feature_critics.iter().zip(LENSES) {
            for call in record.call_ids() {
                if !calls.insert(call) {
                    return Err(fail("assurance critic reuses another unit's call identity"));
                }
            }
            record.require_classification_passing(lens, value, &evidence)?;
        }
        let expected: BTreeSet<_> = (0..array(value, "questions").len())
            .map(|n| format!("/questions/{n}"))
            .collect();
        let actual: BTreeSet<_> = last
            .question_assessments
            .iter()
            .filter_map(|r| r.question_path.clone())
            .collect();
        if expected != actual || last.question_assessments.len() != expected.len() {
            return Err(fail(
                "assurance questions lack their exact independent review population",
            ));
        }
        for record in &last.question_assessments {
            if record.artifact_hash != review::artifact_hash(value)
                || !calls.insert(&record.call_id)
            {
                return Err(fail(
                    "assurance question review identity or candidate version differs",
                ));
            }
            let split = record.split_review.as_ref().ok_or_else(|| {
                fail("classification question is missing its independent prose review")
            })?;
            if !calls.insert(&split.prose.call_id) {
                return Err(fail(
                    "classification question components must have distinct actual calls",
                ));
            }
            review::question_assessment::split::require_passing_unit(
                record,
                value,
                &evidence.inputs,
                &self.tasks.design.packet.review_ids(),
                &evidence.source_literals,
            )?;
        }
        Ok(())
    }
    pub(crate) fn save_classifications(
        &self,
        end: End,
    ) -> Result<(String, String, bool), CoreError> {
        self.require_current()?;
        let (candidate, ledger, reviewed) = match end {
            End::Accepted { value, ledger } => (Some(value), ledger, true),
            End::Escalated { value, ledger } => (value, ledger, false),
        };
        self.validate_classification_review(&candidate, &ledger, reviewed)?;
        let owner = self.tasks.design.packet.owner();
        let path = ledger.artifact.clone();
        let blockers = self.classification_blockers(candidate.as_ref(), reviewed);
        let record = AssuranceClassificationProposal {
            version: 1,
            story: owner.id.clone(),
            design_hash: self.tasks.design.hash().into(),
            task_path: self.tasks.path().into(),
            task_hash: self.tasks.hash().into(),
            inputs: self.body().clone(),
            model_inputs: self.classification_model_inputs()?,
            candidate,
            ledger,
            blockers,
        };
        let bytes = serde_json::to_vec_pretty(&record).map_err(|e| fail(e.to_string()))?;
        if bytes.len() > LIMIT {
            return Err(fail(
                "the complete assurance proposal exceeds its storage bound",
            ));
        }
        let hash = crate::hash::sha256_hex(&bytes);
        self.require_current()?;
        crate::execution::require_current(&record.ledger, &owner.project.root)?;
        confined::write_new(&owner.project.root, &path, &bytes, 0o600, Some(0o600))?;
        Ok((path, hash, reviewed))
    }
}

pub struct RetainedClassifications<'inputs, 'tasks, 'design, 'packet, 'story, 'project> {
    inputs: &'inputs AssuranceInputs<'tasks, 'design, 'packet, 'story, 'project>,
    proposal: AssuranceClassificationProposal,
    path: String,
    hash: String,
    mode: u32,
}
impl<'tasks, 'design, 'packet, 'story, 'project>
    AssuranceInputs<'tasks, 'design, 'packet, 'story, 'project>
{
    pub fn retained_classifications<'inputs>(
        &'inputs self,
        run: &str,
        expected_hash: &str,
    ) -> Result<
        RetainedClassifications<'inputs, 'tasks, 'design, 'packet, 'story, 'project>,
        CoreError,
    > {
        if !crate::knowledge::catalogue::valid_sha256(expected_hash) {
            return Err(fail(
                "choose an exact retained classification proposal version",
            ));
        }
        self.require_current()?;
        let owner = self.tasks.design.packet.owner();
        let path = classification_path(&owner.id, run)?;
        let file = confined::inspect(&owner.project.root, &path, LIMIT)?
            .ok_or_else(|| fail("the retained classification proposal is missing"))?;
        if file.mode & 0o177 != 0
            || file.mode & 0o400 == 0
            || crate::hash::sha256_hex(&file.bytes) != expected_hash
        {
            return Err(fail(
                "the retained assurance bytes or private permissions changed",
            ));
        }
        let proposal: AssuranceClassificationProposal =
            serde_json::from_slice(&file.bytes).map_err(|e| fail(e.to_string()))?;
        if proposal.version != 1
            || proposal.story != owner.id
            || proposal.design_hash != self.tasks.design.hash()
            || proposal.task_path != self.tasks.path()
            || proposal.task_hash != self.tasks.hash()
            || proposal.inputs != *self.body()
            || proposal.model_inputs != self.classification_model_inputs()?
            || proposal.ledger.run_id != run
            || proposal.blockers != self.classification_blockers(proposal.candidate.as_ref(), true)
            || serde_json::to_vec_pretty(&proposal).map_err(|e| fail(e.to_string()))? != file.bytes
        {
            return Err(fail(
                "retained assurance identity, original inputs, blockers or canonical encoding differ",
            ));
        }
        self.validate_classification_review(&proposal.candidate, &proposal.ledger, true)?;
        let retained = RetainedClassifications {
            inputs: self,
            proposal,
            path,
            hash: expected_hash.into(),
            mode: file.mode,
        };
        retained.require_current()?;
        Ok(retained)
    }
}
impl RetainedClassifications<'_, '_, '_, '_, '_, '_> {
    pub(super) fn assurance_inputs(&self) -> &AssuranceInputs<'_, '_, '_, '_, '_> {
        self.inputs
    }
    pub fn proposal(&self) -> &AssuranceClassificationProposal {
        &self.proposal
    }
    pub fn path(&self) -> &str {
        &self.path
    }
    pub fn hash(&self) -> &str {
        &self.hash
    }
    pub fn require_current(&self) -> Result<(), CoreError> {
        self.inputs.require_current()?;
        let root = &self.inputs.tasks.design.packet.owner().project.root;
        crate::execution::require_current(&self.proposal.ledger, root)?;
        let file = confined::inspect(root, &self.path, LIMIT)?
            .ok_or_else(|| fail("the held classification proposal disappeared"))?;
        if file.mode != self.mode || crate::hash::sha256_hex(&file.bytes) != self.hash {
            return Err(fail(
                "the held classification proposal changed after resolution",
            ));
        }
        self.inputs.require_current()
    }
}
