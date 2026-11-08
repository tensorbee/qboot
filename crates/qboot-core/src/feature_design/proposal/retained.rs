//! A source-bound retained draft for subsequent planning. This borrowed handle
//! cannot be deserialized from a status label and grants no approval or execution
//! authority. A resulting plan still needs its own review and operator approval.
use super::*;

pub struct RetainedDraft<'packet, 'story, 'project> {
    pub(super) packet: &'packet FeaturePacket<'story, 'project>,
    pub(super) proposal: FeatureProposal,
    path: String,
    hash: String,
    mode: u32,
}

impl<'story, 'project> FeaturePacket<'story, 'project> {
    pub fn retained_draft<'packet>(
        &'packet self,
        run: &str,
        expected_hash: &str,
    ) -> Result<RetainedDraft<'packet, 'story, 'project>, CoreError> {
        if !crate::knowledge::catalogue::valid_sha256(expected_hash) {
            return Err(fail("choose an exact retained proposal version"));
        }
        self.require_current()?;
        let owner = self.owner();
        let path = path(&owner.id, run)?;
        let file = confined::inspect(&owner.project.root, &path, LIMIT)?
            .ok_or_else(|| fail("the retained feature draft is missing"))?;
        if file.mode & 0o177 != 0
            || file.mode & 0o400 == 0
            || crate::hash::sha256_hex(&file.bytes) != expected_hash
        {
            return Err(fail(
                "the retained proposal bytes or private permissions changed",
            ));
        }
        let proposal: FeatureProposal =
            serde_json::from_slice(&file.bytes).map_err(|e| fail(e.to_string()))?;
        if proposal.version != 1
            || proposal.story != owner.id
            || proposal.ledger.run_id != run
            || proposal.packet != *self.body()
            || serde_json::to_vec_pretty(&proposal).map_err(|e| fail(e.to_string()))? != file.bytes
        {
            return Err(fail(
                "the retained draft identity, packet or encoding differs from its original source",
            ));
        }
        if proposal.ledger.stop.is_some() || proposal.ledger.finished_at.is_none() {
            return Err(fail("the retained draft has no completed review"));
        }
        self.validate_saved_review(&proposal.candidate, &proposal.ledger, true)?;
        if proposal.blockers != proposal_blockers(proposal.candidate.as_ref(), true) {
            return Err(fail(
                "the retained draft's blockers differ from its actual unresolved work",
            ));
        }
        let retained = RetainedDraft {
            packet: self,
            proposal,
            path,
            hash: expected_hash.into(),
            mode: file.mode,
        };
        retained.require_current()?;
        Ok(retained)
    }
}

impl RetainedDraft<'_, '_, '_> {
    pub fn proposal(&self) -> &FeatureProposal {
        &self.proposal
    }
    pub fn path(&self) -> &str {
        &self.path
    }
    pub fn hash(&self) -> &str {
        &self.hash
    }

    /// Recheck original witnesses without constructing a new baseline.
    pub fn require_current(&self) -> Result<(), CoreError> {
        self.packet.require_current()?;
        let root = &self.packet.owner().project.root;
        crate::execution::require_current(&self.proposal.ledger, root)?;
        let file = confined::inspect(root, &self.path, LIMIT)?
            .ok_or_else(|| fail("the retained feature draft disappeared"))?;
        if file.mode != self.mode || crate::hash::sha256_hex(&file.bytes) != self.hash {
            return Err(fail(
                "the selected feature draft changed after it was resolved",
            ));
        }
        self.packet.require_current()
    }
}
