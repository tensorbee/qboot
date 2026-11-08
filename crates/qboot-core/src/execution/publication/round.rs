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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftPublication {
    pub(crate) documents: Vec<String>,
    pub(crate) questions: Vec<String>,
    pub(crate) before_ids: String,
}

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    document: Option<DraftPublication>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    readiness: Option<crate::planning::readiness::Readiness>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    split: Option<crate::planning::split_inputs::SplitInputs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refinement: Option<crate::planning::refinement_inputs::RefinementInputs>,
    before_state: String,
    review: Ledger,
    value: Value,
    metadata: BTreeMap<String, String>,
    population: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    generation: Option<Transition>,
    writes: Vec<Write>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    removals: Vec<Removal>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Removal {
    path: String,
    before: Fingerprint,
    content: String,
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
pub(crate) fn inputs(
    project: &Project,
    run: &str,
    kind: &str,
    scope: &str,
) -> Result<BTreeMap<String, String>, CoreError> {
    let mut budget = ReadBudget::new(IO_BUDGET);
    let mut paths = vec![review::ledger_path(run), review::pending_path(run)];
    if generations::enabled(project)? {
        generations::require_current(project)?;
        paths.extend([generations::CHECKPOINT.into(), generations::JOURNAL.into()]);
    }
    if kind == "diagram_set" {
        let directory = match crate::planning::scope_story(scope) {
            Some(story) => crate::planning::wireframe_dir(story),
            None => crate::playback::dir(layer(scope)?),
        };
        if crate::planning::scope_story(scope).is_some() {
            let (_, readiness_metadata) =
                crate::planning::readiness::Readiness::capture(project, &mut budget)?;
            paths.extend(readiness_metadata.into_keys());
        }
        for old in crate::playback::diagrams_in(project, &directory) {
            let path = crate::playback::scoped_history_path(scope, &old.diagram.name, old.version);
            if budget.inspect(&project.root, &path)?.is_some() {
                return Err(refused(
                    "diagram history destination already exists; outside history is preserved",
                ));
            }
            paths.push(path);
        }
    }
    if matches!(kind, "test_list" | "task_cards") {
        let (_, refinement_metadata) =
            crate::planning::refinement_inputs::RefinementInputs::capture(
                project,
                scope,
                kind,
                &mut budget,
            )?;
        paths.extend(refinement_metadata.into_keys());
        let (_, readiness_metadata) =
            crate::planning::readiness::Readiness::capture(project, &mut budget)?;
        paths.extend(readiness_metadata.into_keys());
    }
    if kind == "story_set" {
        let (_, split_metadata) =
            crate::planning::split_inputs::SplitInputs::capture(project, &mut budget)?;
        paths.extend(split_metadata.into_keys());
    }
    if kind == "spec_draft" {
        for path in crate::gates::layer_documents(project, layer(scope)?) {
            let Some(file) = budget.inspect(&project.root, &path)? else {
                continue;
            };
            let text = std::str::from_utf8(&file.bytes).map_err(|e| refused(e.to_string()))?;
            let version = crate::drafting::version_of(text)
                .ok_or_else(|| refused("existing document has no supported version"))?;
            let history = crate::drafting::history_path(&path, version);
            if budget.inspect(&project.root, &history)?.is_some() {
                return Err(refused(
                    "document history destination already exists; outside history is preserved",
                ));
            }
            paths.push(history);
        }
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

#[allow(clippy::too_many_arguments)]
fn payloads(
    before: &StateFile,
    ledger: &Ledger,
    sources: Vec<CodeFile>,
    round: u32,
    created: &str,
    reason: Option<&str>,
    removals: &[Removal],
    operation: &str,
    document: Option<&DraftPublication>,
    readiness: Option<&crate::planning::readiness::Readiness>,
) -> Result<Vec<CodeFile>, CoreError> {
    let mut ledger = ledger.clone();
    if matches!(
        ledger.kind.as_str(),
        "question_framing" | "spec_draft" | "story_set"
    ) || readiness.is_some()
    {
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
        .filter(|f| {
            f.path.starts_with("docs/")
                || (matches!(
                    ledger.kind.as_str(),
                    "story_set" | "test_list" | "task_cards"
                ) && f.path.starts_with("backlog/"))
        })
        .map(|f| (f.path.clone(), sha256_hex(f.content.as_bytes())))
        .collect();
    ledger.removed_outputs = removals.iter().map(|r| r.path.clone()).collect();
    let mut state = before.clone();
    generations::advance_state(&mut state, operation)?;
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
    state.review.insert(ledger.artifact.clone(), record.clone());
    if let Some(document) = document {
        for path in &document.documents {
            state.review.insert(path.clone(), record.clone());
        }
        let layer = layer(&ledger.scope)?;
        if ledger.kind == "story_set" && state.get(layer).state == crate::LayerState::Interviewing {
            state.get_mut(layer).state = crate::workflow::transition(
                layer,
                crate::LayerState::Interviewing,
                crate::workflow::Trigger::CloseInterview { force: true },
                crate::workflow::Guards::default(),
            )
            .map_err(|e| refused(e.reason))?;
        }
        if ledger.kind != "story_set"
            && state.get(layer).state == crate::snapshot::LayerState::Drafting
            && readiness
                .map(|r| r.passes(&sources))
                .transpose()?
                .unwrap_or(true)
        {
            state.get_mut(layer).state = crate::workflow::transition(
                layer,
                crate::snapshot::LayerState::Drafting,
                if readiness.is_some() {
                    crate::workflow::Trigger::FinishRefinement
                } else {
                    crate::workflow::Trigger::ReviewAccepted
                },
                crate::workflow::Guards::default(),
            )
            .map_err(|e| refused(e.reason))?;
        }
    }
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
        if file.path.starts_with("docs/")
            || (matches!(
                ledger.kind.as_str(),
                "story_set" | "test_list" | "task_cards"
            ) && file.path.starts_with("backlog/"))
        {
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
    for removal in removals {
        state.project.artifact_writes.remove(&removal.path);
        state.project.artifact_removals.insert(removal.path.clone());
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
        changes: Changes,
        round: u32,
        created: String,
        reason: Option<String>,
        summary: Option<interview::RoundSummary>,
    ) -> Result<Self, CoreError> {
        Self::prepare_with_document(
            project, value, ledger, changes, round, created, reason, summary, None,
        )
    }

    pub(crate) fn prepare_document(
        project: &Project,
        value: Value,
        ledger: Ledger,
        changes: Changes,
        created: String,
        reason: Option<String>,
        document: DraftPublication,
    ) -> Result<Self, CoreError> {
        Self::prepare_with_document(
            project,
            value,
            ledger,
            changes,
            0,
            created,
            reason,
            None,
            Some(document),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_with_document(
        project: &Project,
        value: Value,
        ledger: Ledger,
        mut changes: Changes,
        round: u32,
        created: String,
        reason: Option<String>,
        summary: Option<interview::RoundSummary>,
        document: Option<DraftPublication>,
    ) -> Result<Self, CoreError> {
        if super::pending(&project.root)
            || project.catalogue.is_none()
            || (!matches!(
                ledger.kind.as_str(),
                "diagram_set" | "story_set" | "task_cards"
            ) && !changes.remove.is_empty())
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
        if let Some(document) = &document {
            let observed = budget
                .inspect(&project.root, IDS)?
                .ok_or_else(|| refused("document allocator baseline is missing"))?;
            if observed.bytes != document.before_ids.as_bytes()
                || metadata.get(IDS) != Some(&metadata_token(&observed))
                || crate::ids::Ids::parse(IDS, &document.before_ids)? != project.ids
            {
                return Err(refused(
                    "document allocation does not match its exact observed allocator",
                ));
            }
        }
        if state != project.state {
            return Err(refused(
                "loaded question-publication state differs from its bytes",
            ));
        }
        let mut removals = Vec::new();
        for path in std::mem::take(&mut changes.remove) {
            let actual = budget
                .inspect(&project.root, &path)?
                .ok_or_else(|| refused("diagram removal lost its original"))?;
            let token = metadata_token(&actual);
            if metadata.get(&path) != Some(&token)
                || project
                    .catalogue
                    .as_ref()
                    .and_then(|c| c.entry(&path))
                    .and_then(|e| e.expected_hash.as_ref())
                    != Some(&sha256_hex(&actual.bytes))
            {
                return Err(refused(
                    "diagram removal cannot adopt changed or unregistered originals",
                ));
            }
            let before = Fingerprint::of(&actual);
            removals.push(Removal {
                path,
                before,
                content: String::from_utf8(actual.bytes).map_err(|e| refused(e.to_string()))?,
            });
        }
        let readiness = if (ledger.kind == "diagram_set"
            && crate::planning::scope_story(&ledger.scope).is_some())
            || matches!(ledger.kind.as_str(), "test_list" | "task_cards")
        {
            let (readiness, _) =
                crate::planning::readiness::Readiness::capture(project, &mut budget)?;
            readiness.validate(&metadata)?;
            Some(readiness)
        } else {
            None
        };
        let split = if ledger.kind == "story_set" {
            let (split, _) =
                crate::planning::split_inputs::SplitInputs::capture(project, &mut budget)?;
            split.validate(&metadata)?;
            Some(split)
        } else {
            None
        };
        let refinement = if matches!(ledger.kind.as_str(), "test_list" | "task_cards") {
            let (inputs, _) = crate::planning::refinement_inputs::RefinementInputs::capture(
                project,
                &ledger.scope,
                &ledger.kind,
                &mut budget,
            )?;
            inputs.validate(&metadata, &state, &ledger.scope, &ledger.kind)?;
            Some(inputs)
        } else {
            None
        };
        let operation = generations::operation_id(&ledger)?;
        let generation = Prepared::capture(project, &ledger.scope, &operation, &mut changes)?;
        let sources: Vec<_> = changes
            .files
            .into_iter()
            .map(|(path, content)| CodeFile { path, content })
            .collect();
        let mut files = payloads(
            &state,
            &ledger,
            sources,
            round,
            &created,
            reason.as_deref(),
            &removals,
            &operation,
            document.as_ref(),
            readiness.as_ref(),
        )?;
        let drawings = if ledger.kind == "diagram_set" {
            let set: crate::playback::DiagramSet =
                serde_json::from_value(value.clone()).map_err(|e| refused(e.to_string()))?;
            Some(set.diagrams.into_iter().map(|d| d.name).collect::<Vec<_>>())
        } else {
            None
        };
        let generation = generation
            .map(|g| {
                g.finish(
                    &project.root,
                    &ledger,
                    &files,
                    summary.as_ref(),
                    drawings.as_deref(),
                    document.as_ref(),
                    &removals
                        .iter()
                        .map(|r| (r.path.clone(), r.content.clone()))
                        .collect(),
                )
            })
            .transpose()?;
        if let Some(generation) = &generation {
            files = generation.wrap(files)?;
        }
        for file in &files {
            let actual = budget.inspect(&project.root, &file.path)?;
            if actual.is_some()
                && (file.path.starts_with("docs/") || file.path.starts_with("backlog/"))
                && !project.registered_artifact(&file.path)
            {
                return Err(refused(format!(
                    "{} is an uploaded source. It cannot be overwritten by this review.",
                    file.path
                )));
            }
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
            .filter(|f| {
                f.path.starts_with("docs/")
                    || (matches!(
                        ledger.kind.as_str(),
                        "story_set" | "test_list" | "task_cards"
                    ) && f.path.starts_with("backlog/"))
            })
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
            &operation,
            files,
            &public,
            &metadata,
            &mut budget,
        )?;
        let intent = Self {
            run: operation,
            scope: ledger.scope.clone(),
            round,
            created,
            reason,
            summary,
            document,
            readiness,
            split,
            refinement,
            before_state,
            review: ledger,
            value,
            metadata,
            population,
            generation,
            writes,
            removals,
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
    pub(crate) fn write_at_checkpoint(&self, point: usize) -> Option<(&str, &str)> {
        let mut ordinal = 0;
        for write in &self.writes {
            if write.path == STATE {
                ordinal += self.removals.len();
            }
            ordinal += 1;
            if ordinal == point {
                return Some((&write.path, &write.content));
            }
        }
        None
    }
    pub(crate) fn removed_paths(&self) -> impl Iterator<Item = &str> {
        self.removals.iter().map(|r| r.path.as_str())
    }
    fn validate(&self) -> Result<(), CoreError> {
        layer(&self.scope)?;
        let analysis = self.review.kind == "answer_analysis";
        let framing = self.review.kind == "question_framing";
        let diagram = self.review.kind == "diagram_set";
        let document = self.review.kind == "spec_draft";
        let split = self.review.kind == "story_set";
        let refinement = matches!(self.review.kind.as_str(), "test_list" | "task_cards");
        let wireframe = diagram && crate::planning::scope_story(&self.scope).is_some();
        let artifact = interview::round_path(&self.scope, self.round);
        let artifact = if refinement {
            let story = crate::planning::scope_story(&self.scope)
                .ok_or_else(|| refused("Select a real story for this refinement."))?;
            if self.review.kind == "test_list" {
                crate::planning::tests_key(story)
            } else {
                crate::planning::tasks_key(story)
            }
        } else if split {
            if self.scope != "backlog" {
                return Err(refused(
                    "Story splitting needs the backlog interview scope.",
                ));
            }
            crate::planning::STORE.into()
        } else if document {
            if crate::planning::scope_story(&self.scope).is_some() {
                return Err(refused("document publication needs a real layer scope"));
            }
            crate::gates::draft_key(layer(&self.scope)?)
                .ok_or_else(|| refused("this layer has no document artifact"))?
                .into()
        } else if diagram {
            if let Some(story) = crate::planning::scope_story(&self.scope) {
                crate::planning::wireframe_dir(story)
            } else {
                crate::playback::dir(layer(&self.scope)?)
            }
        } else if framing {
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
            || (self.round == 0
                && !analysis
                && !framing
                && !diagram
                && !document
                && !split
                && !refinement)
            || self.round > 10000
            || self.metadata.len() > 4096
            || self.population.len() > 4096
            || !matches!(
                self.review.kind.as_str(),
                "question_batch"
                    | "answer_analysis"
                    | "question_framing"
                    | "diagram_set"
                    | "spec_draft"
                    | "story_set"
                    | "test_list"
                    | "task_cards"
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
            || (document || wireframe || split || refinement) != self.document.is_some()
            || split != self.split.is_some()
            || refinement != self.refinement.is_some()
            || (wireframe || refinement) != self.readiness.is_some()
            || analysis != self.summary.is_some()
            || self.summary.as_ref().is_some_and(|s| s.round != self.round)
            || self.review.scope != self.scope
            || generations::operation_id(&self.review)? != self.run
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
        if let Some(readiness) = &self.readiness {
            readiness.validate(&self.metadata)?;
        }
        if (wireframe || refinement)
            && !matches!(
                before.get(Layer::Backlog).state,
                crate::LayerState::Drafting | crate::LayerState::Review
            )
        {
            return Err(refused(
                "Start backlog refinement before saving story diagrams, tests or task cards.",
            ));
        }
        if let Some(inputs) = &self.split {
            inputs.validate(&self.metadata)?;
            if !matches!(
                before.get(Layer::Backlog).state,
                crate::LayerState::Interviewing | crate::LayerState::Playback
            ) {
                return Err(refused(
                    "Story splitting requires a current backlog interview or playback.",
                ));
            }
        }
        if let Some(inputs) = &self.refinement {
            inputs.validate(&self.metadata, &before, &self.scope, &self.review.kind)?;
        }
        let writes: BTreeSet<_> = self.writes.iter().map(|w| w.path.as_str()).collect();
        let mut removed = BTreeSet::new();
        if self.writes.len() + self.removals.len() > 256 {
            return Err(refused(
                "question publication population exceeds its action budget",
            ));
        }
        for removal in &self.removals {
            confined::validate_relative_path(&removal.path)?;
            if (!diagram && !split && self.review.kind != "task_cards")
                || !removed.insert(&removal.path)
                || writes.contains(removal.path.as_str())
                || removal.before.mode > 0o777
                || removal.content.len() > LIMIT
                || removal.before.sha256 != sha256_hex(removal.content.as_bytes())
                || self.metadata.get(&removal.path) != Some(&removal.before.metadata_token())
                || before.project.artifact_writes.get(&removal.path) != Some(&removal.before.sha256)
            {
                return Err(refused("invalid or unowned frozen diagram removal"));
            }
        }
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
        let mut allowed = if refinement {
            self.refinement_paths()?
        } else if split {
            self.story_paths()?
        } else if document {
            self.document_paths()?
        } else if diagram {
            self.diagram_paths()?
        } else {
            source_paths(&self.scope, self.round, &self.review.kind, &self.run)
        };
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
            if (framing || document || wireframe || split || refinement)
                && source.path == review::pending_path(&self.review.run_id)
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
            &self.removals,
            &self.run,
            self.document.as_ref(),
            self.readiness.as_ref(),
        )?;
        if let Some(generation) = &self.generation {
            let removed: BTreeMap<_, _> = self
                .removals
                .iter()
                .map(|r| (r.path.clone(), r.before.sha256.clone()))
                .collect();
            if generation.document() != self.document.as_ref() {
                return Err(refused(
                    "generation document outcome differs from its frozen parent transition",
                ));
            }
            if generation.removed_outputs() != &removed {
                return Err(refused(
                    "generation removed originals differ from the frozen transition",
                ));
            }
            let drawings = if diagram {
                let set: crate::playback::DiagramSet = serde_json::from_value(self.value.clone())
                    .map_err(|e| refused(e.to_string()))?;
                Some(set.diagrams.into_iter().map(|d| d.name).collect::<Vec<_>>())
            } else {
                None
            };
            if generation.diagrams() != drawings.as_deref() {
                return Err(refused(
                    "generation diagram names differ from their frozen reviewed outcome",
                ));
            }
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

    fn question_groups(
        &self,
        prompts: &[crate::playback::DiagramNewQuestion],
        origin: &str,
        producer: Option<&str>,
        before_ids: &str,
        expected_questions: &[String],
    ) -> Result<(crate::ids::Ids, bool), CoreError> {
        self.question_groups_after_ids(
            prompts,
            origin,
            producer,
            before_ids,
            expected_questions,
            None,
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn question_groups_after_ids(
        &self,
        prompts: &[crate::playback::DiagramNewQuestion],
        origin: &str,
        producer: Option<&str>,
        before_ids: &str,
        expected_questions: &[String],
        initial: Option<crate::ids::Ids>,
    ) -> Result<(crate::ids::Ids, bool), CoreError> {
        if self.metadata.get(IDS).and_then(|s| s.split(':').next())
            != Some(sha256_hex(before_ids.as_bytes()).as_str())
        {
            return Err(refused(
                "document allocator baseline differs from its source witness",
            ));
        }
        let mut ids = initial.unwrap_or(crate::ids::Ids::parse(IDS, before_ids)?);
        let findings: Vec<_> = self
            .review
            .attempts
            .last()
            .filter(|_| self.reason.is_none())
            .into_iter()
            .flat_map(|a| a.findings.iter().filter(|f| f.asks()))
            .collect();
        ids.check_capacity(
            &format!("Q-{}", interview::code(&self.scope)),
            prompts
                .len()
                .checked_add(findings.len())
                .ok_or_else(|| refused("Question allocation count overflow."))?,
        )?;
        let mut authored = Vec::new();
        for _ in prompts {
            authored.push(ids.next(&format!("Q-{}", interview::code(&self.scope))));
        }
        let mut reviewed = Vec::new();
        for finding in &findings {
            let prompt = finding
                .question_prompt
                .as_ref()
                .ok_or_else(|| refused("document finding has no complete operator question"))?;
            if !crate::operator_question::check(
                &serde_json::to_value(prompt).map_err(|e| refused(e.to_string()))?,
                "",
            )
            .is_empty()
            {
                return Err(refused("document finding question is not fully framed"));
            }
            reviewed.push(ids.next(&format!("Q-{}", interview::code(&self.scope))));
        }
        if authored != expected_questions {
            return Err(refused(
                "document outcome questions differ from the actual allocator",
            ));
        }
        let question_file = self
            .writes
            .iter()
            .find(|w| w.path == QUESTIONS)
            .ok_or_else(|| refused("document canonical question snapshot is missing"))?;
        let questions: stores::Questions = stores::parse(QUESTIONS, &question_file.content)?;
        for (id, prompt) in authored.iter().zip(prompts) {
            let row = questions
                .items
                .iter()
                .find(|q| &q.id == id)
                .ok_or_else(|| refused("authored document question is missing"))?;
            if row.origin != origin
                || producer.is_some_and(|p| {
                    row.extra.get("producer").and_then(toml::Value::as_str) != Some(p)
                })
                || row.text != prompt.question
                || row.options != prompt.options
                || row.proposed_default != prompt.proposed_default
                || row.why
                    != crate::operator_question::canonical_why(
                        &prompt.why,
                        &prompt.recommendation_reason,
                    )
            {
                return Err(refused(
                    "authored document question differs from its real producer",
                ));
            }
        }
        let attempt = self
            .review
            .attempts
            .last()
            .ok_or_else(|| refused("document has no actual review attempt"))?;
        for (id, finding) in reviewed.iter().zip(&findings) {
            let row = questions
                .items
                .iter()
                .find(|q| &q.id == id)
                .ok_or_else(|| refused("review decision question is missing"))?;
            let prompt = finding
                .question_prompt
                .as_ref()
                .ok_or_else(|| refused("review decision prompt is missing"))?;
            let selection = sha256_hex(
                &serde_json::to_vec(&(
                    &self.review.artifact,
                    &self.review.run_id,
                    &attempt.artifact_hash,
                    finding,
                ))
                .map_err(|e| refused(e.to_string()))?,
            );
            if row.origin != "review"
                || row
                    .extra
                    .get("review_finding")
                    .and_then(toml::Value::as_str)
                    != Some(selection.as_str())
                || row
                    .extra
                    .get("review_source_run")
                    .and_then(toml::Value::as_str)
                    != Some(self.review.run_id.as_str())
                || row.text != prompt.question
                || row.options != prompt.options
                || row.proposed_default != prompt.proposed_default
                || row.why
                    != crate::operator_question::canonical_why(
                        &prompt.why,
                        &prompt.recommendation_reason,
                    )
            {
                return Err(refused(
                    "document decision question lost its actual verified finding",
                ));
            }
        }
        Ok((ids, !authored.is_empty() || !findings.is_empty()))
    }
    fn refinement_paths(&self) -> Result<BTreeSet<String>, CoreError> {
        let record = self
            .document
            .as_ref()
            .ok_or_else(|| refused("The refinement has no saved outcome."))?;
        let inputs = self
            .refinement
            .as_ref()
            .ok_or_else(|| refused("The refinement has no original inputs."))?;
        let mut ids = crate::ids::Ids::parse(IDS, &record.before_ids)?;
        let expected = inputs.documents(&self.value, &mut ids)?;
        let (ids, has_questions) = self.question_groups_after_ids(
            &[],
            "review",
            None,
            &record.before_ids,
            &record.questions,
            Some(ids),
        )?;
        let mut paths: BTreeSet<String> = [
            QUESTIONS.into(),
            IDS.into(),
            review::pending_path(&self.review.run_id),
        ]
        .into();
        let mut documents = Vec::new();
        for (path, text) in expected.files {
            if path == IDS {
                continue;
            }
            if self
                .writes
                .iter()
                .find(|w| w.path == path)
                .is_none_or(|w| w.content != text)
            {
                return Err(refused(
                    "The saved refinement differs from its reviewed candidate and original story.",
                ));
            }
            documents.push(path.clone());
            paths.insert(path);
        }
        if documents != record.documents {
            return Err(refused(
                "The refinement outcome differs from its actual authored files.",
            ));
        }
        let removed: BTreeSet<_> = self.removals.iter().map(|r| r.path.clone()).collect();
        if removed != expected.remove.into_iter().collect()
            || self
                .removals
                .iter()
                .any(|r| inputs.original(&r.path) != Some(r.content.as_str()))
        {
            return Err(refused(
                "The task removals differ from this story's original owned cards.",
            ));
        }
        if has_questions {
            paths.extend([
                "docs/questions.md".into(),
                interview::adhoc_path(&self.scope),
            ]);
        }
        let final_ids = self
            .writes
            .iter()
            .find(|w| w.path == IDS)
            .ok_or_else(|| refused("The refinement has no saved allocator."))?;
        if crate::ids::Ids::parse(IDS, &final_ids.content)? != ids {
            return Err(refused(
                "The saved allocator omits a task or review question.",
            ));
        }
        Ok(paths)
    }
    fn story_paths(&self) -> Result<BTreeSet<String>, CoreError> {
        let record = self
            .document
            .as_ref()
            .ok_or_else(|| refused("The story split has no saved outcome."))?;
        let inputs = self
            .split
            .as_ref()
            .ok_or_else(|| refused("The story split has no original story files."))?;
        let set: crate::planning::artifacts::StorySet =
            serde_json::from_value(self.value.clone()).map_err(|e| refused(e.to_string()))?;
        let mut ids = crate::ids::Ids::parse(IDS, &record.before_ids)?;
        let expected = inputs.documents(&set, &mut ids)?;
        let (ids, has_questions) = self.question_groups_after_ids(
            &set.new_questions,
            "review",
            None,
            &record.before_ids,
            &record.questions,
            Some(ids),
        )?;
        let mut paths: BTreeSet<String> = [
            QUESTIONS.into(),
            IDS.into(),
            review::pending_path(&self.review.run_id),
        ]
        .into();
        for (path, text) in expected.files {
            if self
                .writes
                .iter()
                .find(|w| w.path == path)
                .is_none_or(|w| w.content != text)
            {
                return Err(refused(
                    "The saved story files differ from the reviewed split and original human sections.",
                ));
            }
            paths.insert(path);
        }
        let removed: BTreeSet<_> = self.removals.iter().map(|r| r.path.clone()).collect();
        if removed != expected.remove.into_iter().collect()
            || self
                .removals
                .iter()
                .any(|r| inputs.original(&r.path) != Some(r.content.as_str()))
        {
            return Err(refused(
                "The removed stories differ from the original backlog.",
            ));
        }
        if has_questions {
            paths.extend([
                "docs/questions.md".into(),
                interview::adhoc_path(&self.scope),
            ]);
        }
        let actual_ids = self
            .writes
            .iter()
            .find(|w| w.path == IDS)
            .ok_or_else(|| refused("The story split has no saved allocator."))?;
        if crate::ids::Ids::parse(IDS, &actual_ids.content)? != ids {
            return Err(refused(
                "The saved IDs omit an epic, story or question from this split.",
            ));
        }
        let documents: Vec<_> = self
            .writes
            .iter()
            .filter(|w| {
                paths.contains(&w.path)
                    && w.path != review::pending_path(&self.review.run_id)
                    && (w.path.ends_with(".md") || w.path == crate::planning::STORE)
                    && (!set.new_questions.is_empty()
                        || (w.path != "docs/questions.md"
                            && w.path != interview::adhoc_path(&self.scope)))
            })
            .map(|w| w.path.clone())
            .collect();
        if documents != record.documents {
            return Err(refused(
                "The story split outcome differs from its saved files.",
            ));
        }
        Ok(paths)
    }
    fn document_paths(&self) -> Result<BTreeSet<String>, CoreError> {
        let record = self
            .document
            .as_ref()
            .ok_or_else(|| refused("document publication has no frozen outcome"))?;
        let draft: crate::docs::SpecDraft =
            serde_json::from_value(self.value.clone()).map_err(|e| refused(e.to_string()))?;
        let selected = layer(&self.scope)?;
        let before = StateFile::parse(STATE, &self.before_state)?;
        let (mut ids, has_questions) = self.question_groups(
            &draft.new_questions,
            "review",
            Some("spec-writer"),
            &record.before_ids,
            &record.questions,
        )?;
        let mut paths: BTreeSet<String> = [
            QUESTIONS.into(),
            IDS.into(),
            review::pending_path(&self.review.run_id),
        ]
        .into();
        if has_questions {
            paths.extend([
                "docs/questions.md".into(),
                interview::adhoc_path(&self.scope),
            ]);
        }
        let mut adr_ids = BTreeMap::new();
        for doc in draft.documents.iter().filter(|d| d.doc == "adr") {
            let slug = crate::drafting::slug(&doc.title);
            let old = self
                .metadata
                .iter()
                .filter(|(_, token)| token.as_str() != "absent")
                .find_map(|(path, token)| {
                    let name = path.strip_prefix("docs/adr/")?.strip_suffix(".md")?;
                    if name.get(9..) != Some(slug.as_str())
                        || before.project.artifact_writes.get(path).map(String::as_str)
                            != token.split(':').next()
                    {
                        return None;
                    }
                    let id = name.get(..8)?;
                    (crate::formats::trace::is_id(id) && id.starts_with("ADR-"))
                        .then(|| id.to_string())
                });
            let id = match old {
                Some(id) => id,
                None => {
                    ids.check_capacity("ADR", 1)?;
                    ids.next("ADR")
                }
            };
            adr_ids.insert(doc.title.clone(), id);
        }
        let mut documents = Vec::new();
        for doc in &draft.documents {
            let allowed = match selected {
                Layer::Vision => doc.doc == "vision",
                Layer::Architecture => matches!(doc.doc.as_str(), "architecture" | "adr"),
                Layer::Contracts => doc.doc == "glossary" || doc.doc.starts_with("contract:"),
                _ => false,
            };
            if !allowed {
                return Err(refused(
                    "document kind does not belong to this reviewed layer",
                ));
            }
            let path = crate::drafting::doc_path(doc, adr_ids.get(&doc.title).map(String::as_str));
            confined::validate_relative_path(&path)?;
            let current = self
                .writes
                .iter()
                .find(|w| w.path == path)
                .ok_or_else(|| refused("document output is missing"))?;
            let parsed = crate::formats::doc::DocFile::parse(
                &path,
                &current.content,
                crate::formats::doc::DocKind::Layer,
            )?;
            if parsed.attr("layer") != Some(self.scope.as_str()) {
                return Err(refused("document marker differs from the accepted scope"));
            }
            let version = crate::drafting::version_of(&current.content)
                .filter(|v| *v > 0)
                .ok_or_else(|| refused("document version is missing"))?;
            if self.metadata.get(&path).is_some_and(|t| t == "absent") {
                if version != 1 {
                    return Err(refused("new document starts with a noninitial version"));
                }
            } else {
                let previous = version
                    .checked_sub(1)
                    .filter(|v| *v > 0)
                    .ok_or_else(|| refused("existing document has no predecessor version"))?;
                let history = crate::drafting::history_path(&path, previous);
                let original = self
                    .writes
                    .iter()
                    .find(|w| w.path == history)
                    .ok_or_else(|| refused("document omitted its retained predecessor"))?;
                if self.metadata.get(&history).is_none_or(|t| t != "absent")
                    || self.metadata.get(&path).and_then(|t| t.split(':').next())
                        != Some(sha256_hex(original.content.as_bytes()).as_str())
                    || crate::drafting::version_of(&original.content) != Some(previous)
                {
                    return Err(refused(
                        "document predecessor differs from its witnessed original",
                    ));
                }
                paths.insert(history);
            }
            if !paths.insert(path.clone()) {
                return Err(refused("document producer repeats a canonical destination"));
            }
            documents.push(path);
        }
        if documents != record.documents {
            return Err(refused(
                "document outcome differs from the actual allocated document paths",
            ));
        }
        let final_ids = self
            .writes
            .iter()
            .find(|w| w.path == IDS)
            .ok_or_else(|| refused("document publication omitted its final allocator"))?;
        if crate::ids::Ids::parse(IDS, &final_ids.content)? != ids {
            return Err(refused(
                "document final allocator does not include all questions and ADRs",
            ));
        }
        Ok(paths)
    }
    fn diagram_paths(&self) -> Result<BTreeSet<String>, CoreError> {
        let set: crate::playback::DiagramSet =
            serde_json::from_value(self.value.clone()).map_err(|e| refused(e.to_string()))?;
        let story = crate::planning::scope_story(&self.scope);
        let directory = match story {
            Some(story) => crate::planning::wireframe_dir(story),
            None => crate::playback::dir(layer(&self.scope)?),
        };
        let mut paths: BTreeSet<String> =
            [QUESTIONS.into(), format!("{directory}/playback.toml")].into();
        let has_questions = if let Some(record) = self.document.as_ref().filter(|_| story.is_some())
        {
            let (ids, has_questions) = self.question_groups(
                &set.new_questions,
                "playback",
                None,
                &record.before_ids,
                &record.questions,
            )?;
            let final_ids = self
                .writes
                .iter()
                .find(|w| w.path == IDS)
                .ok_or_else(|| refused("wireframe allocator snapshot is missing"))?;
            if crate::ids::Ids::parse(IDS, &final_ids.content)? != ids {
                return Err(refused(
                    "wireframe allocator differs from all real question groups",
                ));
            }
            paths.insert(IDS.into());
            paths.insert(review::pending_path(&self.review.run_id));
            has_questions
        } else {
            !set.new_questions.is_empty()
        };
        if has_questions {
            paths.extend([
                IDS.into(),
                "docs/questions.md".into(),
                interview::adhoc_path(&self.scope),
            ]);
        }
        for diagram in &set.diagrams {
            let ir = format!("{directory}/{}.json", diagram.name);
            let output = self
                .writes
                .iter()
                .find(|w| w.path == ir)
                .ok_or_else(|| refused("diagram publication omitted an envelope"))?;
            let envelope: qboot_diagram::ir::Envelope =
                serde_json::from_str(&output.content).map_err(|e| refused(e.to_string()))?;
            if envelope.layer != self.scope
                || envelope.qboot_diagram != crate::playback::ENVELOPE_VERSION
                || envelope.version == 0
                || envelope.diagram.name != diagram.name
                || envelope.generated_by_call.as_deref()
                    != if story.is_some() {
                        Some(self.review.run_id.as_str())
                    } else {
                        self.review.attempts.last().map(|a| a.call_id.as_str())
                    }
                || (story.is_some()
                    && (diagram.kind != qboot_diagram::Kind::Wireframe
                        || !diagram.name.starts_with(&format!(
                            "{}-",
                            story.unwrap_or_default().to_lowercase()
                        ))))
            {
                return Err(refused(
                    "diagram envelope differs from its actual reviewed producer",
                ));
            }
            paths.insert(ir.clone());
            paths.insert(format!("{directory}/{}.txt", diagram.name));
            let notes = format!("{directory}/{}.notes.toml", diagram.name);
            if self.writes.iter().any(|w| w.path == notes) {
                paths.insert(notes);
            }
            if envelope.version == 1 {
                if self.metadata.get(&ir).is_none_or(|s| s != "absent") {
                    return Err(refused(
                        "first diagram version has an existing envelope baseline",
                    ));
                }
            } else {
                let history = crate::playback::scoped_history_path(
                    &self.scope,
                    &diagram.name,
                    envelope.version - 1,
                );
                if self.metadata.get(&history).is_none_or(|t| t != "absent") {
                    return Err(refused(
                        "diagram history cannot adopt a pre-existing destination",
                    ));
                }
                let archived = self
                    .writes
                    .iter()
                    .find(|w| w.path == history)
                    .ok_or_else(|| refused("diagram redraw omitted its retained predecessor"))?;
                if self.metadata.get(&ir).and_then(|s| s.split(':').next())
                    != Some(sha256_hex(archived.content.as_bytes()).as_str())
                {
                    return Err(refused(
                        "diagram predecessor differs from the witnessed original",
                    ));
                }
                let before: qboot_diagram::ir::Envelope =
                    serde_json::from_str(&archived.content).map_err(|e| refused(e.to_string()))?;
                if before.version.checked_add(1) != Some(envelope.version)
                    || before.layer != self.scope
                    || before.diagram.name != diagram.name
                {
                    return Err(refused(
                        "diagram version does not follow its retained predecessor",
                    ));
                }
                paths.insert(history);
            }
        }
        let current: BTreeSet<_> = set.diagrams.iter().map(|d| d.name.as_str()).collect();
        let mut deleted = BTreeSet::new();
        for removal in &self.removals {
            let name = removal
                .path
                .strip_prefix(&format!("{directory}/"))
                .and_then(|s| s.strip_suffix(".json"));
            if let Some(name) = name {
                if current.contains(name) {
                    return Err(refused("diagram cannot be written and dropped together"));
                }
                let original: qboot_diagram::ir::Envelope =
                    serde_json::from_str(&removal.content).map_err(|e| refused(e.to_string()))?;
                if original.layer != self.scope
                    || original.diagram.name != name
                    || original.version == 0
                {
                    return Err(refused(
                        "removed diagram original differs from its canonical identity",
                    ));
                }
                let text = format!("{directory}/{name}.txt");
                if !self.removals.iter().any(|r| r.path == text) {
                    return Err(refused("diagram drop omitted its text removal"));
                }
                let history =
                    crate::playback::scoped_history_path(&self.scope, name, original.version);
                if self.metadata.get(&history).is_none_or(|t| t != "absent")
                    || self
                        .writes
                        .iter()
                        .find(|w| w.path == history)
                        .is_none_or(|w| w.content != removal.content)
                {
                    return Err(refused(
                        "dropped diagram has no exact new retained predecessor",
                    ));
                }
                paths.insert(history);
                deleted.insert(removal.path.clone());
                deleted.insert(text);
            }
        }
        if deleted.len() != self.removals.len()
            || self.removals.iter().any(|r| !deleted.contains(&r.path))
        {
            return Err(refused(
                "diagram removal population is not complete canonical pairs",
            ));
        }
        if let Some(record) = self.document.as_ref().filter(|_| story.is_some()) {
            let documents: Vec<_> = self
                .writes
                .iter()
                .filter(|w| {
                    paths.contains(&w.path)
                        && (w.path.ends_with(".md") || w.path.ends_with(".json"))
                        && w.path != review::pending_path(&self.review.run_id)
                        && (!set.new_questions.is_empty()
                            || (w.path != "docs/questions.md"
                                && w.path != interview::adhoc_path(&self.scope)))
                })
                .map(|w| w.path.clone())
                .collect();
            if documents != record.documents {
                return Err(refused(
                    "wireframe outcome differs from its actual author-owned output population",
                ));
            }
        }
        Ok(paths)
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
                for removal in &self.removals {
                    if budget.inspect(root, &removal.path)?.is_some() {
                        return Err(refused(
                            "committed generation checkpoint precedes an unfinished removal",
                        ));
                    }
                }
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
        for removal in &self.removals {
            if budget
                .inspect(root, &removal.path)?
                .as_ref()
                .is_some_and(|f| Fingerprint::of(f) != removal.before)
            {
                return Err(refused(
                    "diagram removal target changed outside the recorded publication",
                ));
            }
        }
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
        let outputs: BTreeSet<_> = self
            .writes
            .iter()
            .map(|w| w.path.as_str())
            .chain(self.removals.iter().map(|r| r.path.as_str()))
            .collect();
        let mut population = None;
        for (path, expected) in &self.metadata {
            if path == confined::inventory::KEY {
                confined::inventory::require(root, expected)?;
                continue;
            }
            if outputs.contains(path.as_str()) {
                continue;
            }
            if path == "@files" || path.starts_with("@glob:") {
                if population.is_none() {
                    let mut current = confined::artifact_files(root)?;
                    current
                        .retain(|p| !outputs.contains(p.as_str()) || self.population.contains(p));
                    for removal in &self.removals {
                        if self.population.contains(&removal.path)
                            && !current.contains(&removal.path)
                        {
                            current.push(removal.path.clone());
                        }
                    }
                    current.sort();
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
        for removal in &self.removals {
            maximum_targets += budget
                .inspect(root, &removal.path)?
                .map_or(0, |f| f.bytes.len());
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
        let checks = needed.iter().filter(|&&needed| needed).count() + self.removals.len() + 1;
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
                for removal in &self.removals {
                    if budget
                        .inspect(root, &removal.path)?
                        .as_ref()
                        .map(Fingerprint::of)
                        .as_ref()
                        != Some(&removal.before)
                    {
                        return Err(refused(
                            "diagram original changed before its removal intent was installed",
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
        let mut point = 0;
        for (n, needed) in needed.into_iter().enumerate() {
            if self.writes[n].path == STATE {
                for removal in &self.removals {
                    self.compatible(root, &mut budget)?;
                    if let Some(actual) = budget.inspect(root, &removal.path)? {
                        if Fingerprint::of(&actual) != removal.before {
                            return Err(refused(
                                "diagram original changed immediately before removal",
                            ));
                        }
                        // Recheck after the complete population pass, directly before unlink.
                        if budget
                            .inspect(root, &removal.path)?
                            .as_ref()
                            .map(Fingerprint::of)
                            .as_ref()
                            != Some(&removal.before)
                        {
                            return Err(refused(
                                "diagram removal target changed during validation",
                            ));
                        }
                        confined::remove(root, &removal.path)?;
                    }
                    point += 1;
                    checkpoint(point)?;
                }
            }
            if needed {
                self.compatible(root, &mut budget)?;
                batch.publish(n, false, &mut budget)?;
            }
            point += 1;
            checkpoint(point)?;
        }
        self.compatible(root, &mut budget)?;
        checkpoint(point + 1)?;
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
        for removal in &self.removals {
            if budget.inspect(root, &removal.path)?.is_some() {
                return Err(refused("diagram removal changed before completion"));
            }
        }
        confined::remove(root, INTENT)?;
        batch.verify_and_cleanup(&mut budget)?;
        Ok(())
    }
}
