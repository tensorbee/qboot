//! Evidenced canonical membership and expected managed bytes. Legacy projects
//! retain their existing interpretation until explicitly migrated; corrupt or
//! missing authority in an activated project never selects that fallback.
mod hashes;
mod paths;
use crate::{
    error::CoreError,
    fsio, hash,
    init::receipt,
    project::STATE,
    review::{Ledger, ReviewStatus},
    snapshot::Layer,
    state::{StateFile, layer_key},
};
pub use hashes::valid_sha256;
pub use paths::valid_physical_path;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Canonical(Layer),
    System,
    Generated,
    Guidance,
}
#[derive(Debug, Clone)]
pub struct Entry {
    pub role: Role,
    pub expected_hash: Option<String>,
    pub retired: bool,
}
#[derive(Debug, Clone, Default)]
pub struct Catalogue {
    pub entries: BTreeMap<String, Entry>,
    pub metadata: BTreeMap<String, String>,
    authority_state: String,
}
fn fail(message: impl Into<String>) -> CoreError {
    CoreError::Refused(message.into())
}
fn authority_state(state: &StateFile) -> Result<String, CoreError> {
    let approved: Vec<_> = Layer::ALL
        .iter()
        .map(|&l| {
            let r = state.get(l);
            (
                layer_key(l),
                r.approved_hash,
                r.artifacts,
                r.artifact_hashes,
            )
        })
        .collect();
    Ok(hash::sha256_hex(
        &serde_json::to_vec(&(
            approved,
            &state.review,
            state.project.catalogue_version,
            state.project.knowledge_version,
            &state.project.artifact_writes,
            &state.project.artifact_removals,
        ))
        .map_err(|e| fail(e.to_string()))?,
    ))
}
fn system(path: &str) -> bool {
    matches!(
        path,
        "docs/requirements.toml" | "docs/assumptions.toml" | "docs/questions.toml"
    )
}
fn generated(path: &str) -> bool {
    matches!(
        path,
        "docs/intake.md" | "docs/requirements.md" | "docs/assumptions.md" | "docs/questions.md"
    ) || path.starts_with("docs/reports/")
        || path.ends_with("/coverage.md")
        || (path.starts_with("docs/diagrams/") && path.ends_with(".txt"))
}
fn canonical_layer(path: &str) -> Option<Layer> {
    let layer = crate::project::layer_of(path)?;
    (matches!(
        path,
        "docs/vision.md" | "docs/architecture.md" | "docs/glossary.md" | "backlog/backlog.toml"
    ) || (path.starts_with("docs/contracts/") && path.ends_with(".md"))
        || (path.starts_with("docs/adr/") && path.ends_with(".md"))
        || (path.starts_with("docs/diagrams/") && path.ends_with(".json"))
        || path.starts_with("backlog/stories/")
        || path.starts_with("backlog/tasks/")
        || path.starts_with("docs/interview/story/"))
    .then_some(layer)
}
fn role(path: &str) -> Role {
    if system(path) {
        Role::System
    } else if generated(path) {
        Role::Generated
    } else if let Some(layer) = canonical_layer(path) {
        Role::Canonical(layer)
    } else {
        Role::Guidance
    }
}
fn codes(layer: Layer) -> &'static [&'static str] {
    match layer {
        Layer::Vision => &["VIS"],
        Layer::Architecture => &["ARC"],
        Layer::Contracts => &["CON"],
        Layer::Backlog => &["BLG", "STY"],
    }
}
fn virtual_path(path: &str, layer: Layer) -> bool {
    path.split_once('#').is_some_and(|(p, c)| {
        matches!(p, hash::REQUIREMENTS | hash::ASSUMPTIONS) && codes(layer).contains(&c)
    })
}
impl Catalogue {
    /// The decision context, excluding only the review's own bookkeeping.
    pub(crate) fn review_context(state: &StateFile, ledger: &Ledger) -> Result<String, CoreError> {
        let report = crate::review::report_path(ledger);
        let reviews: BTreeMap<_, _> = state
            .review
            .iter()
            .filter(|(path, r)| {
                path.as_str() != ledger.artifact
                    && r.run_id != ledger.run_id
                    && !ledger.written_outputs.contains_key(*path)
                    && !ledger.removed_outputs.contains(*path)
            })
            .collect();
        let writes: BTreeMap<_, _> = state
            .project
            .artifact_writes
            .iter()
            .filter(|(path, _)| path.as_str() != report)
            .collect();
        Ok(hash::sha256_hex(
            &serde_json::to_vec(&(
                &state.layer,
                reviews,
                writes,
                &state.project.artifact_removals,
                state.project.catalogue_version,
                state.project.knowledge_version,
                &state.project.phase,
                state.project.sprint0_ready,
            ))
            .map_err(|e| fail(e.to_string()))?,
        ))
    }

    pub fn load(root: &Path, state: &StateFile) -> Result<Option<Self>, CoreError> {
        if state.project.catalogue_version.is_some_and(|v| v != 1) {
            return Err(fail("unknown artefact catalogue version"));
        }
        let init = receipt::load(root)?;
        let Some(init) = init else {
            return if state.project.catalogue_version.is_some() {
                Err(fail(
                    "initialization authority is missing; catalogue fallback is forbidden",
                ))
            } else {
                Ok(None)
            };
        };
        if init
            .body
            .created
            .contains_key(crate::knowledge::store::checkpoint::PATH)
            && state.project.knowledge_version != Some(1)
        {
            return Err(fail(
                "known document tracking authority is missing or unsupported",
            ));
        }
        let generation_anchor = init
            .body
            .created
            .contains_key(crate::knowledge::store::generations::CHECKPOINT)
            || init
                .body
                .created
                .contains_key(crate::knowledge::store::generations::JOURNAL);
        let generation_marker = state.project.extra.get("question_generation_version");
        if generation_anchor != generation_marker.is_some()
            || generation_marker.is_some_and(|v| v.as_integer() != Some(1))
        {
            return Err(fail(
                "known question-generation authority is missing or unsupported",
            ));
        }
        let mut result = Self {
            authority_state: authority_state(state)?,
            ..Default::default()
        };
        result.observe(root, receipt::PATH, receipt::LIMIT)?;
        result.require_observed_hash(receipt::PATH, &hash::sha256_hex(&init.encoded()?))?;
        for (path, expected) in init.created_hashes()? {
            result.insert(path, role(path), Some(expected.clone()), false)?;
        }
        // Recorded membership is checked against the explicit old population,
        // not a newly enumerated folder or the files currently present.
        for layer in Layer::ALL {
            let record = state.get(layer);
            let Some(approved) = record.approved_hash else {
                continue;
            };
            if record.artifacts.is_empty()
                || record.artifacts.len() > 4096
                || record.artifact_hashes.len() != record.artifacts.len()
            {
                return Err(fail("approved artefact population is missing or ambiguous"));
            }
            let mut members = record.artifacts.clone();
            members.sort();
            let mut seen = BTreeSet::new();
            let mut bytes = Vec::new();
            for path in &members {
                let digest = record
                    .artifact_hashes
                    .get(path)
                    .filter(|h| valid_sha256(h))
                    .ok_or_else(|| fail("approved member hash is missing or invalid"))?;
                if !seen.insert(path)
                    || !(virtual_path(path, layer)
                        || (valid_physical_path(path) && canonical_layer(path) == Some(layer)))
                {
                    return Err(fail("invalid or duplicate approved member"));
                }
                bytes.extend(path.as_bytes());
                bytes.push(0);
                bytes.extend(digest.as_bytes());
                bytes.push(b'\n');
                if !path.contains('#') {
                    result.insert(path, Role::Canonical(layer), Some(digest.clone()), false)?;
                }
            }
            if approved != format!("sha256:{}", hash::sha256_hex(&bytes)) {
                return Err(fail(
                    "approved artefact population does not match its recorded digest",
                ));
            }
        }
        let mut cache = BTreeMap::<String, Ledger>::new();
        let mut budget = 64 * 1024 * 1024usize;
        if state.review.len() > 8192 {
            return Err(fail("review ownership population exceeds its budget"));
        }
        for (path, record) in &state.review {
            if !cache.contains_key(&record.run_id) {
                if cache.len() >= 4096
                    || record.run_id.len() > 128
                    || !record
                        .run_id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                {
                    return Err(fail("review ownership identifier/population is invalid"));
                }
                let ledger_path = crate::review::ledger_path(&record.run_id);
                let bytes = fsio::require_project(root, &ledger_path, budget.min(4 * 1024 * 1024))?;
                budget = budget
                    .checked_sub(bytes.len())
                    .ok_or_else(|| fail("review ownership byte budget exceeded"))?;
                let ledger: Ledger =
                    toml::from_str(std::str::from_utf8(&bytes).map_err(|e| fail(e.to_string()))?)
                        .map_err(|e| fail(e.to_string()))?;
                if ledger.written_outputs.len() + ledger.removed_outputs.len() > 8192
                    || ledger
                        .removed_outputs
                        .windows(2)
                        .any(|pair| pair[0] >= pair[1])
                    || ledger
                        .written_outputs
                        .iter()
                        .any(|(path, hash)| !valid_physical_path(path) || !valid_sha256(hash))
                    || ledger.removed_outputs.iter().any(|path| {
                        !valid_physical_path(path) || ledger.written_outputs.contains_key(path)
                    })
                {
                    return Err(fail("reviewed write population is invalid or over budget"));
                }
                if ledger.run_id != record.run_id {
                    return Err(fail("review ownership ledger identity mismatch"));
                }
                result.observe(root, &ledger_path, 4 * 1024 * 1024)?;
                result.require_observed_hash(&ledger_path, &hash::sha256_hex(&bytes))?;
                let report = crate::review::report_path(&ledger);
                let report_hash =
                    hash::sha256_hex(crate::review::report_markdown(&ledger).as_bytes());
                result.insert(&report, Role::Generated, Some(report_hash), false)?;
                cache.insert(record.run_id.clone(), ledger);
            }
            let ledger = &cache[&record.run_id];
            if ledger.status != record.status {
                return Err(fail("review ownership status mismatch"));
            }
            if !matches!(
                record.status,
                ReviewStatus::Accepted | ReviewStatus::Overridden
            ) {
                continue;
            }
            if !matches!(
                ledger.kind.as_str(),
                "spec_draft"
                    | "diagram_set"
                    | "question_batch"
                    | "answer_analysis"
                    | "story_set"
                    | "wireframes"
                    | "test_list"
                    | "task_cards"
            ) {
                continue;
            }
            let expected = ledger.written_outputs.get(path);
            let retired = ledger.removed_outputs.binary_search(path).is_ok();
            if expected.is_none() && !retired {
                continue;
            }
            let assigned = role(path);
            if let Role::Canonical(layer) = assigned {
                let scope = ledger.scope.split(':').next().unwrap_or("");
                if scope != layer_key(layer) && !(scope == "story" && layer == Layer::Backlog) {
                    return Err(fail("review ownership layer/scope mismatch"));
                }
            }
            result.insert(path, assigned, expected.cloned(), retired)?;
        }
        if state.project.artifact_writes.len() > 8192 {
            return Err(fail("framework write population exceeds its budget"));
        }
        for (path, expected) in &state.project.artifact_writes {
            if !(path.starts_with("docs/")
                || path.starts_with("backlog/")
                || path.starts_with("sprints/"))
            {
                return Err(fail("framework write path is outside artefact roots"));
            }
            result.insert(path, role(path), Some(expected.clone()), false)?;
        }
        if state.project.artifact_removals.len() > 8192 {
            return Err(fail("framework removal population exceeds its budget"));
        }
        for path in &state.project.artifact_removals {
            if state.project.artifact_writes.contains_key(path) {
                return Err(fail("framework write/removal populations overlap"));
            }
            result.insert(path, role(path), None, true)?;
        }
        result.require_current(root, state)?;
        Ok(Some(result))
    }
    fn observe(&mut self, root: &Path, path: &str, limit: usize) -> Result<(), CoreError> {
        let file = fsio::confined::inspect(root, path, limit)?
            .ok_or_else(|| fail(format!("catalogue authority {path} is missing")))?;
        self.metadata.insert(
            path.into(),
            crate::execution::publication::metadata_token(&file),
        );
        Ok(())
    }
    fn require_observed_hash(&self, path: &str, hash: &str) -> Result<(), CoreError> {
        if self
            .metadata
            .get(path)
            .and_then(|token| token.split(':').next())
            != Some(hash)
        {
            return Err(fail(format!("{path} changed during catalogue loading")));
        }
        Ok(())
    }
    fn insert(
        &mut self,
        path: &str,
        role: Role,
        expected: Option<String>,
        retired: bool,
    ) -> Result<(), CoreError> {
        if !valid_physical_path(path)
            || expected.as_ref().is_some_and(|h| !valid_sha256(h))
            || self.entries.len() >= 8192
        {
            return Err(fail("invalid or over-budget catalogue entry"));
        }
        self.entries.insert(
            path.into(),
            Entry {
                role,
                expected_hash: expected,
                retired,
            },
        );
        Ok(())
    }
    pub fn require_current(&self, root: &Path, state: &StateFile) -> Result<(), CoreError> {
        if authority_state(state)? != self.authority_state {
            return Err(fail("catalogue authority state changed"));
        }
        crate::execution::publication::require_metadata(root, &self.metadata)?;
        let current = StateFile::parse(
            STATE,
            &fsio::read_project_text(root, STATE)?
                .ok_or_else(|| fail("catalogue state is missing"))?,
        )?;
        if authority_state(&current)? != self.authority_state {
            return Err(fail("catalogue approval or review pointers changed"));
        }
        Ok(())
    }
    pub fn layer_artifacts(&self, layer: Layer) -> Vec<String> {
        let mut members: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, entry)| !entry.retired && entry.role == Role::Canonical(layer))
            .map(|(path, _)| path.clone())
            .collect();
        for code in codes(layer) {
            for store in [hash::REQUIREMENTS, hash::ASSUMPTIONS] {
                members.push(format!("{store}#{code}"));
            }
        }
        members.sort();
        members.dedup();
        members
    }
    pub fn managed_hashes(&self) -> BTreeMap<String, String> {
        self.entries
            .iter()
            .filter(|(_, e)| !e.retired)
            .filter_map(|(p, e)| e.expected_hash.as_ref().map(|h| (p.clone(), h.clone())))
            .collect()
    }
    pub fn entry(&self, path: &str) -> Option<&Entry> {
        self.entries.get(path)
    }
}
