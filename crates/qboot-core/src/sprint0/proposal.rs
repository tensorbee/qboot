//! Reviewed plan proposals are separate from active plans and human approval.
use crate::{
    code_loop::CodeFile,
    error::CoreError,
    execution::StageInputs,
    hash::sha256_hex,
    ids::Ids,
    project::Project,
    review::{Ledger, ReviewRecord, ReviewStatus},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, path::Path};

pub const KEY: &str = ".qboot/sprints/sprint-0/proposal.json";
pub const SCOPE: &str = "sprint0-proposal";
const LIMIT: usize = 16 * 1024 * 1024;
fn fail(message: impl Into<String>) -> CoreError {
    CoreError::Refused(message.into())
}

pub fn path(run: &str) -> String {
    format!(".qboot/sprints/sprint-0/proposals/{run}.json")
}
pub fn approval_path(run: &str) -> String {
    format!(".qboot/sprints/sprint-0/approvals/{run}.json")
}
pub fn archive_path(run: &str) -> String {
    format!(".qboot/sprints/sprint-0/archives/{run}/manifest.json")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub version: u32,
    pub run_id: String,
    pub prepared_at: String,
    pub inputs: StageInputs,
    pub original_state: String,
    pub original_ids_source: String,
    pub original_ids: Ids,
    pub reserved_ids: Ids,
    pub predecessor: Option<ReviewRecord>,
    pub context_metadata: BTreeMap<String, String>,
    pub value: Value,
    pub files: Vec<CodeFile>,
    pub note: Option<String>,
    pub review_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub hash: String,
    pub body: Proposal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pointer {
    pub run_id: String,
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    pub version: u32,
    pub run_id: String,
    pub proposal_hash: String,
    pub approved_at: String,
    pub archive_hash: String,
    pub outputs: BTreeMap<String, String>,
    pub context_metadata: BTreeMap<String, String>,
}

impl Envelope {
    pub fn new(
        project: &Project,
        ledger: &Ledger,
        value: Value,
        note: Option<String>,
        review_reason: Option<String>,
    ) -> Result<Self, CoreError> {
        let cards: crate::planning::artifacts::TaskCards =
            serde_json::from_value(value.clone()).map_err(|e| fail(e.to_string()))?;
        for task in &cards.tasks {
            crate::code_loop::exact::validate_scope(
                project,
                &crate::planning::artifacts::candidate_task(task),
            )
            .map_err(fail)?;
            if let Some(message) =
                crate::planning::gates::proposed_targets(project, &task.files).first()
            {
                return Err(fail(message));
            }
        }
        project.ids.check_ranges()?;
        project.ids.check_capacity("TASK", cards.tasks.len())?;
        let changes = super::apply(project, &cards);
        let ids = changes
            .files
            .iter()
            .find(|(p, _)| p == crate::project::IDS)
            .ok_or_else(|| fail("proposal has no identifier reservation"))?;
        let reserved_ids = Ids::parse(crate::project::IDS, &ids.1)?;
        let context_metadata = ledger
            .metadata_inputs
            .iter()
            .filter(|(p, _)| {
                p.as_str() == crate::execution::HISTORY
                    || p.as_str() == crate::fsio::confined::inventory::KEY
                    || p.starts_with(".qboot/code/")
            })
            .map(|(p, h)| (p.clone(), h.clone()))
            .collect();
        let original_state = crate::fsio::read_project_text(&project.root, crate::project::STATE)?
            .ok_or_else(|| fail("project state is missing"))?;
        let original_ids_source =
            crate::fsio::read_project_text(&project.root, crate::project::IDS)?
                .ok_or_else(|| fail("identifier store is missing"))?;
        let body = Proposal {
            version: 1,
            run_id: ledger.run_id.clone(),
            prepared_at: ledger
                .finished_at
                .clone()
                .ok_or_else(|| fail("proposal review has not finished"))?,
            inputs: ledger
                .frozen_inputs
                .clone()
                .ok_or_else(|| fail("proposal has no reviewed source versions"))?,
            original_state,
            original_ids_source,
            original_ids: project.ids.clone(),
            reserved_ids,
            predecessor: project.state.review.get(super::PLAN).cloned(),
            context_metadata,
            value,
            files: changes
                .files
                .into_iter()
                .filter(|(p, _)| p.ends_with(".md"))
                .map(|(path, content)| CodeFile { path, content })
                .collect(),
            note,
            review_reason,
        };
        let hash = sha256_hex(&serde_json::to_vec(&body).map_err(|e| fail(e.to_string()))?);
        let envelope = Self { hash, body };
        envelope.verify(project, ledger)?;
        Ok(envelope)
    }

    pub fn verify(&self, project: &Project, ledger: &Ledger) -> Result<(), CoreError> {
        let body = &self.body;
        if body.version != 1
            || body.run_id != ledger.run_id
            || ledger.kind != "task_cards"
            || ledger.scope != SCOPE
            || ledger.artifact != KEY
            || !matches!(
                ledger.status,
                ReviewStatus::Accepted | ReviewStatus::Overridden
            )
            || (ledger.status == ReviewStatus::Overridden
                && body
                    .review_reason
                    .as_ref()
                    .is_none_or(|r| r.trim().is_empty()))
            || ledger.frozen_inputs.as_ref() != Some(&body.inputs)
            || ledger.plan_ids.as_ref() != Some(&body.original_ids)
            || self.hash != sha256_hex(&serde_json::to_vec(body).map_err(|e| fail(e.to_string()))?)
            || ledger.attempts.last().is_none_or(|a| {
                (!a.passed
                    && (ledger.status != ReviewStatus::Overridden
                        || !crate::review::critique_only(a)))
                    || a.artifact_hash != crate::review::artifact_hash(&body.value)
            })
        {
            return Err(fail("plan proposal differs from its accepted review"));
        }
        for (path, text) in [
            (crate::project::STATE, &body.original_state),
            (crate::project::IDS, &body.original_ids_source),
        ] {
            if ledger
                .metadata_inputs
                .get(path)
                .and_then(|t| t.split(':').next())
                != Some(sha256_hex(text.as_bytes()).as_str())
            {
                return Err(fail(
                    "proposal allocator or predecessor differs from reviewed metadata",
                ));
            }
        }
        let original_state =
            crate::state::StateFile::parse(crate::project::STATE, &body.original_state)?;
        if original_state.review.get(super::PLAN) != body.predecessor.as_ref()
            || body.context_metadata
                != ledger
                    .metadata_inputs
                    .iter()
                    .filter(|(p, _)| {
                        p.as_str() == crate::execution::HISTORY
                            || p.as_str() == crate::fsio::confined::inventory::KEY
                            || p.starts_with(".qboot/code/")
                    })
                    .map(|(p, h)| (p.clone(), h.clone()))
                    .collect()
        {
            return Err(fail("proposal predecessor metadata changed"));
        }
        let cards: crate::planning::artifacts::TaskCards =
            serde_json::from_value(body.value.clone()).map_err(|e| fail(e.to_string()))?;
        Ids::parse(crate::project::IDS, &body.original_ids_source)?.check_ranges()?;
        body.original_ids.check_ranges()?;
        body.original_ids
            .check_capacity("TASK", cards.tasks.len())?;
        let mut original = project.clone();
        original.ids = body.original_ids.clone();
        let changes = super::apply(&original, &cards);
        let expected: Vec<_> = changes
            .files
            .iter()
            .filter(|(p, _)| p.ends_with(".md"))
            .collect();
        if expected.len() != body.files.len()
            || !expected
                .iter()
                .zip(&body.files)
                .all(|((path, content), file)| path == &file.path && content == &file.content)
            || changes
                .files
                .iter()
                .find(|(p, _)| p == crate::project::IDS)
                .is_none_or(|(_, text)| {
                    Ids::parse(crate::project::IDS, text).ok().as_ref() != Some(&body.reserved_ids)
                })
        {
            return Err(fail("plan preview or reserved identifiers changed"));
        }
        Ok(())
    }

    pub fn encoded(&self) -> Result<Vec<u8>, CoreError> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| fail(e.to_string()))?;
        if bytes.len() > LIMIT {
            return Err(fail("plan proposal exceeds its storage budget"));
        }
        Ok(bytes)
    }
}

pub fn load(root: &Path, run: &str) -> Result<Envelope, CoreError> {
    let bytes = crate::fsio::read_project(root, &path(run), LIMIT)?
        .ok_or_else(|| fail("reviewed plan proposal is missing"))?;
    let proposal: Envelope = serde_json::from_slice(&bytes).map_err(|e| fail(e.to_string()))?;
    let ledger = crate::review::load_ledger(root, run)?;
    proposal.verify(&Project::load(root)?, &ledger)?;
    Ok(proposal)
}

pub fn current(root: &Path) -> Result<Option<Envelope>, CoreError> {
    let Some(bytes) = crate::fsio::read_project(root, KEY, 16 * 1024)? else {
        return Ok(None);
    };
    let pointer: Pointer = serde_json::from_slice(&bytes).map_err(|e| fail(e.to_string()))?;
    let proposal = load(root, &pointer.run_id)?;
    if proposal.hash != pointer.hash {
        return Err(fail("latest plan proposal pointer changed"));
    }
    Ok(Some(proposal))
}

pub fn approval(root: &Path, proposal: &Envelope) -> Result<Approval, CoreError> {
    let bytes =
        crate::fsio::read_project(root, &approval_path(&proposal.body.run_id), 1024 * 1024)?
            .ok_or_else(|| fail("plan proposal has not been approved"))?;
    let receipt: Approval = serde_json::from_slice(&bytes).map_err(|e| fail(e.to_string()))?;
    let archive =
        crate::fsio::read_project(root, &archive_path(&proposal.body.run_id), 1024 * 1024)?
            .ok_or_else(|| fail("plan predecessor archive is missing"))?;
    verify_receipt(proposal, &receipt, &archive)?;
    Ok(receipt)
}

fn json<T: Serialize>(value: &T) -> Result<String, CoreError> {
    serde_json::to_string_pretty(value).map_err(|e| fail(e.to_string()))
}
fn output(path: impl Into<String>, content: String) -> CodeFile {
    CodeFile {
        path: path.into(),
        content,
    }
}
fn state(text: &str) -> Result<crate::state::StateFile, CoreError> {
    Ok(crate::state::StateFile::parse(crate::project::STATE, text)?)
}

pub(crate) fn reservation_files(
    proposal: &Envelope,
    ledger: &Ledger,
) -> Result<Vec<CodeFile>, CoreError> {
    let mut state = state(&proposal.body.original_state)?;
    state.review.insert(
        KEY.into(),
        ReviewRecord {
            status: ledger.status,
            run_id: ledger.run_id.clone(),
            at: proposal.body.prepared_at.clone(),
            reason: proposal.body.review_reason.clone(),
        },
    );
    Ok(vec![
        output(crate::project::IDS, proposal.body.reserved_ids.write()),
        output(
            path(&ledger.run_id),
            String::from_utf8(proposal.encoded()?).map_err(|e| fail(e.to_string()))?,
        ),
        output(
            KEY,
            json(&Pointer {
                run_id: ledger.run_id.clone(),
                hash: proposal.hash.clone(),
            })?,
        ),
        output(
            crate::review::ledger_path(&ledger.run_id),
            toml::to_string(ledger).map_err(|e| fail(e.to_string()))?,
        ),
        output(
            crate::review::pending_path(&ledger.run_id),
            json(&proposal.body.value)? + "\n",
        ),
        output(
            crate::review::report_path(ledger),
            crate::review::report_markdown(ledger),
        ),
        output(crate::project::STATE, state.write()),
    ])
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchivedFile {
    pub observed_hex: Option<String>,
    pub observed_token: Option<String>,
    pub reviewed_sha256: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Archive {
    pub version: u32,
    pub predecessor: Option<ReviewRecord>,
    pub history_hex: Option<String>,
    pub files: BTreeMap<String, ArchivedFile>,
}
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}
fn unhex(text: &str) -> Result<Vec<u8>, CoreError> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return Err(fail("invalid archive encoding"));
    }
    (0..text.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&text[i..i + 2], 16).map_err(|_| fail("invalid archive encoding"))
        })
        .collect()
}
fn plan_path(path: &str) -> bool {
    path == super::PLAN
        || path
            .strip_prefix(&format!("{}/", super::TASKS))
            .and_then(|p| p.strip_suffix(".md"))
            .is_some_and(|id| crate::planning::numbered(id, "TASK-"))
}

pub(crate) fn archive(project: &Project, proposal: &Envelope) -> Result<Archive, CoreError> {
    let reviewed = match proposal.body.predecessor.as_ref() {
        Some(record) => {
            let ledger = crate::review::load_ledger(&project.root, &record.run_id)?;
            if ledger.run_id != record.run_id
                || ledger.kind != "task_cards"
                || !matches!(
                    ledger.status,
                    ReviewStatus::Accepted | ReviewStatus::Overridden
                )
            {
                return Err(fail("predecessor model review is invalid"));
            }
            if ledger.scope == SCOPE {
                load(&project.root, &record.run_id)?
                    .body
                    .files
                    .into_iter()
                    .map(|f| (f.path, sha256_hex(f.content.as_bytes())))
                    .collect()
            } else if ledger.scope == "sprint0" {
                ledger.frozen_hashes
            } else {
                return Err(fail("predecessor is not a Sprint 0 plan review"));
            }
        }
        None => BTreeMap::new(),
    };
    let paths: std::collections::BTreeSet<_> = proposal
        .body
        .inputs
        .files
        .keys()
        .chain(reviewed.keys())
        .filter(|p| plan_path(p))
        .cloned()
        .collect();
    let mut files = BTreeMap::new();
    let mut budget = 384 * 1024usize;
    for path in paths {
        let bytes = crate::fsio::read_project(&project.root, &path, budget)?;
        if let Some(bytes) = &bytes {
            budget = budget.saturating_sub(bytes.len());
        }
        files.insert(
            path.clone(),
            ArchivedFile {
                observed_hex: bytes.as_deref().map(hex),
                observed_token: proposal.body.inputs.files.get(&path).cloned(),
                reviewed_sha256: reviewed.get(&path).cloned(),
            },
        );
    }
    let history = crate::fsio::read_project(&project.root, crate::execution::HISTORY, budget)?;
    let archive = Archive {
        version: 1,
        predecessor: proposal.body.predecessor.clone(),
        history_hex: history.as_deref().map(hex),
        files,
    };
    if json(&archive)?.len() > 1024 * 1024 {
        return Err(fail("plan archive exceeds its storage budget"));
    }
    verify_archive(proposal, &archive)?;
    Ok(archive)
}
fn verify_archive(proposal: &Envelope, archive: &Archive) -> Result<(), CoreError> {
    if archive.version != 1
        || archive.predecessor != proposal.body.predecessor
        || proposal
            .body
            .inputs
            .files
            .keys()
            .filter(|p| plan_path(p))
            .any(|p| !archive.files.contains_key(p))
    {
        return Err(fail("plan archive predecessor or population changed"));
    }
    for (path, file) in &archive.files {
        if !plan_path(path) || file.observed_token.as_ref() != proposal.body.inputs.files.get(path)
        {
            return Err(fail("archive includes an unexpected source"));
        }
        match (&file.observed_hex, &file.observed_token) {
            (Some(text), Some(token))
                if token.split(':').next() == Some(sha256_hex(&unhex(text)?).as_str()) => {}
            (None, None) => {}
            _ => {
                return Err(fail(
                    "archived source differs from the observed predecessor",
                ));
            }
        }
    }
    let history_token = proposal
        .body
        .context_metadata
        .get(crate::execution::HISTORY)
        .map(String::as_str);
    match &archive.history_hex {
        Some(text)
            if history_token.and_then(|t| t.split(':').next())
                == Some(sha256_hex(&unhex(text)?).as_str()) => {}
        None if history_token == Some("absent") => {}
        _ => return Err(fail("archived execution history changed")),
    }
    Ok(())
}

pub(crate) fn activation_files(
    proposal: &Envelope,
    receipt: &Approval,
    base_state: &str,
    archive: &Archive,
) -> Result<Vec<CodeFile>, CoreError> {
    verify_archive(proposal, archive)?;
    let mut state = state(base_state)?;
    if state.review.get(super::PLAN) != proposal.body.predecessor.as_ref() {
        return Err(fail("active plan changed after proposal review"));
    }
    let record = ReviewRecord {
        status: ReviewStatus::Accepted,
        run_id: proposal.body.run_id.clone(),
        at: receipt.approved_at.clone(),
        reason: proposal.body.review_reason.clone(),
    };
    for file in &proposal.body.files {
        state.review.insert(file.path.clone(), record.clone());
    }
    state.project.sprint0_ready = false;
    let mut files = proposal.body.files.clone();
    files.extend([
        output(crate::project::STATE, state.write()),
        output(
            crate::execution::HISTORY,
            json(&crate::execution::History {
                plan_run: proposal.body.run_id.clone(),
                runs: Vec::new(),
                archive_hash: Some(receipt.archive_hash.clone()),
            })?,
        ),
        output(archive_path(&proposal.body.run_id), json(archive)?),
        output(approval_path(&proposal.body.run_id), json(receipt)?),
    ]);
    Ok(files)
}

/// The publication validator checks authority independently of the caller. Its
/// exact output population is reconstructed from the reviewed preview and receipt.
#[cfg(unix)]
pub(crate) fn validate_publication(
    root: &Path,
    authority: &crate::execution::publication::Authority,
    run: &str,
    before: &StageInputs,
    after: &StageInputs,
    context: &BTreeMap<String, String>,
    writes: &[(String, String, bool, String, String)],
) -> Result<(), CoreError> {
    use crate::execution::publication::Authority;
    let find = |path: &str| {
        writes
            .iter()
            .find(|w| w.0 == path)
            .map(|w| w.1.as_str())
            .ok_or_else(|| fail(format!("publication is missing {path}")))
    };
    let project = Project::load(root)?;
    let (proposal, expected, metadata, expected_after) = match authority {
        Authority::Proposal => {
            let proposal: Envelope =
                serde_json::from_str(find(&path(run))?).map_err(|e| fail(e.to_string()))?;
            let ledger: Ledger = toml::from_str(find(&crate::review::ledger_path(run))?)
                .map_err(|e| fail(e.to_string()))?;
            proposal.verify(&project, &ledger)?;
            let expected = reservation_files(&proposal, &ledger)?;
            (proposal, expected, ledger.metadata_inputs, before.clone())
        }
        Authority::Activation { state } => {
            let proposal = load(root, run)?;
            let receipt: Approval = serde_json::from_str(find(&approval_path(run))?)
                .map_err(|e| fail(e.to_string()))?;
            let archive: Archive =
                serde_json::from_str(find(&archive_path(run))?).map_err(|e| fail(e.to_string()))?;
            verify_receipt(&proposal, &receipt, find(&archive_path(run))?.as_bytes())?;
            let ledger = crate::review::load_ledger(root, run)?;
            if reservation_files(&proposal, &ledger)?
                .iter()
                .find(|f| f.path == crate::project::STATE)
                .is_none_or(|f| &f.content != state)
            {
                return Err(fail(
                    "activation workflow state differs from its reviewed reservation",
                ));
            }
            let expected = activation_files(&proposal, &receipt, state, &archive)?;
            let mut expected_after = before.clone();
            expected_after.files.extend(receipt.outputs.clone());
            (proposal, expected, receipt.context_metadata, expected_after)
        }
        Authority::Code => return Err(fail("incorrect plan publication authority")),
    };
    let base_state = match authority {
        Authority::Activation { state } => state.as_str(),
        _ => proposal.body.original_state.as_str(),
    };
    if proposal.body.run_id != run
        || &proposal.body.inputs != before
        || expected_after != *after
        || metadata
            .get(crate::project::STATE)
            .and_then(|t| t.split(':').next())
            != Some(sha256_hex(base_state.as_bytes()).as_str())
        || metadata
            .iter()
            .filter(|(p, _)| !writes.iter().any(|w| &w.0 == *p))
            .map(|(p, t)| (p.clone(), t.clone()))
            .collect::<BTreeMap<_, _>>()
            != *context
        || expected.len() != writes.len()
    {
        return Err(fail("plan publication inputs or output population changed"));
    }
    for file in expected {
        let write = writes
            .iter()
            .find(|w| w.0 == file.path)
            .ok_or_else(|| fail("plan publication destination missing"))?;
        let source = matches!(authority, Authority::Activation { .. })
            && proposal.body.files.iter().any(|f| f.path == file.path);
        if file.content != write.1
            || source != write.2
            || (!source && metadata.get(&file.path) != Some(&write.3))
            || (source && after.files.get(&file.path) != Some(&write.4))
        {
            return Err(fail(
                "plan publication differs from reviewed preview or approval",
            ));
        }
    }
    Ok(())
}

fn verify_receipt(
    proposal: &Envelope,
    receipt: &Approval,
    archive: &[u8],
) -> Result<(), CoreError> {
    if receipt.version != 1
        || receipt.run_id != proposal.body.run_id
        || receipt.proposal_hash != proposal.hash
        || receipt.archive_hash != sha256_hex(archive)
        || receipt.outputs.len() != proposal.body.files.len()
    {
        return Err(fail(
            "plan approval differs from reviewed preview or archive",
        ));
    }
    let archive: Archive = serde_json::from_slice(archive).map_err(|e| fail(e.to_string()))?;
    verify_archive(proposal, &archive)?;
    for file in &proposal.body.files {
        let mode = proposal
            .body
            .inputs
            .files
            .get(&file.path)
            .and_then(|t| t.rsplit_once(':'))
            .map_or("0", |(_, m)| m);
        if receipt.outputs.get(&file.path)
            != Some(&format!("{}:{mode}", sha256_hex(file.content.as_bytes())))
        {
            return Err(fail("approved plan output fingerprint changed"));
        }
    }
    Ok(())
}

pub(crate) fn approval_ready(project: &Project, proposal: &Envelope) -> Result<(), CoreError> {
    if crate::Layer::ALL
        .iter()
        .any(|&l| project.layer_state(l) != crate::LayerState::Approved)
        || !crate::gates::g11(project).0.passed
    {
        return Err(fail(
            "Approve all design layers before approving this plan.",
        ));
    }
    if !proposal.body.inputs.matches_fresh(&project.root) {
        return Err(fail(
            "The preview inputs changed. Generate and review a fresh proposal.",
        ));
    }
    crate::execution::publication::require_metadata(
        &project.root,
        &proposal.body.context_metadata,
    )?;
    if project.state.review.get(super::PLAN) != proposal.body.predecessor.as_ref()
        || project.state.review.get(KEY).is_none_or(|r| {
            r.run_id != proposal.body.run_id
                || !matches!(r.status, ReviewStatus::Accepted | ReviewStatus::Overridden)
        })
    {
        return Err(fail("The active plan or proposal review changed."));
    }
    let ledger = crate::review::load_ledger(&project.root, &proposal.body.run_id)?;
    let reserved_state = reservation_files(proposal, &ledger)?
        .into_iter()
        .find(|f| f.path == crate::project::STATE)
        .ok_or_else(|| fail("proposal state witness is missing"))?;
    let current_state = crate::fsio::read_project_text(&project.root, crate::project::STATE)?
        .ok_or_else(|| fail("project state is missing"))?;
    if current_state != reserved_state.content {
        return Err(fail(
            "Workflow state changed after review. Generate a fresh proposal.",
        ));
    }

    let ids = crate::fsio::confined::inspect(&project.root, crate::project::IDS, 1024 * 1024)?
        .ok_or_else(|| fail("Identifier reservations are missing."))?;
    let mode = ledger
        .metadata_inputs
        .get(crate::project::IDS)
        .and_then(|t| t.rsplit_once(':'))
        .map(|(_, m)| m)
        .ok_or_else(|| fail("Allocator witness is missing."))?;
    if crate::execution::publication::metadata_token(&ids)
        != format!(
            "{}:{mode}",
            sha256_hex(proposal.body.reserved_ids.write().as_bytes())
        )
    {
        return Err(fail(
            "Identifier reservations changed. Generate a fresh proposal.",
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PreviewFile {
    pub path: String,
    pub blocks: Vec<crate::blocks::DocBlock>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProposalView {
    pub run_id: String,
    pub hash: String,
    pub prepared_at: String,
    pub predecessor_run: Option<String>,
    pub approved: bool,
    pub blocked: Option<String>,
    pub files: Vec<PreviewFile>,
    pub reviews: Vec<crate::review::ReviewPanel>,
}
pub(crate) fn view(project: &Project) -> Result<Option<ProposalView>, CoreError> {
    let Some(proposal) = current(&project.root)? else {
        return Ok(None);
    };
    let approved = crate::fsio::read_project(
        &project.root,
        &approval_path(&proposal.body.run_id),
        1024 * 1024,
    )?
    .is_some();
    if approved {
        approval(&project.root, &proposal)?;
    }
    let blocked = if approved {
        None
    } else {
        approval_ready(project, &proposal)
            .err()
            .map(|e| e.to_string())
    };
    let mut files: Vec<_> = proposal
        .body
        .files
        .into_iter()
        .map(|f| PreviewFile {
            path: f.path,
            blocks: crate::blocks::parse(&f.content),
        })
        .collect();
    files.sort_by_key(|f| f.path != super::PLAN);
    Ok(Some(ProposalView {
        run_id: proposal.body.run_id.clone(),
        hash: proposal.hash,
        prepared_at: proposal.body.prepared_at,
        predecessor_run: proposal.body.predecessor.map(|r| r.run_id),
        approved,
        blocked,
        files,
        reviews: crate::review::panel(project, KEY).into_iter().collect(),
    }))
}
