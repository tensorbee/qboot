//! A reviewed interview has no approved-design/execution-plan authority. Its
//! complete frozen write batch uses the shared pending slot, not fabricated
//! Sprint 0 history. Optional anchored generation provenance is committed in the
//! same write batch; typed-answer activation is a separate operation.
use super::{
    INTENT,
    batch::{self, Batch, Fingerprint, ReadBudget, Write},
    metadata_token, refused,
};
use crate::{
    Layer,
    code_loop::CodeFile,
    error::CoreError,
    formats::{round::RoundFile, stores},
    fsio::confined,
    hash::sha256_hex,
    interview::{self, Changes},
    knowledge::catalogue::Catalogue,
    knowledge::store::generations::{self, Prepared, Transition},
    project::{IDS, Project, QUESTIONS, STATE},
    review::{self, Ledger, ReviewRecord, ReviewStatus},
    state::{StateFile, layer_key},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

const LIMIT: usize = 16 * 1024 * 1024;
const IO_BUDGET: usize = 128 * 1024 * 1024;
const TAG: &str = "reviewed_question_round_v1";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Intent {
    run: String,
    scope: String,
    round: u32,
    created: String,
    reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    summary: Option<interview::RoundSummary>,
    before_state: String,
    review: Ledger,
    value: Value,
    metadata: BTreeMap<String, String>,
    population: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    generation: Option<Transition>,
    writes: Vec<Write>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    publication_kind: String,
    sha256: String,
    body: Intent,
}

fn layer(scope: &str) -> Result<Layer, CoreError> {
    if let Some(id) = crate::planning::scope_story(scope) {
        return if crate::planning::numbered(id, "STORY-") {
            Ok(Layer::Backlog)
        } else {
            Err(refused("invalid question-publication story scope"))
        };
    }
    Layer::ALL
        .into_iter()
        .find(|&l| layer_key(l) == scope)
        .ok_or_else(|| refused("invalid question-publication layer"))
}
fn source_paths(scope: &str, round: u32, kind: &str, run: &str) -> BTreeSet<String> {
    if kind == "question_framing" {
        return [
            QUESTIONS.into(),
            "docs/questions.md".into(),
            IDS.into(),
            interview::adhoc_path(scope),
            review::pending_path(run),
        ]
        .into();
    }
    let mut paths: BTreeSet<String> = [
        crate::hash::REQUIREMENTS.into(),
        "docs/requirements.md".into(),
        crate::hash::ASSUMPTIONS.into(),
        "docs/assumptions.md".into(),
        QUESTIONS.into(),
        "docs/questions.md".into(),
        IDS.into(),
        interview::round_path(scope, round),
        interview::coverage_path(scope),
        format!("{}/coverage.md", interview::dir(scope)),
    ]
    .into();
    if kind == "answer_analysis" {
        paths.remove(&interview::round_path(scope, round));
    }
    paths
}

/// Pin private run destinations before the author starts. Public existing
/// outputs are already in the catalogue-bound input observations.
pub(crate) fn inputs(project: &Project, run: &str) -> Result<BTreeMap<String, String>, CoreError> {
    let mut budget = ReadBudget::new(IO_BUDGET);
    let mut paths = vec![review::ledger_path(run), review::pending_path(run)];
    if generations::enabled(project)? {
        generations::require_current(project)?;
        paths.extend([generations::CHECKPOINT.into(), generations::JOURNAL.into()]);
    }
    paths
        .into_iter()
        .map(|path| {
            let token = budget
                .inspect(&project.root, &path)?
                .as_ref()
                .map(metadata_token)
                .unwrap_or_else(|| "absent".into());
            Ok((path, token))
        })
        .collect()
}

fn payloads(
    before: &StateFile,
    ledger: &Ledger,
    sources: Vec<CodeFile>,
    round: u32,
    created: &str,
    reason: Option<&str>,
) -> Result<Vec<CodeFile>, CoreError> {
    let mut ledger = ledger.clone();
    if ledger.kind == "question_framing" {
        let path = review::pending_path(&ledger.run_id);
        let candidate = sources
            .iter()
            .find(|f| f.path == path)
            .ok_or_else(|| refused("framing publication omitted its retained candidate"))?;
        let token = ledger
            .metadata_inputs
            .get(&path)
            .ok_or_else(|| refused("framing publication has no witnessed candidate destination"))?;
        let mode = if token == "absent" {
            0o600
        } else {
            token
                .split_once(':')
                .and_then(|(_, mode)| u32::from_str_radix(mode, 8).ok())
                .filter(|mode| *mode <= 0o777)
                .ok_or_else(|| refused("invalid framing candidate metadata witness"))?
        };
        ledger.metadata_inputs.insert(
            path,
            Fingerprint {
                sha256: sha256_hex(candidate.content.as_bytes()),
                mode,
            }
            .metadata_token(),
        );
    }
    ledger.written_outputs = sources
        .iter()
        .filter(|f| f.path.starts_with("docs/"))
        .map(|f| (f.path.clone(), sha256_hex(f.content.as_bytes())))
        .collect();
    ledger.removed_outputs.clear();
    let mut state = before.clone();
    generations::advance_state(&mut state, &ledger.run_id)?;
    let record = ReviewRecord {
        status: ledger.status,
        run_id: ledger.run_id.clone(),
        at: created.into(),
        reason: reason.map(str::to_string),
    };
    for previous in state
        .review
        .values_mut()
        .filter(|r| r.run_id == ledger.run_id)
    {
        *previous = record.clone();
    }
    state.review.insert(ledger.artifact.clone(), record);
    let rec = state.get_mut(layer(&ledger.scope)?);
    if ledger.kind == "question_batch" {
        rec.rounds = round;
    }
    if ledger.kind != "question_framing" {
        rec.review_attempts = rec
            .review_attempts
            .max(u32::try_from(ledger.attempts.len()).unwrap_or(u32::MAX));
    }
    let mut files = sources;
    files.push(CodeFile {
        path: review::ledger_path(&ledger.run_id),
        content: toml::to_string(&ledger).map_err(|e| refused(e.to_string()))?,
    });
    files.push(CodeFile {
        path: review::report_path(&ledger),
        content: review::report_markdown(&ledger),
    });
    for file in &files {
        if file.path.starts_with("docs/") {
            state.project.artifact_removals.remove(&file.path);
            state
                .project
                .artifact_writes
                .insert(file.path.clone(), sha256_hex(file.content.as_bytes()));
        }
    }
    if state.project.artifact_writes.len() > 8192 {
        return Err(refused("framework write population exceeds its budget"));
    }
    state.refresh_phase();
    files.push(CodeFile {
        path: STATE.into(),
        content: state.write(),
    });
    Ok(files)
}

impl Intent {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare(
        project: &Project,
        value: Value,
        ledger: Ledger,
        mut changes: Changes,
        round: u32,
        created: String,
        reason: Option<String>,
        summary: Option<interview::RoundSummary>,
    ) -> Result<Self, CoreError> {
        if super::pending(&project.root)
            || project.catalogue.is_none()
            || !changes.remove.is_empty()
        {
            return Err(refused(
                "reviewed question publication needs current catalogue authority and no pending write",
            ));
        }
        crate::execution::require_current(&ledger, &project.root)?;
        let mut metadata = if ledger.publication_inputs.is_empty() {
            ledger.metadata_inputs.clone()
        } else {
            ledger.publication_inputs.clone()
        };
        let mut budget = ReadBudget::new(IO_BUDGET);
        let before = budget
            .inspect(&project.root, STATE)?
            .ok_or_else(|| refused("project state is missing"))?;
        if metadata.get(STATE) != Some(&metadata_token(&before)) {
            return Err(refused("question publication state changed"));
        }
        let before_state = String::from_utf8(before.bytes).map_err(|e| refused(e.to_string()))?;
        let state = StateFile::parse(STATE, &before_state)?;
        if state != project.state {
            return Err(refused(
                "loaded question-publication state differs from its bytes",
            ));
        }
        let generation = Prepared::capture(project, &ledger.scope, &ledger.run_id, &mut changes)?;
        let sources: Vec<_> = changes
            .files
            .into_iter()
            .map(|(path, content)| CodeFile { path, content })
            .collect();
        let mut files = payloads(&state, &ledger, sources, round, &created, reason.as_deref())?;
        let generation = generation
            .map(|g| g.finish(&project.root, &ledger, &files, summary.as_ref()))
            .transpose()?;
        if let Some(generation) = &generation {
            files = generation.wrap(files)?;
        }
        for file in &files {
            let actual = budget.inspect(&project.root, &file.path)?;
            let token = actual
                .as_ref()
                .map(metadata_token)
                .unwrap_or_else(|| "absent".into());
            if let Some(expected) = metadata.get(&file.path) {
                if expected != &token {
                    return Err(refused(format!(
                        "{} changed before question publication",
                        file.path
                    )));
                }
            } else if let Some(actual) = &actual
                && (!file.path.starts_with("docs/")
                    || project
                        .catalogue
                        .as_ref()
                        .and_then(|c| c.entry(&file.path))
                        .and_then(|e| e.expected_hash.as_ref())
                        != Some(&sha256_hex(&actual.bytes)))
            {
                return Err(refused(format!(
                    "{} is not an unchanged framework output",
                    file.path
                )));
            }
            metadata.insert(file.path.clone(), token);
        }
        let public = files
            .iter()
            .filter(|f| f.path.starts_with("docs/"))
            .map(|f| f.path.clone())
            .collect();
        let population = if metadata
            .keys()
            .any(|k| k == "@files" || k.starts_with("@glob:"))
        {
            confined::artifact_files(&project.root)?
        } else {
            vec![]
        };
        let writes = batch::stage(
            &project.root,
            &ledger.run_id,
            files,
            &public,
            &metadata,
            &mut budget,
        )?;
        let intent = Self {
            run: ledger.run_id.clone(),
            scope: ledger.scope.clone(),
            round,
            created,
            reason,
            summary,
            before_state,
            review: ledger,
            value,
            metadata,
            population,
            generation,
            writes,
        };
        intent.validate()?;
        intent.compatible(&project.root, &mut budget)?;
        Ok(intent)
    }

    pub(crate) fn outputs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.writes
            .iter()
            .map(|w| (w.path.as_str(), w.content.as_str()))
    }
    fn validate(&self) -> Result<(), CoreError> {
        layer(&self.scope)?;
        let analysis = self.review.kind == "answer_analysis";
        let framing = self.review.kind == "question_framing";
        let artifact = interview::round_path(&self.scope, self.round);
        let artifact = if framing {
            let key = self
                .review
                .artifact
                .strip_prefix(".qboot/question-framing/")
                .and_then(|p| p.strip_suffix(".json"))
                .filter(|id| crate::knowledge::catalogue::valid_sha256(id))
                .ok_or_else(|| refused("invalid framing artifact identity"))?;
            format!(".qboot/question-framing/{key}.json")
        } else if analysis {
            format!("{artifact}#analysis")
        } else {
            artifact
        };
        if self.run.is_empty()
            || self.run.len() > 128
            || !self
                .run
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            || (self.round == 0 && !analysis && !framing)
            || self.round > 10000
            || self.metadata.len() > 4096
            || self.population.len() > 4096
            || !matches!(
                self.review.kind.as_str(),
                "question_batch" | "answer_analysis" | "question_framing"
            )
            || (framing
                && (self.round != 0
                    || self.reason.is_some()
                    || self.review.status != ReviewStatus::Accepted
                    || !crate::operator_question::check(&self.value, "").is_empty()
                    || self
                        .review
                        .attempts
                        .last()
                        .is_none_or(|a| a.findings.iter().any(|f| f.asks() || f.blocks()))))
            || analysis != self.summary.is_some()
            || self.summary.as_ref().is_some_and(|s| s.round != self.round)
            || self.review.scope != self.scope
            || self.review.run_id != self.run
            || self.review.artifact != artifact
            || !matches!(
                self.review.status,
                ReviewStatus::Accepted | ReviewStatus::Overridden
            )
            || (self.review.status == ReviewStatus::Overridden
                && self.reason.as_ref().is_none_or(|r| r.trim().is_empty()))
            || self.review.attempts.last().is_none_or(|a| {
                a.artifact_hash != review::artifact_hash(&self.value)
                    || (self.review.status == ReviewStatus::Accepted && !a.passed)
            })
        {
            return Err(refused(
                "invalid reviewed-round identity or accepted candidate",
            ));
        }
        let before = StateFile::parse(STATE, &self.before_state)?;
        if before.project.catalogue_version != Some(1)
            || (before
                .project
                .extra
                .get("question_generation_version")
                .and_then(toml::Value::as_integer)
                == Some(1))
                != self.generation.is_some()
            || self.review.source_authority.as_deref()
                != Some(Catalogue::review_context(&before, &self.review)?.as_str())
        {
            return Err(refused("reviewed round lost its original source authority"));
        }
        let schema = qboot_model::SchemaStore::builtin().map_err(|e| refused(e.to_string()))?;
        if schema
            .validate(&self.review.kind, &self.value)
            .is_none_or(|i| !i.is_empty())
        {
            return Err(refused(
                "reviewed question batch no longer matches its schema",
            ));
        }
        let mut allowed = source_paths(&self.scope, self.round, &self.review.kind, &self.run);
        if self
            .writes
            .iter()
            .any(|w| w.path == interview::adhoc_path(&self.scope))
        {
            allowed.insert(interview::adhoc_path(&self.scope));
        }
        let sources: Vec<_> = self
            .writes
            .iter()
            .filter(|w| allowed.contains(&w.path))
            .map(|w| CodeFile {
                path: w.path.clone(),
                content: w.content.clone(),
            })
            .collect();
        if sources.len() != allowed.len()
            || sources
                .iter()
                .map(|f| &f.path)
                .collect::<BTreeSet<_>>()
                .len()
                != allowed.len()
        {
            return Err(refused(
                "reviewed round has an incomplete source population",
            ));
        }
        for source in &sources {
            if framing
                && source.path == review::pending_path(&self.run)
                && serde_json::from_str::<Value>(&source.content).ok().as_ref() != Some(&self.value)
            {
                return Err(refused(
                    "retained framing candidate differs from the accepted review",
                ));
            }
            if source.path == interview::round_path(&self.scope, self.round)
                || source.path == interview::adhoc_path(&self.scope)
            {
                let round = RoundFile::parse(&source.path, &source.content)?;
                let expected = if source.path == interview::adhoc_path(&self.scope) {
                    0
                } else {
                    self.round
                };
                if round.layer != self.scope || round.number != expected {
                    return Err(refused("reviewed round header differs from its scope"));
                }
            }
            if source.path == QUESTIONS {
                let _: stores::Questions = stores::parse(QUESTIONS, &source.content)?;
            }
        }
        let mut expected = payloads(
            &before,
            &self.review,
            sources,
            self.round,
            &self.created,
            self.reason.as_deref(),
        )?;
        if let Some(generation) = &self.generation {
            if generation.summary() != self.summary.as_ref() {
                return Err(refused(
                    "generation summary differs from its frozen analysis outcome",
                ));
            }
            generation.require_before_state(&before)?;
            for (path, hash) in generation.baselines()? {
                if self.metadata.get(&path).and_then(|t| t.split(':').next()) != Some(hash.as_str())
                {
                    return Err(refused(
                        "generation prefix differs from the witnessed publication baseline",
                    ));
                }
            }
            if !generation.matches_review(&self.review) {
                return Err(refused(
                    "generation operation differs from its reviewed candidate",
                ));
            }
            expected = generation.wrap(expected)?;
        }
        if expected.len() != self.writes.len()
            || expected
                .iter()
                .zip(&self.writes)
                .any(|(a, b)| a.path != b.path || a.content != b.content)
            || self.writes.iter().any(|w| {
                self.metadata.get(&w.path)
                    != Some(
                        &w.before
                            .as_ref()
                            .map(Fingerprint::metadata_token)
                            .unwrap_or_else(|| "absent".into()),
                    )
            })
        {
            return Err(refused(
                "reviewed round metadata or output population differs from its frozen transition",
            ));
        }
        let state = self
            .writes
            .iter()
            .find(|w| w.path == STATE)
            .ok_or_else(|| refused("round has no state output"))?;
        if state.before.as_ref().map(|f| f.sha256.as_str())
            != Some(sha256_hex(self.before_state.as_bytes()).as_str())
        {
            return Err(refused(
                "original round state differs from its recorded baseline",
            ));
        }
        Ok(())
    }
    fn compatible(&self, root: &Path, budget: &mut ReadBudget) -> Result<(), CoreError> {
        if let Some(generation) = &self.generation {
            generation.verify_retained(|path| {
                budget
                    .inspect(root, path)?
                    .map(|f| {
                        if path.starts_with(".qboot/knowledge/objects/") && f.mode != 0o600 {
                            return Err(refused("retained generation object mode changed"));
                        }
                        Ok(f.bytes)
                    })
                    .transpose()?
                    .ok_or_else(|| refused("required generation original is missing"))
            })?;
            let checkpoint = self
                .writes
                .iter()
                .find(|w| w.path == generations::CHECKPOINT)
                .ok_or_else(|| refused("generation checkpoint output is missing"))?;
            if budget
                .inspect(root, generations::CHECKPOINT)?
                .as_ref()
                .map(Fingerprint::of)
                .as_ref()
                == Some(&checkpoint.after)
            {
                for write in &self.writes {
                    if budget
                        .inspect(root, &write.path)?
                        .as_ref()
                        .map(Fingerprint::of)
                        .as_ref()
                        != Some(&write.after)
                    {
                        return Err(refused(
                            "committed generation checkpoint precedes an unfinished output",
                        ));
                    }
                }
            }
        }
        let batch = Batch::new(root, &self.run, &self.writes)?;
        batch.require_compatible(budget)?;
        // Check the entire retained population before any further rename. A
        // missing payload is legitimate only after that target reached its
        // recorded result; recovery never reconstructs private originals.
        for write in &self.writes {
            let target = budget
                .inspect(root, &write.path)?
                .as_ref()
                .map(Fingerprint::of);
            let payload = budget
                .inspect(root, &write.payload)?
                .as_ref()
                .map(Fingerprint::of);
            if payload.as_ref().is_some_and(|p| p != &write.after)
                || (target.as_ref() != Some(&write.after) && payload.as_ref() != Some(&write.after))
            {
                return Err(refused(
                    "required question publication payload is missing or changed",
                ));
            }
        }
        let outputs: BTreeSet<_> = self.writes.iter().map(|w| w.path.as_str()).collect();
        let mut population = None;
        for (path, expected) in &self.metadata {
            if outputs.contains(path.as_str()) {
                continue;
            }
            if path == "@files" || path.starts_with("@glob:") {
                if population.is_none() {
                    let mut current = confined::artifact_files(root)?;
                    current
                        .retain(|p| !outputs.contains(p.as_str()) || self.population.contains(p));
                    population = Some(current);
                }
                let pattern = path.strip_prefix("@glob:");
                if crate::context::observation::population(&self.population, pattern) != *expected
                    || crate::context::observation::population(
                        population.as_deref().unwrap_or_default(),
                        pattern,
                    ) != *expected
                {
                    return Err(refused("question publication source population changed"));
                }
            } else if budget
                .inspect(root, path)?
                .as_ref()
                .map(metadata_token)
                .unwrap_or_else(|| "absent".into())
                != *expected
            {
                return Err(refused(format!(
                    "question publication input {path} changed"
                )));
            }
        }
        Ok(())
    }
    /// Admit the complete remaining transition before installing an intent or
    /// renaming anything. Repeated input checks share the same cumulative quota.
    /// Targets already at their recorded result need no replayed write/check.
    fn admit_complete(
        &self,
        root: &Path,
        encoded_len: usize,
        budget: &mut ReadBudget,
    ) -> Result<Vec<bool>, CoreError> {
        let mut needed = Vec::with_capacity(self.writes.len());
        let mut maximum_targets = 0usize;
        let mut growth = 0usize;
        let mut after_bytes = 0usize;
        for write in &self.writes {
            let current = budget.inspect(root, &write.path)?;
            let size = current.as_ref().map_or(0, |f| f.bytes.len());
            let maximum = size.max(write.content.len());
            maximum_targets += maximum;
            growth += maximum - size;
            after_bytes += write.content.len();
            needed.push(current.as_ref().map(Fingerprint::of).as_ref() != Some(&write.after));
        }
        let before = budget.remaining();
        self.compatible(root, budget)?;
        let measured = before - budget.remaining();
        // Compatibility reads targets twice, plus the generation checkpoint.
        // Its after-checkpoint state additionally checks every final target.
        // Payload consumption only decreases the measured read population.
        let compatibility = measured
            .checked_add(growth.saturating_mul(3))
            .and_then(|n| {
                n.checked_add(if self.generation.is_some() {
                    maximum_targets
                } else {
                    0
                })
            });
        let checks = needed.iter().filter(|&&needed| needed).count() + 1;
        let required = compatibility
            .and_then(|n| n.checked_mul(checks))
            // Each write reads its target twice and its payload once. Final
            // verification/cleanup reads targets twice and retained payloads.
            .and_then(|n| n.checked_add(maximum_targets.saturating_mul(2)))
            .and_then(|n| n.checked_add(after_bytes.saturating_mul(4)))
            // Include the bounded dispatcher read during writable reopening.
            .and_then(|n| n.checked_add(encoded_len));
        if required.is_none_or(|n| n > budget.remaining()) {
            return Err(refused(
                "complete interview publication exceeds its remaining read budget; no further files were written",
            ));
        }
        Ok(needed)
    }
    pub(crate) fn load(root: &Path) -> Result<Option<Self>, CoreError> {
        // Preserve the existing 32 MiB legacy envelope admission before dispatch.
        let Some(file) = confined::inspect(root, INTENT, super::LIMIT)? else {
            return Ok(None);
        };
        Self::decode(root, &file.bytes)
    }
    fn decode(root: &Path, bytes: &[u8]) -> Result<Option<Self>, CoreError> {
        let value: Value = serde_json::from_slice(bytes).map_err(|e| refused(e.to_string()))?;
        if value.get("publication_kind").and_then(Value::as_str) != Some(TAG) {
            return Ok(None);
        }
        if bytes.len() > LIMIT {
            return Err(refused("reviewed question intent exceeds its byte budget"));
        }
        let envelope: Envelope =
            serde_json::from_value(value).map_err(|e| refused(e.to_string()))?;
        let bytes = serde_json::to_vec(&envelope.body).map_err(|e| refused(e.to_string()))?;
        if sha256_hex(&bytes) != envelope.sha256 {
            return Err(refused("reviewed question intent digest changed"));
        }
        envelope.body.validate()?;
        Batch::new(root, &envelope.body.run, &envelope.body.writes)?;
        Ok(Some(envelope.body))
    }
    pub(crate) fn apply(
        &self,
        root: &Path,
        mut checkpoint: impl FnMut(usize) -> Result<(), CoreError>,
    ) -> Result<(), CoreError> {
        self.validate()?;
        let mut budget = ReadBudget::new(IO_BUDGET);
        let body = serde_json::to_vec(self).map_err(|e| refused(e.to_string()))?;
        let encoded = serde_json::to_vec(
            &serde_json::json!({"publication_kind":TAG,"sha256":sha256_hex(&body),"body":self}),
        )
        .map_err(|e| refused(e.to_string()))?;
        if encoded.len() > LIMIT {
            return Err(refused("reviewed round intent exceeds its storage budget"));
        }
        let needed = match budget.inspect(root, INTENT)? {
            None => {
                // Before a durable intent exists there can be no legitimate
                // partial publication. Matching after-bytes from elsewhere do
                // not grant permission to adopt them.
                for write in &self.writes {
                    if budget
                        .inspect(root, &write.path)?
                        .as_ref()
                        .map(Fingerprint::of)
                        != write.before
                    {
                        return Err(refused(
                            "question output changed before its intent was installed",
                        ));
                    }
                }
                let needed = self.admit_complete(root, encoded.len(), &mut budget)?;
                confined::write_new(root, INTENT, &encoded, 0o600, None)?;
                needed
            }
            Some(file) => {
                // Decode the same bytes already charged to this read budget.
                let other = Self::decode(root, &file.bytes)?
                    .ok_or_else(|| refused("another publication owns the pending slot"))?;
                if serde_json::to_vec(&other).map_err(|e| refused(e.to_string()))? != body
                    || file.bytes != encoded
                {
                    return Err(refused("pending question publication differs"));
                }
                self.admit_complete(root, encoded.len(), &mut budget)?
            }
        };
        checkpoint(0)?;
        let batch = Batch::new(root, &self.run, &self.writes)?;
        for (n, needed) in needed.into_iter().enumerate() {
            if needed {
                self.compatible(root, &mut budget)?;
                batch.publish(n, false, &mut budget)?;
            }
            checkpoint(n + 1)?;
        }
        self.compatible(root, &mut budget)?;
        checkpoint(self.writes.len() + 1)?;
        // Verify all after tokens before unlinking the durable recovery point.
        for write in &self.writes {
            if budget
                .inspect(root, &write.path)?
                .as_ref()
                .map(Fingerprint::of)
                .as_ref()
                != Some(&write.after)
            {
                return Err(refused("question output changed before completion"));
            }
        }
        confined::remove(root, INTENT)?;
        batch.verify_and_cleanup(&mut budget)?;
        Ok(())
    }
}
