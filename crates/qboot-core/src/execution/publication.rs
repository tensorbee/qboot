//! A durable, bounded write intent. Payloads are complete and synced in private
//! storage before intent publication. Recovery never recaptures a new baseline.
pub(crate) mod batch;
pub(crate) mod round;
pub(crate) mod selected;
use super::{History, StageInputs};
use crate::{
    code_loop::CodeFile, error::CoreError, fsio::confined, hash::sha256_hex, project::Project,
};
use batch::{Batch, Fingerprint, ReadBudget, Write};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(crate) const INTENT: &str = ".qboot/execution/publication.json";
const LIMIT: usize = 32 * 1024 * 1024;
fn refused(message: impl Into<String>) -> CoreError {
    CoreError::Refused(message.into())
}
const METADATA_BUDGET: usize = 64 * 1024 * 1024;
fn inspect_metadata(
    root: &Path,
    path: &str,
    remaining: &mut usize,
) -> Result<Option<confined::Inspected>, CoreError> {
    let file = confined::inspect(root, path, LIMIT.min(*remaining))?;
    if let Some(file) = &file {
        *remaining = remaining.saturating_sub(file.bytes.len());
    }
    Ok(file)
}

// Legacy recovery keeps its previous population/per-file upper bound. This is
// not a default for new publication owners; they supply their own smaller quota.
fn legacy_batch_budget(count: usize) -> ReadBudget {
    ReadBudget::new(LIMIT.saturating_mul(count.saturating_add(3).saturating_pow(2)))
}

pub(crate) fn metadata_token(file: &confined::Inspected) -> String {
    Fingerprint::of(file).metadata_token()
}

/// Transient metadata versions used during one active author/review call. A
/// resumed call captures the new, explicitly resumed workflow state separately
/// from the immutable source/design witness.
pub(crate) fn metadata_inputs(
    project: &Project,
    run: &str,
    resume: Option<&crate::review::Ledger>,
) -> Result<BTreeMap<String, String>, CoreError> {
    let mut paths = vec![
        crate::project::STATE.to_string(),
        crate::project::IDS.to_string(),
        crate::sprint0::proposal::KEY.to_string(),
        super::HISTORY.to_string(),
        crate::review::ledger_path(run),
        crate::review::pending_path(run),
    ];
    paths.extend(
        crate::sprint0::task_ids(project)
            .iter()
            .map(|id| crate::code_loop::state_path(id)),
    );
    paths.extend(
        project
            .state
            .review
            .keys()
            .filter_map(|artifact| {
                artifact
                    .strip_prefix(&format!("{}/", crate::sprint0::TASKS))
                    .and_then(|p| p.strip_suffix(".md/tests"))
            })
            .filter(|id| crate::planning::numbered(id, "TASK-"))
            .map(crate::code_loop::state_path),
    );
    paths.sort();
    paths.dedup();
    if let Some(ledger) = resume {
        paths.push(crate::review::report_path(ledger));
    }
    if paths.len() > 4096 {
        return Err(refused("workflow metadata population exceeds its budget"));
    }
    let mut remaining = METADATA_BUDGET;
    paths
        .into_iter()
        .map(|path| {
            Ok((
                path.clone(),
                inspect_metadata(&project.root, &path, &mut remaining)?
                    .as_ref()
                    .map(metadata_token)
                    .unwrap_or_else(|| "absent".into()),
            ))
        })
        .collect()
}

pub(crate) fn require_metadata(
    root: &Path,
    inputs: &BTreeMap<String, String>,
) -> Result<(), CoreError> {
    if inputs.len() > 4096 {
        return Err(refused("workflow metadata population exceeds its budget"));
    }
    let mut remaining = METADATA_BUDGET;
    let mut population = None;
    for (path, expected) in inputs {
        if path == confined::inventory::KEY {
            confined::inventory::require(root, expected)?;
            continue;
        }
        if path == "@files" || path.starts_with("@glob:") {
            if population.is_none() {
                population = Some(confined::artifact_files(root)?);
            }
            if crate::context::observation::population(
                population.as_deref().unwrap_or_default(),
                path.strip_prefix("@glob:"),
            ) != *expected
            {
                return Err(refused("prompt file population changed during review"));
            }
            continue;
        }
        if inspect_metadata(root, path, &mut remaining)?
            .as_ref()
            .map(metadata_token)
            .unwrap_or_else(|| "absent".into())
            != *expected
        {
            return Err(refused(format!(
                "workflow metadata {path} changed during review"
            )));
        }
    }
    Ok(())
}
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Authority {
    #[default]
    Code,
    Proposal,
    Activation {
        state: String,
    },
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Intent {
    version: u32,
    #[serde(default)]
    authority: Authority,
    id: String,
    run: String,
    before: StageInputs,
    after: StageInputs,
    history: History,
    context_metadata: BTreeMap<String, String>,
    writes: Vec<Write>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    edit_originals: BTreeMap<String, String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    sha256: String,
    body: Intent,
}

pub(crate) fn pending(root: &Path) -> bool {
    !matches!(crate::fsio::read_project(root, INTENT, 1), Ok(None))
}

impl Intent {
    pub(crate) fn outputs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.writes
            .iter()
            .map(|w| (w.path.as_str(), w.content.as_str()))
    }
    pub(crate) fn prepare(
        root: &Path,
        stages: (StageInputs, StageInputs),
        run: &str,
        history: History,
        files: Vec<CodeFile>,
        sources: &BTreeSet<String>,
        metadata: &BTreeMap<String, String>,
    ) -> Result<Self, CoreError> {
        Self::prepare_with(
            root,
            stages,
            run,
            history,
            files,
            sources,
            metadata,
            Authority::Code,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_with(
        root: &Path,
        stages: (StageInputs, StageInputs),
        run: &str,
        history: History,
        files: Vec<CodeFile>,
        sources: &BTreeSet<String>,
        metadata: &BTreeMap<String, String>,
        authority: Authority,
    ) -> Result<Self, CoreError> {
        let (before, after) = stages;
        if pending(root) || files.is_empty() || files.len() > 256 || !before.matches_fresh(root) {
            return Err(refused(
                "publication is pending, too large, or its reviewed inputs changed",
            ));
        }
        let id = crate::review::new_run_id("publish");
        let edit_originals = if matches!(authority, Authority::Code) {
            let value_path = crate::review::pending_path(run);
            let value = files
                .iter()
                .find(|f| f.path == value_path)
                .ok_or_else(|| refused("code publication has no raw reviewed artifact"))?;
            let change: crate::code_loop::Change =
                serde_json::from_str(&value.content).map_err(|e| refused(e.to_string()))?;
            crate::code_loop::exact::originals(&Project::load(root)?, &change).map_err(refused)?
        } else {
            BTreeMap::new()
        };
        let mut budget = legacy_batch_budget(files.len());
        let writes = batch::stage(root, &id, files, sources, metadata, &mut budget)?;
        let unique: BTreeSet<_> = writes.iter().map(|item| item.path.clone()).collect();
        let intent = Self {
            version: 1,
            authority,
            id,
            run: run.into(),
            before,
            after,
            history,
            context_metadata: metadata
                .iter()
                .filter(|(path, _)| !unique.contains(*path))
                .map(|(path, token)| (path.clone(), token.clone()))
                .collect(),
            writes,
            edit_originals,
        };
        intent.validate(root)?;
        let batch = Batch::new(root, &intent.id, &intent.writes)?;
        intent.compatible(root, &batch, &mut budget)?;
        let bytes = intent.encode()?;
        confined::write_new(root, INTENT, &bytes, 0o600, None)?;
        Ok(intent)
    }

    fn encode(&self) -> Result<Vec<u8>, CoreError> {
        let body = serde_json::to_vec(self).map_err(|e| refused(e.to_string()))?;
        let value = serde_json::json!({"sha256": sha256_hex(&body), "body": self});
        let bytes = serde_json::to_vec(&value).map_err(|e| refused(e.to_string()))?;
        if bytes.len() > LIMIT {
            return Err(refused("publication intent exceeds its recovery budget"));
        }
        Ok(bytes)
    }

    pub(crate) fn load(root: &Path) -> Result<Option<Self>, CoreError> {
        let Some(bytes) = crate::fsio::read_project(root, INTENT, LIMIT)? else {
            return Ok(None);
        };
        let envelope: Envelope = serde_json::from_slice(&bytes)
            .map_err(|e| refused(format!("invalid publication intent: {e}")))?;
        let body = serde_json::to_vec(&envelope.body).map_err(|e| refused(e.to_string()))?;
        if envelope.sha256 != sha256_hex(&body) {
            return Err(refused("publication intent integrity check failed"));
        }
        envelope.body.validate(root)?;
        Ok(Some(envelope.body))
    }

    fn validate(&self, root: &Path) -> Result<(), CoreError> {
        Batch::new(root, &self.id, &self.writes)?;
        if self.version != 1
            || self.writes.is_empty()
            || self.writes.len() > 256
            || self.before.design != self.after.design
            || !self
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            || self.id.is_empty()
            || self.id.len() > 128
        {
            return Err(refused("publication intent header is invalid"));
        }
        let mut unique = BTreeSet::new();
        let mut bytes = 0usize;
        for (index, item) in self.writes.iter().enumerate() {
            crate::project::safe_join(root, &item.path)?;
            bytes = bytes.saturating_add(item.content.len());
            if !unique.insert(&item.path)
                || bytes > 24 * 1024 * 1024
                || item.payload != format!(".qboot/execution/staging/{}/{index}", self.id)
                || item.after.sha256 != sha256_hex(item.content.as_bytes())
                || item.after.mode > 0o777
                || (item.source
                    && self.before.files.get(&item.path)
                        != item.before.as_ref().map(Fingerprint::source_token).as_ref())
            {
                return Err(refused(
                    "publication destination or payload fingerprint is invalid",
                ));
            }
        }
        if !matches!(self.authority, Authority::Code) {
            if !self.edit_originals.is_empty() {
                return Err(refused("plan publication cannot carry code edit originals"));
            }
            return crate::sprint0::proposal::validate_publication(
                root,
                &self.authority,
                &self.run,
                &self.before,
                &self.after,
                &self.context_metadata,
                &self
                    .writes
                    .iter()
                    .map(|w| {
                        (
                            w.path.clone(),
                            w.content.clone(),
                            w.source,
                            w.before
                                .as_ref()
                                .map(Fingerprint::metadata_token)
                                .unwrap_or_else(|| "absent".into()),
                            w.after.source_token(),
                        )
                    })
                    .collect::<Vec<_>>(),
            );
        }
        let ledger_path = crate::review::ledger_path(&self.run);
        let record = self
            .writes
            .iter()
            .find(|w| w.path == ledger_path)
            .ok_or_else(|| refused("publication has no reviewed ledger"))?;
        let ledger: crate::review::Ledger =
            toml::from_str(&record.content).map_err(|e| refused(e.to_string()))?;
        let task = ledger
            .scope
            .strip_prefix("code:")
            .and_then(|s| s.split(':').next())
            .unwrap_or("");
        let context: BTreeMap<_, _> = ledger
            .metadata_inputs
            .iter()
            .filter(|(path, _)| !self.writes.iter().any(|w| &w.path == *path))
            .map(|(path, token)| (path.clone(), token.clone()))
            .collect();
        if context != self.context_metadata || context.len() > 4096 {
            return Err(refused(
                "publication context metadata population is incomplete",
            ));
        }
        if !crate::planning::numbered(task, "TASK-")
            || ledger.run_id != self.run
            || ledger.kind != "code_change"
            || ledger.status != crate::review::ReviewStatus::Accepted
            || ledger.frozen_inputs.as_ref() != Some(&self.before)
            || !matches!(
                ledger.scope.rsplit(':').next(),
                Some("tests" | "implementation")
            )
        {
            return Err(refused(
                "publication does not belong to an accepted code/test review",
            ));
        }
        let value_path = crate::review::pending_path(&self.run);
        let value = self
            .writes
            .iter()
            .find(|w| w.path == value_path)
            .ok_or_else(|| refused("publication has no reviewed artifact"))?;
        let value: serde_json::Value =
            serde_json::from_str(&value.content).map_err(|e| refused(e.to_string()))?;
        if ledger
            .attempts
            .last()
            .is_none_or(|a| !a.passed || a.artifact_hash != crate::review::artifact_hash(&value))
        {
            return Err(refused(
                "publication artifact differs from its accepted review",
            ));
        }
        let change: crate::code_loop::Change =
            serde_json::from_value(value).map_err(|e| refused(e.to_string()))?;
        let project = Project::load(root)?;
        let card = crate::sprint0::task(&project, task)
            .ok_or_else(|| refused("publication task is missing"))?;
        let resolved =
            crate::code_loop::exact::resolve_retained(&card, &change, &self.edit_originals)
                .map_err(refused)?;
        let allowed: BTreeSet<_> = card
            .files
            .iter()
            .map(|p| p.strip_prefix("new:").unwrap_or(p))
            .collect();
        let mut expected = self.before.clone();
        let mut unique = BTreeSet::new();
        let mut count = 0;
        for (index, item) in self.writes.iter().enumerate() {
            crate::project::safe_join(root, &item.path)?;
            if !unique.insert(&item.path)
                || item.payload != format!(".qboot/execution/staging/{}/{index}", self.id)
                || item.after.sha256 != sha256_hex(item.content.as_bytes())
                || item.after.mode > 0o777
            {
                return Err(refused(
                    "publication destination or payload fingerprint is invalid",
                ));
            }
            if item.source {
                count += 1;
                if crate::code_loop::protected_output(&item.path)
                    || item.path.starts_with('.')
                    || item.path == "qboot.toml"
                    || item.path.starts_with("docs/reports/")
                    || !allowed.contains(item.path.as_str())
                    || !resolved
                        .iter()
                        .any(|f| f.path == item.path && f.content == item.content)
                    || self.before.files.get(&item.path)
                        != item.before.as_ref().map(Fingerprint::source_token).as_ref()
                    || item.before.as_ref().is_some_and(|f| f.mode & 0o222 == 0)
                    || (crate::code_loop::exact::scope(&card)
                        .map_err(refused)?
                        .is_some()
                        && change.files.iter().any(|f| f.path == item.path)
                        && !crate::code_loop::test_file(&item.path)
                        && item.before.is_some())
                {
                    return Err(refused("publication source is outside the reviewed task"));
                }
                expected
                    .files
                    .insert(item.path.clone(), item.after.source_token());
            } else if item.path != crate::project::STATE
                && item.path != super::HISTORY
                && item.path != ledger_path
                && item.path != value_path
                && item.path != crate::review::report_path(&ledger)
                && !item
                    .path
                    .strip_prefix(".qboot/code/")
                    .and_then(|p| p.strip_suffix(".toml"))
                    .is_some_and(|id| {
                        crate::planning::numbered(id, "TASK-")
                            && crate::sprint0::task_ids(&project)
                                .iter()
                                .any(|task| task == id)
                    })
            {
                return Err(refused(
                    "publication metadata destination is not engine-owned",
                ));
            }
        }
        if resolved.is_empty()
            || count != resolved.len()
            || expected != self.after
            || change.dispute.is_some()
        {
            return Err(refused(
                "publication output population differs from its reviewed artifact",
            ));
        }
        Ok(())
    }

    fn compatible(
        &self,
        root: &Path,
        batch: &Batch<'_>,
        budget: &mut ReadBudget,
    ) -> Result<(), CoreError> {
        require_metadata(root, &self.context_metadata)?;
        let project = Project::load(root)?;
        if matches!(self.authority, Authority::Code)
            && super::replay_history(&project, &self.history)? != self.before
        {
            return Err(refused("publication predecessor changed"));
        }
        let mut current = StageInputs::capture(&project)?;
        batch.require_compatible(budget)?;
        for item in &self.writes {
            if item.source {
                match self.before.files.get(&item.path) {
                    Some(token) => {
                        current.files.insert(item.path.clone(), token.clone());
                    }
                    None => {
                        current.files.remove(&item.path);
                    }
                }
            }
        }
        if current != self.before {
            return Err(refused(
                "unrelated publication inputs changed; recovery stopped",
            ));
        }
        Ok(())
    }

    pub(crate) fn apply(
        &self,
        root: &Path,
        mut checkpoint: impl FnMut(usize) -> Result<(), CoreError>,
    ) -> Result<(), CoreError> {
        self.validate(root)?;
        let batch = Batch::new(root, &self.id, &self.writes)?;
        let mut budget = legacy_batch_budget(self.writes.len());
        self.compatible(root, &batch, &mut budget)?;
        checkpoint(0)?;
        for index in 0..self.writes.len() {
            self.compatible(root, &batch, &mut budget)?;
            batch.publish(index, true, &mut budget)?;
            checkpoint(index + 1)?;
        }
        if !self.after.matches_fresh(root) {
            return Err(refused("publication outputs changed before completion"));
        }
        batch.verify_and_cleanup(&mut budget)?;
        checkpoint(self.writes.len() + 1)?;
        let current = Self::load(root)?.ok_or_else(|| refused("publication intent disappeared"))?;
        if current.encode()? != self.encode()? {
            return Err(refused("publication intent changed during recovery"));
        }
        confined::remove(root, INTENT)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod wire_tests {
    use super::*;

    #[test]
    fn legacy_staged_write_encoding_preserves_exact_field_order_and_bytes() {
        let write = Write {
            path: "src/λ.rs".into(),
            payload: ".qboot/execution/staging/publish-1/0".into(),
            content: "one\n\"two\"".into(),
            source: true,
            before: Some(Fingerprint {
                sha256: "a".repeat(64),
                mode: 0o644,
            }),
            after: Fingerprint {
                sha256: "b".repeat(64),
                mode: 0o755,
            },
        };
        let expected = r#"{"path":"src/λ.rs","payload":".qboot/execution/staging/publish-1/0","content":"one\n\"two\"","source":true,"before":{"sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","mode":420},"after":{"sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","mode":493}}"#;
        assert_eq!(serde_json::to_string(&write).unwrap(), expected);
        let original: Write = serde_json::from_str(expected).unwrap();
        assert_eq!(serde_json::to_string(&original).unwrap(), expected);
    }
}
