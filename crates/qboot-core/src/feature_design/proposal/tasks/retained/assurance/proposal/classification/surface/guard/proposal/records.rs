//! Immutable proposals. Reviewed relevance is not promotion, coverage or a plan.
use super::*;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuardApplicabilityProposal {
    pub version: u32,
    pub story: String,
    pub classification_path: String,
    pub classification_hash: String,
    pub guard_id: String,
    pub inputs: Value,
    pub model_inputs: Value,
    pub meaning_inputs: String,
    pub candidate: Option<Value>,
    pub ledger: Ledger,
    pub blockers: Vec<String>,
}
impl GuardApplicabilityInputs<'_, '_, '_, '_, '_, '_, '_, '_> {
    fn blockers(&self, candidate: Option<&Value>, reviewed: bool) -> Vec<String> {
        let mut blockers=vec!["One guard relevance proposal only: complete skill/guard applicability, fixture meaning, promotion, executable proof and exact plan approval remain separate requirements.".into()];
        if !reviewed {
            blockers.push("The bounded applicability review needs attention.".into());
        }
        if candidate.is_some_and(|v| {
            text(v, "applicability") == "uncertain" || !array(v, "questions").is_empty()
        }) {
            blockers.push("Settle the proposed owner question through the canonical conversation before using this proposal.".into());
        }
        blockers
    }
    fn validate_review(
        &self,
        candidate: &Option<Value>,
        ledger: &Ledger,
        reviewed: bool,
    ) -> Result<(), CoreError> {
        self.require_current()?;
        let owner = self.assurance().tasks.design.packet.owner();
        let mut calls = BTreeSet::new();
        if ledger.kind != KIND
            || ledger.author_role != AUTHOR
            || ledger.scope != self.scope()
            || ledger.artifact != self.record_path(&ledger.run_id)?
            || ledger.frozen_inputs.as_ref() != Some(&owner.inputs)
            || ledger.attempts.iter().enumerate().any(|(n, a)| {
                a.role != if n == 0 { AUTHOR } else { REPAIRER }
                    || a.call_id.is_empty()
                    || a.call_id.len() > 160
                    || !calls.insert(a.call_id.as_str())
            })
        {
            return Err(fail(
                "guard review identity, producer calls or original witnesses differ",
            ));
        }
        for (path, version) in self.metadata()? {
            if ledger.metadata_inputs.get(&path) != Some(&version) {
                return Err(fail("guard review lost an original source or role witness"));
            }
        }
        crate::execution::require_current(ledger, &self.project().root)?;
        if (reviewed && ledger.status != ReviewStatus::Accepted)
            || (!reviewed && ledger.status != ReviewStatus::NeedsHuman)
        {
            return Err(fail("guard proposal status and review result differ"));
        }
        if !reviewed {
            return Ok(());
        }
        let value = candidate
            .as_ref()
            .ok_or_else(|| fail("reviewed guard proposal has no candidate"))?;
        if !self.check(value).is_empty() {
            return Err(fail(
                "reviewed guard proposal fails deterministic admission",
            ));
        }
        let mut candidates = BTreeSet::new();
        if ledger
            .attempts
            .iter()
            .any(|a| !candidates.insert(&a.artifact_hash))
        {
            return Err(fail(
                "an unchanged guard proposal cannot be regraded as passing",
            ));
        }
        let last = ledger
            .attempts
            .last()
            .ok_or_else(|| fail("guard review attempt is missing"))?;
        if !last.passed
            || last.failing_checks != 0
            || last.artifact_hash != review::artifact_hash(value)
            || last.lenses != LENSES
            || last.feature_critics.len() != LENSES.len()
            || ledger.stop.is_some()
            || ledger.finished_at.is_none()
            || review::awaiting_operator_decision(ledger)
        {
            return Err(fail(
                "guard proposal lacks its complete admitted mandatory review",
            ));
        }
        let original_meaning = self.meaning_config()?;
        let original_inputs = self.review_inputs_for_meaning()?;
        for previous in ledger
            .attempts
            .iter()
            .take(ledger.attempts.len().saturating_sub(1))
        {
            for critic in &previous.feature_critics {
                for call in critic.call_ids() {
                    if !calls.insert(call) {
                        return Err(fail("Historical critic reuses an actual call."));
                    }
                }
            }
            for question in &previous.question_assessments {
                if !calls.insert(&question.call_id) {
                    return Err(fail("Historical question reuses an actual call."));
                }
                if let Some(parts) = &question.split_review
                    && !calls.insert(&parts.prose.call_id)
                {
                    return Err(fail("Historical prose check reuses an actual call."));
                }
            }
            if !previous.meaning_assessments.is_empty()
                && previous.meaning_assessments.len()
                    != review::applicability_meaning::Stage::Guard.fields().len()
            {
                return Err(fail("Historical meaning population is incomplete."));
            }
            for (record, field) in previous
                .meaning_assessments
                .iter()
                .zip(review::applicability_meaning::Stage::Guard.fields())
            {
                for call in record.call_ids() {
                    if !calls.insert(call) {
                        return Err(fail("Historical meaning check reuses an actual call."));
                    }
                }
                let original =
                    record.require_admitted(field, &original_inputs, &original_meaning)?;
                if review::artifact_hash(&original) != previous.artifact_hash {
                    return Err(fail(
                        "Historical meaning candidate differs from its attempt.",
                    ));
                }
            }
        }
        if last.meaning_assessments.len()
            != review::applicability_meaning::Stage::Guard.fields().len()
        {
            return Err(fail("Complete independent meaning checks required."));
        }
        let meaning = self.meaning_config()?;
        let meaning_inputs = self.review_inputs_for_meaning()?;
        for (record, field) in last
            .meaning_assessments
            .iter()
            .zip(review::applicability_meaning::Stage::Guard.fields())
        {
            for call in record.call_ids() {
                if !calls.insert(call) {
                    return Err(fail("Meaning check reused another actual call."));
                }
            }
            record.require_supported(field, value, &meaning_inputs, &meaning)?;
        }
        let evidence = self.evidence(value, ledger)?;
        for (critic, lens) in last.feature_critics.iter().zip(LENSES) {
            for call in critic.call_ids() {
                if !calls.insert(call) {
                    return Err(fail("guard critic reuses another unit's call identity"));
                }
            }
            critic.require_guard_applicability_passing(lens, value, &evidence)?;
        }
        let expected: BTreeSet<_> = (0..array(value, "questions").len())
            .map(|n| format!("/questions/{n}"))
            .collect();
        let actual: BTreeSet<_> = last
            .question_assessments
            .iter()
            .filter_map(|q| q.question_path.clone())
            .collect();
        if expected != actual || last.question_assessments.len() != expected.len() {
            return Err(fail("guard question review population differs"));
        }
        for question in &last.question_assessments {
            if question.artifact_hash != review::artifact_hash(value)
                || !calls.insert(&question.call_id)
            {
                return Err(fail("guard question source or call identity differs"));
            }
            let split = question
                .split_review
                .as_ref()
                .ok_or_else(|| fail("guard question lacks independent prose review"))?;
            if !calls.insert(&split.prose.call_id) {
                return Err(fail("guard question components reuse an actual call"));
            }
            review::question_assessment::split::require_passing_unit(
                question,
                value,
                &evidence.inputs,
                &self.assurance().tasks.design.packet.review_ids(),
                &evidence.source_literals,
            )?;
        }
        Ok(())
    }
    pub(crate) fn save_review(&self, end: End) -> Result<(String, String, bool), CoreError> {
        self.require_current()?;
        let (candidate, ledger, reviewed) = match end {
            End::Accepted { value, ledger } => (Some(value), ledger, true),
            End::Escalated { value, ledger } => (value, ledger, false),
        };
        self.validate_review(&candidate, &ledger, reviewed)?;
        let path = ledger.artifact.clone();
        let blockers = self.blockers(candidate.as_ref(), reviewed);
        let record = GuardApplicabilityProposal {
            version: 10,
            story: self.story().into(),
            classification_path: self.surface.parent.path().into(),
            classification_hash: self.surface.parent.hash().into(),
            guard_id: self.id().into(),
            inputs: self.body().clone(),
            model_inputs: self.model_inputs.clone(),
            meaning_inputs: self.review_inputs_for_meaning()?,
            candidate,
            ledger,
            blockers,
        };
        let bytes = serde_json::to_vec_pretty(&record).map_err(|e| fail(e.to_string()))?;
        if bytes.len() > RECORD_BYTES {
            return Err(fail("complete guard proposal exceeds its storage bound"));
        }
        self.require_current()?;
        crate::execution::require_current(&record.ledger, &self.project().root)?;
        confined::write_new(&self.project().root, &path, &bytes, 0o600, Some(0o600))?;
        Ok((path, crate::hash::sha256_hex(&bytes), reviewed))
    }
}

pub struct RetainedGuardApplicability<
    'held,
    'surface,
    'classified,
    'inputs,
    'tasks,
    'design,
    'packet,
    'story,
    'project,
> {
    inputs: &'held GuardApplicabilityInputs<
        'surface,
        'classified,
        'inputs,
        'tasks,
        'design,
        'packet,
        'story,
        'project,
    >,
    proposal: GuardApplicabilityProposal,
    path: String,
    hash: String,
    mode: u32,
}
impl<'surface, 'classified, 'inputs, 'tasks, 'design, 'packet, 'story, 'project>
    GuardApplicabilityInputs<
        'surface,
        'classified,
        'inputs,
        'tasks,
        'design,
        'packet,
        'story,
        'project,
    >
{
    pub fn retained<'held>(
        &'held self,
        run: &str,
        expected_hash: &str,
    ) -> Result<
        RetainedGuardApplicability<
            'held,
            'surface,
            'classified,
            'inputs,
            'tasks,
            'design,
            'packet,
            'story,
            'project,
        >,
        CoreError,
    > {
        self.require_current()?;
        if !crate::knowledge::catalogue::valid_sha256(expected_hash) {
            return Err(fail("select an exact retained guard proposal version"));
        }
        let path = self.record_path(run)?;
        let file = confined::inspect(&self.project().root, &path, RECORD_BYTES)?
            .ok_or_else(|| fail("the retained guard proposal is missing"))?;
        if file.mode & 0o177 != 0
            || file.mode & 0o400 == 0
            || crate::hash::sha256_hex(&file.bytes) != expected_hash
        {
            return Err(fail("retained guard proposal bytes or private mode differ"));
        }
        let proposal: GuardApplicabilityProposal =
            serde_json::from_slice(&file.bytes).map_err(|e| fail(e.to_string()))?;
        if proposal.version != 10
            || proposal.story != self.story()
            || proposal.guard_id != self.id()
            || proposal.classification_path != self.surface.parent.path()
            || proposal.classification_hash != self.surface.parent.hash()
            || proposal.inputs != *self.body()
            || proposal.model_inputs != self.model_inputs
            || proposal.meaning_inputs != self.review_inputs_for_meaning()?
            || proposal.ledger.run_id != run
            || proposal.blockers != self.blockers(proposal.candidate.as_ref(), true)
            || serde_json::to_vec_pretty(&proposal).map_err(|e| fail(e.to_string()))? != file.bytes
        {
            return Err(fail(
                "retained guard identity, original inputs, blockers or canonical encoding differ",
            ));
        }
        self.validate_review(&proposal.candidate, &proposal.ledger, true)?;
        let retained = RetainedGuardApplicability {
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
impl RetainedGuardApplicability<'_, '_, '_, '_, '_, '_, '_, '_, '_> {
    pub fn proposal(&self) -> &GuardApplicabilityProposal {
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
        crate::execution::require_current(&self.proposal.ledger, &self.inputs.project().root)?;
        let file = confined::inspect(&self.inputs.project().root, &self.path, RECORD_BYTES)?
            .ok_or_else(|| fail("the held guard proposal disappeared"))?;
        if file.mode != self.mode || crate::hash::sha256_hex(&file.bytes) != self.hash {
            return Err(fail("the held guard proposal changed"));
        }
        self.inputs.require_current()
    }
}
