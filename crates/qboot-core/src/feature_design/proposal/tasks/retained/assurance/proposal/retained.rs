//! Reopen a reviewed private assurance draft without granting plan authority.
use super::*;

pub struct RetainedAssurance<'inputs, 'tasks, 'design, 'packet, 'story, 'project> {
    inputs: &'inputs AssuranceInputs<'tasks, 'design, 'packet, 'story, 'project>,
    proposal: AssuranceProposal,
    path: String,
    hash: String,
    mode: u32,
}
impl<'tasks, 'design, 'packet, 'story, 'project>
    AssuranceInputs<'tasks, 'design, 'packet, 'story, 'project>
{
    pub fn retained_assurance<'inputs>(
        &'inputs self,
        run: &str,
        expected_hash: &str,
    ) -> Result<RetainedAssurance<'inputs, 'tasks, 'design, 'packet, 'story, 'project>, CoreError>
    {
        if !crate::knowledge::catalogue::valid_sha256(expected_hash) {
            return Err(fail("choose an exact retained assurance proposal version"));
        }
        self.require_current()?;
        let owner = self.tasks.design.packet.owner();
        let path = record_path(&owner.id, run)?;
        let file = confined::inspect(&owner.project.root, &path, LIMIT)?
            .ok_or_else(|| fail("the retained assurance proposal is missing"))?;
        if file.mode & 0o177 != 0
            || file.mode & 0o400 == 0
            || crate::hash::sha256_hex(&file.bytes) != expected_hash
        {
            return Err(fail(
                "the retained assurance bytes or private permissions changed",
            ));
        }
        let proposal: AssuranceProposal =
            serde_json::from_slice(&file.bytes).map_err(|e| fail(e.to_string()))?;
        if proposal.version != 1
            || proposal.story != owner.id
            || proposal.design_hash != self.tasks.design.hash()
            || proposal.task_path != self.tasks.path()
            || proposal.task_hash != self.tasks.hash()
            || proposal.inputs != *self.body()
            || proposal.model_inputs != self.model_inputs()?
            || proposal.ledger.run_id != run
            || proposal.blockers != self.blockers(proposal.candidate.as_ref(), true)
            || serde_json::to_vec_pretty(&proposal).map_err(|e| fail(e.to_string()))? != file.bytes
        {
            return Err(fail(
                "retained assurance identity, original inputs, blockers or canonical encoding differ",
            ));
        }
        self.validate_review(&proposal.candidate, &proposal.ledger, true)?;
        let retained = RetainedAssurance {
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
impl RetainedAssurance<'_, '_, '_, '_, '_, '_> {
    pub fn proposal(&self) -> &AssuranceProposal {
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
            .ok_or_else(|| fail("the held assurance proposal disappeared"))?;
        if file.mode != self.mode || crate::hash::sha256_hex(&file.bytes) != self.hash {
            return Err(fail("the held assurance proposal changed after resolution"));
        }
        self.inputs.require_current()
    }
}
