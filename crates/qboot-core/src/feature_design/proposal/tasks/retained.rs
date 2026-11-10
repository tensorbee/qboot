//! Reopen an exact private task proposal without granting plan or code authority.
use super::*;
mod assurance;
pub use assurance::{
    ApplicabilityPopulation, AssuranceClassificationProposal, GuardApplicabilityInputs,
    GuardApplicabilityProposal, GuardFocusInputs, RetainedClassifications,
    RetainedGuardApplicability, RetainedSkillApplicability, SkillApplicabilityInputs,
    SkillApplicabilityProposal, SurfaceAssuranceInputs,
};
pub use assurance::{AssuranceInputs, AssuranceProposal, RetainedAssurance};

pub struct RetainedTasks<'design, 'packet, 'story, 'project> {
    design: &'design RetainedDraft<'packet, 'story, 'project>,
    proposal: FeatureTaskProposal,
    path: String,
    hash: String,
    mode: u32,
}
impl<'packet, 'story, 'project> RetainedDraft<'packet, 'story, 'project> {
    pub fn retained_tasks<'design>(
        &'design self,
        run: &str,
        expected_hash: &str,
    ) -> Result<RetainedTasks<'design, 'packet, 'story, 'project>, CoreError> {
        if !crate::knowledge::catalogue::valid_sha256(expected_hash) {
            return Err(fail("choose an exact retained task proposal version"));
        }
        self.require_current()?;
        let owner = self.packet.owner();
        let path = task_path(&owner.id, run)?;
        let file = confined::inspect(&owner.project.root, &path, LIMIT)?
            .ok_or_else(|| fail("the retained task proposal is missing"))?;
        if file.mode & 0o177 != 0
            || file.mode & 0o400 == 0
            || crate::hash::sha256_hex(&file.bytes) != expected_hash
        {
            return Err(fail(
                "the retained task bytes or private permissions changed",
            ));
        }
        let proposal: FeatureTaskProposal =
            serde_json::from_slice(&file.bytes).map_err(|e| fail(e.to_string()))?;
        if proposal.version != 2
            || proposal.story != owner.id
            || proposal.design_run_id != self.proposal.ledger.run_id
            || proposal.design_path != self.path()
            || proposal.design_hash != self.hash()
            || proposal.ledger.run_id != run
            || proposal.inputs != self.task_inputs()?
            || proposal.model_inputs != self.task_model_inputs()?
            || proposal.blockers != task_blockers(true)
            || serde_json::to_vec_pretty(&proposal).map_err(|e| fail(e.to_string()))? != file.bytes
        {
            return Err(fail(
                "retained task identity, source design, blockers or encoding differ",
            ));
        }
        self.validate_task_review(&proposal.candidate, &proposal.ledger, true)?;
        let tasks = RetainedTasks {
            design: self,
            proposal,
            path,
            hash: expected_hash.into(),
            mode: file.mode,
        };
        tasks.require_current()?;
        Ok(tasks)
    }
}
impl RetainedTasks<'_, '_, '_, '_> {
    pub fn proposal(&self) -> &FeatureTaskProposal {
        &self.proposal
    }
    pub fn path(&self) -> &str {
        &self.path
    }
    pub fn hash(&self) -> &str {
        &self.hash
    }
    pub fn require_current(&self) -> Result<(), CoreError> {
        self.design.require_current()?;
        let root = &self.design.packet.owner().project.root;
        crate::execution::require_current(&self.proposal.ledger, root)?;
        let file = confined::inspect(root, &self.path, LIMIT)?
            .ok_or_else(|| fail("the retained task proposal disappeared"))?;
        if file.mode != self.mode || crate::hash::sha256_hex(&file.bytes) != self.hash {
            return Err(fail(
                "the selected task proposal changed after it was resolved",
            ));
        }
        self.design.require_current()
    }
}
