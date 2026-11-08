//! Recoverable framework selection of a complete verified review question.
use super::{
    INTENT,
    batch::{self, Batch, Fingerprint, ReadBudget, Write},
    metadata_token, refused,
};
use crate::{
    code_loop::CodeFile,
    error::CoreError,
    formats::{
        round::{NewQuestion, RoundFile},
        stores,
    },
    fsio::confined,
    hash::sha256_hex,
    ids::Ids,
    interview,
    knowledge::{
        selection::{self, Binding, Origin},
        store::generations::{self, Prepared, Transition},
    },
    project::{IDS, Project, QUESTIONS, STATE},
    state::StateFile,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
const TAG: &str = "selected_finding_question_v1";
const LIMIT: usize = 16 * 1024 * 1024;
const IO_BUDGET: usize = 128 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Intent {
    run: String,
    created: String,
    binding: Binding,
    origin: Origin,
    inputs: BTreeMap<String, Option<String>>,
    metadata: BTreeMap<String, String>,
    population: Vec<String>,
    generation: Transition,
    writes: Vec<Write>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    publication_kind: String,
    sha256: String,
    body: Intent,
}

fn round_paths(state: &StateFile, scope: &str) -> BTreeSet<String> {
    let prefix = format!("{}/round-", interview::dir(scope));
    state
        .project
        .artifact_writes
        .keys()
        .filter(|p| {
            p.starts_with(&prefix)
                && p.ends_with(".md")
                && !state.project.artifact_removals.contains(*p)
        })
        .cloned()
        .collect()
}
fn input_paths(state: &StateFile, scope: &str) -> BTreeSet<String> {
    let mut paths = round_paths(state, scope);
    paths.extend([
        QUESTIONS.into(),
        IDS.into(),
        STATE.into(),
        interview::adhoc_path(scope),
    ]);
    paths
}
fn read_input<'a>(
    inputs: &'a BTreeMap<String, Option<String>>,
    path: &str,
) -> Result<&'a str, CoreError> {
    inputs
        .get(path)
        .and_then(Option::as_deref)
        .ok_or_else(|| refused("A selected question lost a required original."))
}

fn expected(
    binding: &Binding,
    inputs: &BTreeMap<String, Option<String>>,
    created: &str,
) -> Result<interview::Changes, CoreError> {
    let state = StateFile::parse(STATE, read_input(inputs, STATE)?)?;
    if input_paths(&state, &binding.scope) != inputs.keys().cloned().collect() {
        return Err(refused(
            "The selected question is missing original subjects.",
        ));
    }
    let mut round = 0;
    for path in round_paths(&state, &binding.scope) {
        let r = RoundFile::parse(&path, read_input(inputs, &path)?)?;
        if r.layer != binding.scope
            || r.number == 0
            || interview::round_path(&binding.scope, r.number) != path
        {
            return Err(refused(
                "A selected question's original round is malformed.",
            ));
        }
        round = round.max(r.number);
    }
    let mut ids = Ids::parse(IDS, read_input(inputs, IDS)?)?;
    let prefix = format!("Q-{}", interview::code(&binding.scope));
    if ids.high_water.get(&prefix).copied().unwrap_or(0) >= 999 {
        return Err(refused("Question IDs are exhausted for this scope."));
    }
    let id = ids.next(&prefix);
    let prompt = binding
        .finding
        .question_prompt
        .as_ref()
        .ok_or_else(|| refused("The selected question has incomplete framing."))?;
    let q = NewQuestion {
        id: id.clone(),
        category: binding.finding.lens.trim().to_lowercase(),
        priority: 1,
        text: prompt.question.clone(),
        why: crate::operator_question::canonical_why(&prompt.why, &prompt.recommendation_reason),
        default: prompt.proposed_default.clone(),
        options: prompt.options.clone(),
        blocks: Vec::new(),
        answer: String::new(),
    };
    let path = interview::adhoc_path(&binding.scope);
    let text = if let Some(text) = inputs.get(&path).and_then(Option::as_deref) {
        let mut r = RoundFile::parse(&path, text)?;
        if r.layer != binding.scope || r.number != 0 {
            return Err(refused(
                "The selected question has a malformed original answer location.",
            ));
        }
        r.append(std::slice::from_ref(&q)).map_err(refused)?;
        r.write()
    } else {
        crate::formats::round::render(
            &interview::title(&binding.scope),
            &binding.scope,
            0,
            created,
            std::slice::from_ref(&q),
        )
    };
    let mut questions: stores::Questions =
        stores::parse(QUESTIONS, read_input(inputs, QUESTIONS)?)?;
    let (layer, story) = crate::planning::scope_parts(&binding.scope);
    let mut extra = stores::Extra::new();
    extra.insert("review_finding".into(), binding.selection_key()?.into());
    extra.insert(
        "review_source_run".into(),
        binding.source_run.clone().into(),
    );
    questions.items.push(stores::Question {
        id: id.clone(),
        layer: layer.into(),
        story: story.into(),
        round,
        category: q.category,
        priority: 1,
        text: q.text,
        why: q.why,
        proposed_default: q.default,
        options: q.options,
        blocks: Vec::new(),
        mandatory: false,
        origin: "review".into(),
        status: "open".into(),
        answer_ref: format!("{path}#{id}"),
        extra,
    });
    Ok(interview::Changes {
        files: vec![
            (path, text),
            (QUESTIONS.into(), stores::write(&questions)),
            (
                "docs/questions.md".into(),
                crate::formats::views::questions(&questions),
            ),
            (IDS.into(), ids.write()),
        ],
        remove: Vec::new(),
    })
}
fn final_state(before: &StateFile, files: &[CodeFile], run: &str) -> Result<String, CoreError> {
    let mut state = before.clone();
    generations::advance_state(&mut state, run)?;
    for file in files.iter().filter(|f| f.path.starts_with("docs/")) {
        state.project.artifact_removals.remove(&file.path);
        state
            .project
            .artifact_writes
            .insert(file.path.clone(), sha256_hex(file.content.as_bytes()));
    }
    if state.project.artifact_writes.len() > 8192 {
        return Err(refused("Framework write population exceeds its limit."));
    }
    Ok(state.write())
}
impl Intent {
    pub(crate) fn prepare(
        project: &Project,
        mut binding: Binding,
        created: String,
    ) -> Result<Self, CoreError> {
        let mut budget = ReadBudget::new(IO_BUDGET);
        let candidate_path = crate::review::pending_path(&binding.source_run);
        if let Some(candidate) = budget.inspect(&project.root, &candidate_path)? {
            let value: Value =
                serde_json::from_slice(&candidate.bytes).map_err(|e| refused(e.to_string()))?;
            if crate::review::artifact_hash(&value) != binding.attempt_hash {
                return Err(refused("The selected source candidate changed."));
            }
            if binding
                .metadata
                .get(&candidate_path)
                .is_some_and(|old| old != &metadata_token(&candidate))
            {
                return Err(refused(
                    "The observed selected source candidate changed before saving.",
                ));
            }
            binding
                .metadata
                .insert(candidate_path.clone(), metadata_token(&candidate));
            binding.documents.insert(
                candidate_path,
                String::from_utf8(candidate.bytes).map_err(|e| refused(e.to_string()))?,
            );
        } else {
            if binding.documents.contains_key(&candidate_path)
                || binding
                    .metadata
                    .get(&candidate_path)
                    .is_some_and(|old| old != "absent")
            {
                return Err(refused("The selected source candidate disappeared."));
            }
            binding.metadata.insert(candidate_path, "absent".into());
        }
        let mut metadata = binding.metadata.clone();
        let mut inputs = BTreeMap::new();
        let population = confined::artifact_files(&project.root)?;
        if population.len() > 32768 {
            return Err(refused(
                "The selected-question file population exceeds its limit.",
            ));
        }
        for path in input_paths(&project.state, &binding.scope) {
            let file = budget.inspect(&project.root, &path)?;
            if file.is_some() && path.starts_with("docs/") && !project.registered_artifact(&path) {
                return Err(refused(
                    "An uploaded source cannot become a selected-question write target.",
                ));
            }
            let token = file
                .as_ref()
                .map(metadata_token)
                .unwrap_or_else(|| "absent".into());
            if metadata.get(&path).is_some_and(|old| *old != token) {
                return Err(refused("A selected source changed before saving."));
            }
            metadata.insert(path.clone(), token);
            inputs.insert(
                path,
                file.map(|f| String::from_utf8(f.bytes).map_err(|e| refused(e.to_string())))
                    .transpose()?,
            );
        }
        if inputs.len() > 64
            || inputs.values().flatten().map(String::len).sum::<usize>() > 8 * 1024 * 1024
        {
            return Err(refused("Selected-question originals exceed their limit."));
        }
        let before = StateFile::parse(STATE, read_input(&inputs, STATE)?)?;
        if before != project.state || Ids::parse(IDS, read_input(&inputs, IDS)?)? != project.ids {
            return Err(refused("Reload before selecting this question."));
        }
        let ledger_path = crate::review::ledger_path(&binding.source_run);
        let file = budget
            .inspect(&project.root, &ledger_path)?
            .ok_or_else(|| refused("The source review is missing."))?;
        if metadata.get(&ledger_path) != Some(&metadata_token(&file)) {
            return Err(refused(
                "The source review changed before selecting this question.",
            ));
        }
        let ledger = String::from_utf8(file.bytes).map_err(|e| refused(e.to_string()))?;
        let origin =
            generations::retain_selection(project, &binding, &ledger, read_input(&inputs, STATE)?)?;
        let run = origin.operation();
        // Check ID headroom before calling the legacy renderer's infallible allocator.
        expected(&binding, &inputs, &created)?;
        let prompt = binding
            .finding
            .question_prompt
            .as_ref()
            .ok_or_else(|| refused("The selected question has no prompt."))?;
        let mut changes = selection::question_changes(project, &binding, prompt, None, &created)?;
        let prepared = Prepared::capture(project, &binding.scope, &run, &mut changes)?
            .ok_or_else(|| refused("Selected-question generation is not enabled."))?;
        let mut files: Vec<_> = changes
            .files
            .into_iter()
            .map(|(path, content)| CodeFile { path, content })
            .collect();
        files.push(CodeFile {
            path: STATE.into(),
            content: final_state(&before, &files, &run)?,
        });
        let generation = prepared.finish_selection(&project.root, &origin, &binding, &files)?;
        files = generation.wrap(files)?;
        for file in &files {
            let current = budget.inspect(&project.root, &file.path)?;
            let token = current
                .as_ref()
                .map(metadata_token)
                .unwrap_or_else(|| "absent".into());
            if metadata.get(&file.path).is_some_and(|old| *old != token) {
                return Err(refused("A selected-question target changed before saving."));
            }
            metadata.insert(file.path.clone(), token);
        }
        let public = files
            .iter()
            .filter(|f| f.path.starts_with("docs/"))
            .map(|f| f.path.clone())
            .collect();
        let writes = batch::stage(&project.root, &run, files, &public, &metadata, &mut budget)?;
        let intent = Self {
            run,
            created,
            binding,
            origin,
            inputs,
            metadata,
            population,
            generation,
            writes,
        };
        intent.validate()?;
        Ok(intent)
    }
    pub(crate) fn scope(&self) -> &str {
        &self.binding.scope
    }
    pub(crate) fn outputs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.writes
            .iter()
            .map(|w| (w.path.as_str(), w.content.as_str()))
    }
    fn files(&self) -> Vec<CodeFile> {
        self.writes
            .iter()
            .filter(|w| {
                !matches!(
                    w.path.as_str(),
                    generations::JOURNAL | generations::CHECKPOINT
                )
            })
            .map(|w| CodeFile {
                path: w.path.clone(),
                content: w.content.clone(),
            })
            .collect()
    }
    fn validate(&self) -> Result<(), CoreError> {
        if sha256_hex(&serde_json::to_vec(&self.binding).map_err(|e| refused(e.to_string()))?)
            != self.origin.binding
            || self.run != self.origin.operation()
            || self.generation.selection() != Some(&self.origin)
            || self.binding.selection_key()? != self.origin.selection
            || self.inputs.len() > 64
            || self
                .inputs
                .values()
                .flatten()
                .map(String::len)
                .sum::<usize>()
                > 8 * 1024 * 1024
            || self.metadata.len() > 4096
            || self.population.len() > 32768
            || self.population.windows(2).any(|p| p[0] >= p[1])
        {
            return Err(refused(
                "Invalid selected-finding publication identity or population.",
            ));
        }
        let before = StateFile::parse(STATE, read_input(&self.inputs, STATE)?)?;
        if sha256_hex(read_input(&self.inputs, STATE)?.as_bytes()) != self.origin.before_state {
            return Err(refused(
                "The selected-question state original differs from its source.",
            ));
        }
        for (path, content) in &self.inputs {
            let expected = content.as_ref().map(|s| sha256_hex(s.as_bytes()));
            let token = self
                .metadata
                .get(path)
                .ok_or_else(|| refused("A selected-question source witness is missing."))?;
            if expected.as_deref()
                != if token == "absent" {
                    None
                } else {
                    token.split(':').next()
                }
            {
                return Err(refused(
                    "A selected-question original differs from its witness.",
                ));
            }
        }
        let expected = expected(&self.binding, &self.inputs, &self.created)?;
        let files = self.files();
        self.generation.require_before_state(&before)?;
        self.generation.validate(&files)?;
        let wrapped = self.generation.wrap(files.clone())?;
        if wrapped.len() != self.writes.len()
            || wrapped
                .iter()
                .zip(&self.writes)
                .any(|(f, w)| f.path != w.path || f.content != w.content)
        {
            return Err(refused(
                "The selected-question journal or output order changed.",
            ));
        }
        let allowed: BTreeSet<_> = expected
            .files
            .iter()
            .map(|(p, _)| p.as_str())
            .chain(std::iter::once(STATE))
            .collect();
        if files.len() != allowed.len() || files.iter().any(|f| !allowed.contains(f.path.as_str()))
        {
            return Err(refused(
                "A selected question contains an unauthorized output.",
            ));
        }
        for (path, text) in expected.files {
            let actual = files
                .iter()
                .find(|f| f.path == path)
                .ok_or_else(|| refused("A selected-question output is missing."))?;
            if path == QUESTIONS {
                let original: stores::Questions =
                    stores::parse(QUESTIONS, read_input(&self.inputs, QUESTIONS)?)?;
                let mut questions: stores::Questions = stores::parse(QUESTIONS, &actual.content)?;
                for q in questions
                    .items
                    .iter_mut()
                    .filter(|q| !original.items.iter().any(|old| old.id == q.id))
                {
                    q.extra.remove("generation_operation");
                    q.extra.remove("generation_pair");
                }
                let expected: stores::Questions = stores::parse(QUESTIONS, &text)?;
                if questions != expected {
                    return Err(refused(
                        "The selected question differs from the literal verified prompt or changed an existing row.",
                    ));
                }
            } else if actual.content != text {
                return Err(refused(
                    "The selected-question view, answer location or allocator changed.",
                ));
            }
        }
        let state = files
            .iter()
            .find(|f| f.path == STATE)
            .ok_or_else(|| refused("Selected-question state output missing."))?;
        if state.content != final_state(&before, &files, &self.run)? {
            return Err(refused(
                "The selected question changed unrelated project state or review authority.",
            ));
        }
        for (path, hash) in self.generation.baselines()? {
            if self.metadata.get(&path).and_then(|t| t.split(':').next()) != Some(hash.as_str()) {
                return Err(refused("A selected generation baseline changed."));
            }
        }
        for (path, token) in &self.binding.metadata {
            if self.metadata.get(path) != Some(token) {
                return Err(refused("The selected finding lost an original dependency."));
            }
        }
        Ok(())
    }
    fn compatible(&self, root: &Path, budget: &mut ReadBudget) -> Result<(), CoreError> {
        self.generation.verify_retained(|path| {
            let file = budget
                .inspect(root, path)?
                .ok_or_else(|| refused("A selected generation original is missing."))?;
            if path.starts_with(".qboot/knowledge/objects/") && file.mode != 0o600 {
                return Err(refused("Selected generation original mode changed."));
            }
            Ok(file.bytes)
        })?;
        let batch = Batch::new(root, &self.run, &self.writes)?;
        batch.require_compatible(budget)?;
        let outputs: BTreeSet<_> = self.writes.iter().map(|w| w.path.as_str()).collect();
        let mut population = None;
        for (path, token) in &self.metadata {
            if path == confined::inventory::KEY {
                confined::inventory::require(root, token)?;
                continue;
            }
            if outputs.contains(path.as_str()) {
                continue;
            }
            if path == "@files" || path.starts_with("@glob:") {
                if population.is_none() {
                    let mut files = confined::artifact_files(root)?;
                    files.retain(|p| !outputs.contains(p.as_str()) || self.population.contains(p));
                    population = Some(files);
                }
                let pattern = path.strip_prefix("@glob:");
                if crate::context::observation::population(&self.population, pattern) != *token
                    || crate::context::observation::population(
                        population.as_deref().unwrap_or_default(),
                        pattern,
                    ) != *token
                {
                    return Err(refused(
                        "The selected question's source population changed.",
                    ));
                }
            } else if budget
                .inspect(root, path)?
                .as_ref()
                .map(metadata_token)
                .unwrap_or_else(|| "absent".into())
                != *token
            {
                return Err(refused(format!("Selected-question input {path} changed.")));
            }
        }
        let checkpoint = self
            .writes
            .last()
            .ok_or_else(|| refused("Selected checkpoint missing."))?;
        let committed = budget
            .inspect(root, generations::CHECKPOINT)?
            .as_ref()
            .map(Fingerprint::of)
            .as_ref()
            == Some(&checkpoint.after);
        for write in &self.writes {
            let target = budget
                .inspect(root, &write.path)?
                .as_ref()
                .map(Fingerprint::of);
            let payload = budget
                .inspect(root, &write.payload)?
                .as_ref()
                .map(Fingerprint::of);
            if (committed && target.as_ref() != Some(&write.after))
                || payload.as_ref().is_some_and(|p| p != &write.after)
                || (target.as_ref() != Some(&write.after) && payload.as_ref() != Some(&write.after))
            {
                return Err(refused(
                    "Selected-question output or private payload is missing or changed.",
                ));
            }
        }
        Ok(())
    }
    fn admit(
        &self,
        root: &Path,
        encoded_len: usize,
        budget: &mut ReadBudget,
    ) -> Result<Vec<bool>, CoreError> {
        let mut needed = Vec::new();
        let mut maximum = 0usize;
        let mut growth = 0usize;
        let mut after = 0usize;
        for w in &self.writes {
            let f = budget.inspect(root, &w.path)?;
            let size = f.as_ref().map_or(0, |f| f.bytes.len());
            maximum += size.max(w.content.len());
            growth += w.content.len().saturating_sub(size);
            after += w.content.len();
            needed.push(f.as_ref().map(Fingerprint::of).as_ref() != Some(&w.after));
        }
        let before = budget.remaining();
        self.compatible(root, budget)?;
        let measured = before - budget.remaining();
        let required = measured
            .checked_add(growth.saturating_mul(3))
            .and_then(|n| n.checked_add(maximum))
            .and_then(|n| n.checked_mul(needed.iter().filter(|&&n| n).count() + 1))
            .and_then(|n| n.checked_add(maximum.saturating_mul(2)))
            .and_then(|n| n.checked_add(after.saturating_mul(4)))
            .and_then(|n| n.checked_add(encoded_len.saturating_mul(2)));
        if required.is_none_or(|n| n > budget.remaining()) {
            return Err(refused(
                "The complete selected-question save exceeds its read limit; no further files were written.",
            ));
        }
        Ok(needed)
    }
    pub(crate) fn load(root: &Path) -> Result<Option<Self>, CoreError> {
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
            return Err(refused("Selected-question intent exceeds its limit."));
        }
        let envelope: Envelope =
            serde_json::from_value(value).map_err(|e| refused(e.to_string()))?;
        if sha256_hex(&serde_json::to_vec(&envelope.body).map_err(|e| refused(e.to_string()))?)
            != envelope.sha256
        {
            return Err(refused("Selected-question intent checksum changed."));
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
        let body = serde_json::to_vec(self).map_err(|e| refused(e.to_string()))?;
        let bytes = serde_json::to_vec(
            &serde_json::json!({"publication_kind":TAG,"sha256":sha256_hex(&body),"body":self}),
        )
        .map_err(|e| refused(e.to_string()))?;
        if bytes.len() > LIMIT {
            return Err(refused("Selected-question intent exceeds its limit."));
        }
        let mut budget = ReadBudget::new(IO_BUDGET);
        let pending = budget.inspect(root, INTENT)?;
        if let Some(file) = &pending {
            Self::decode(root, &file.bytes)?
                .ok_or_else(|| refused("Another publication owns the pending slot."))?;
            if file.bytes != bytes {
                return Err(refused("Pending selected question differs."));
            }
        } else {
            for write in &self.writes {
                if budget
                    .inspect(root, &write.path)?
                    .as_ref()
                    .map(Fingerprint::of)
                    != write.before
                {
                    return Err(refused(
                        "A selected-question target changed before intent installation.",
                    ));
                }
            }
        }
        let needed = self.admit(root, bytes.len(), &mut budget)?;
        if pending.is_none() {
            confined::write_new(root, INTENT, &bytes, 0o600, None)?;
        }
        checkpoint(0)?;
        let batch = Batch::new(root, &self.run, &self.writes)?;
        for (index, needed) in needed.into_iter().enumerate() {
            if needed {
                self.compatible(root, &mut budget)?;
                batch.publish(index, false, &mut budget)?;
            }
            checkpoint(index + 1)?;
        }
        self.compatible(root, &mut budget)?;
        checkpoint(self.writes.len() + 1)?;
        for write in &self.writes {
            if budget
                .inspect(root, &write.path)?
                .as_ref()
                .map(Fingerprint::of)
                .as_ref()
                != Some(&write.after)
            {
                return Err(refused(
                    "A selected-question output changed before completion.",
                ));
            }
        }
        confined::remove(root, INTENT)?;
        batch.verify_and_cleanup(&mut budget)?;
        Ok(())
    }
}
