//! Reviewed decision framing for fix-only and historical review findings.
use super::*;
use std::collections::BTreeMap;

const PREFIX: &str = ".qboot/question-framing/";
const MAX_INPUT: usize = 512 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Binding {
    source_artifact: String,
    source_run: String,
    scope: String,
    attempt_hash: String,
    finding: review::FindingRecord,
    /// Exact current outputs, or the retained exact candidate for old ledgers.
    documents: BTreeMap<String, String>,
    pub(super) metadata: BTreeMap<String, String>,
}

pub(super) fn finding_key(
    artifact: &str,
    run: &str,
    attempt: &str,
    finding: &review::FindingRecord,
) -> Result<String, CoreError> {
    let bytes = serde_json::to_vec(&(artifact, run, attempt, finding))
        .map_err(|e| refused(e.to_string()))?;
    Ok(crate::hash::sha256_hex(&bytes))
}
fn selection_key(b: &Binding) -> Result<String, CoreError> {
    finding_key(
        &b.source_artifact,
        &b.source_run,
        &b.attempt_hash,
        &b.finding,
    )
}
fn recorded_question(project: &Project, b: &Binding) -> Result<bool, CoreError> {
    let id = selection_key(b)?;
    Ok(project
        .questions
        .items
        .iter()
        .any(|q| q.extra.get("review_finding").and_then(toml::Value::as_str) == Some(id.as_str())))
}

fn question_changes(
    project: &Project,
    b: &Binding,
    prompt: &crate::operator_question::OperatorQuestion,
    input: Option<&str>,
) -> Result<Changes, CoreError> {
    let mut p = project.clone();
    let mut ids = p.ids.clone();
    let mut changes = Changes::default();
    let q = crate::playback::DiagramNewQuestion {
        key: "tmp:1".into(),
        category: b.finding.lens.clone(),
        question: prompt.question.clone(),
        why: prompt.why.clone(),
        recommendation_reason: prompt.recommendation_reason.clone(),
        proposed_default: prompt.proposed_default.clone(),
        options: prompt.options.clone(),
    };
    let (_, made) = crate::playback::add_questions(
        &mut p,
        &mut ids,
        &b.scope,
        &[q],
        "review",
        &now_rfc3339(),
        &mut changes,
    );
    let selection = selection_key(b)?;
    for (file, text) in &mut changes.files {
        if file == crate::project::QUESTIONS {
            let mut questions: crate::formats::stores::Questions =
                toml::from_str(text).map_err(|e| refused(e.to_string()))?;
            for row in questions.items.iter_mut().filter(|q| made.contains(&q.id)) {
                row.extra.insert(
                    "review_finding".into(),
                    toml::Value::String(selection.clone()),
                );
                row.extra.insert(
                    "review_source_run".into(),
                    toml::Value::String(b.source_run.clone()),
                );
                if let Some(path) = input {
                    row.extra
                        .insert("review_binding".into(), toml::Value::String(path.into()));
                }
            }
            *text = toml::to_string(&questions).map_err(|e| refused(e.to_string()))?;
        }
    }
    Ok(changes)
}

fn key<'a>(path: &'a str, suffix: &str) -> Result<&'a str, CoreError> {
    let id = path
        .strip_prefix(PREFIX)
        .and_then(|p| p.strip_suffix(suffix))
        .filter(|id| {
            id.len() == 64
                && id
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
        .ok_or_else(|| refused("invalid question-framing binding path"))?;
    Ok(id)
}
pub(super) fn input_path(artifact: &str) -> Result<String, CoreError> {
    Ok(format!("{PREFIX}{}.input.json", key(artifact, ".json")?))
}
pub(super) fn artifact_path(input: &str) -> Result<String, CoreError> {
    Ok(format!("{PREFIX}{}.json", key(input, ".input.json")?))
}
fn read_ledger(
    root: &std::path::Path,
    run: &str,
) -> Result<(Ledger, crate::fsio::confined::Inspected), CoreError> {
    let path = review::ledger_path(run);
    let file = crate::fsio::confined::inspect(root, &path, MAX_INPUT)?
        .ok_or_else(|| refused("the source review ledger is missing"))?;
    let text = std::str::from_utf8(&file.bytes).map_err(|e| refused(e.to_string()))?;
    let ledger = toml::from_str(text).map_err(|e| refused(format!("source review: {e}")))?;
    Ok((ledger, file))
}
fn current_source(project: &Project, b: &Binding) -> Result<(), CoreError> {
    if project
        .state
        .review
        .get(&b.source_artifact)
        .is_none_or(|r| r.run_id != b.source_run)
    {
        return Err(refused(
            "the source review changed; reload its findings before asking",
        ));
    }
    let (source, _) = read_ledger(&project.root, &b.source_run)?;
    let critique = source
        .attempts
        .iter()
        .rev()
        .find(|a| !a.lenses.is_empty())
        .ok_or_else(|| refused("the source review has no critique"))?;
    if source.run_id != b.source_run
        || source.scope != b.scope
        || source.artifact != b.source_artifact
        || critique.artifact_hash != b.attempt_hash
        || source
            .attempts
            .last()
            .is_none_or(|a| a.artifact_hash != b.attempt_hash)
        || !critique.findings.contains(&b.finding)
        || !b.finding.verified()
    {
        return Err(refused(
            "this finding was superseded or its evidence changed; review the current artifact first",
        ));
    }
    Ok(())
}
pub(super) fn load(project: &Project, path: &str) -> Result<Binding, CoreError> {
    let id = key(path, ".input.json")?;
    let file = crate::fsio::confined::inspect(&project.root, path, MAX_INPUT)?
        .ok_or_else(|| refused("the bound finding is missing"))?;
    let b: Binding = serde_json::from_slice(&file.bytes).map_err(|e| refused(e.to_string()))?;
    let bytes = serde_json::to_vec(&b).map_err(|e| refused(e.to_string()))?;
    if crate::hash::sha256_hex(&bytes) != id || b.metadata.len() > 4096 {
        return Err(refused(
            "the bound finding was changed or exceeds its input budget",
        ));
    }
    crate::execution::publication::require_metadata(&project.root, &b.metadata)?;
    current_source(project, &b)?;
    Ok(b)
}
pub(super) fn check(project: &Project, path: &str) -> Vec<SemanticIssue> {
    let result = Project::load(&project.root).and_then(|p| load(&p, path));
    match result {
        Ok(_) => Vec::new(),
        Err(e) => vec![SemanticIssue {
            code: "question_framing.source_changed".into(),
            path: path.into(),
            message: e.to_string(),
        }],
    }
}

impl Engine {
    pub(crate) async fn ask_finding(
        &self,
        layer: Layer,
        finding: u32,
        artifact: Option<String>,
        expected_run_id: &str,
        expected_finding: &review::FindingRecord,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        let guard = self.begin()?;
        self.reload();
        let project = Project::load(self.root())?;
        let artifact = artifact
            .or_else(|| crate::gates::draft_key(layer).map(str::to_string))
            .ok_or_else(|| refused("this layer has no review artifact"))?;
        let source_run = project
            .state
            .review
            .get(&artifact)
            .ok_or_else(|| refused("there is no review for this artifact"))?
            .run_id
            .clone();
        if source_run != expected_run_id {
            return Err(refused(
                "the displayed review changed; reload its findings before asking",
            ));
        }
        let (source, ledger_file) = read_ledger(self.root(), &source_run)?;
        if layer_of(&source.scope)? != layer
            || !(Layer::ALL.iter().any(|l| layer_key(*l) == source.scope)
                || crate::planning::scope_story(&source.scope).is_some())
        {
            return Err(refused(
                "this finding does not belong to the requested interview scope",
            ));
        }
        let critique = source
            .attempts
            .iter()
            .rev()
            .find(|a| !a.lenses.is_empty())
            .ok_or_else(|| refused("the source review has no findings"))?;
        let mut shown = critique.findings.clone();
        shown.sort_by_key(|f| (!f.verified(), f.severity));
        let f = shown
            .get(finding as usize)
            .cloned()
            .ok_or_else(|| refused("there is no such finding"))?;
        if &f != expected_finding {
            return Err(refused(
                "the displayed finding changed; select it again before asking",
            ));
        }
        if !f.verified() {
            return Err(refused(
                "this finding's evidence did not check out, so it cannot become a question",
            ));
        }
        let mut binding = Binding {
            source_artifact: artifact,
            source_run,
            scope: source.scope.clone(),
            attempt_hash: critique.artifact_hash.clone(),
            finding: f.clone(),
            documents: BTreeMap::new(),
            metadata: BTreeMap::new(),
        };
        current_source(&project, &binding)?;
        if recorded_question(&project, &binding)? {
            return Ok(Outcome::Done);
        }
        binding.metadata.insert(
            review::ledger_path(&source.run_id),
            crate::execution::publication::metadata_token(&ledger_file),
        );
        // Preserve original dependencies. Only this review's known publication
        // outputs and bookkeeping may have advanced through framework writes.
        let source_report = review::report_path(&source);
        let source_pending = review::pending_path(&source.run_id);
        let source_ledger = review::ledger_path(&source.run_id);
        let generated_source =
            crate::knowledge::store::generations::committed_review_outcome(&project, &source)?
                .is_some();
        for (path, token) in &source.metadata_inputs {
            if (generated_source
                && matches!(
                    path.as_str(),
                    crate::knowledge::store::generations::CHECKPOINT
                        | crate::knowledge::store::generations::JOURNAL
                ))
                || path == crate::project::STATE
                || path == crate::project::IDS
                || path == &source_report
                || path == &source_pending
                || path == &source_ledger
                || source.written_outputs.contains_key(path)
                || source.removed_outputs.contains(path)
            {
                continue;
            }
            binding.metadata.insert(path.clone(), token.clone());
        }
        for path in &source.removed_outputs {
            binding.metadata.insert(path.clone(), "absent".into());
        }
        crate::execution::publication::require_metadata(self.root(), &binding.metadata)?;
        let mut remaining = MAX_INPUT / 2;
        for (path, expected) in &source.written_outputs {
            let file = crate::fsio::confined::inspect(self.root(), path, remaining)?
                .ok_or_else(|| refused(format!("reviewed output {path} is missing")))?;
            remaining = remaining
                .checked_sub(file.bytes.len())
                .ok_or_else(|| refused("question framing input budget exceeded"))?;
            if crate::hash::sha256_hex(&file.bytes) != *expected {
                return Err(refused(format!(
                    "reviewed output {path} changed; review it again before asking"
                )));
            }
            binding.metadata.insert(
                path.clone(),
                crate::execution::publication::metadata_token(&file),
            );
            binding.documents.insert(
                path.clone(),
                String::from_utf8(file.bytes).map_err(|e| refused(e.to_string()))?,
            );
        }
        if binding.documents.is_empty() {
            let path = review::pending_path(&source.run_id);
            let file = crate::fsio::confined::inspect(self.root(), &path, remaining)?
                .ok_or_else(|| refused("the historical review has no retained exact candidate; review the current artifact first"))?;
            let value: Value =
                serde_json::from_slice(&file.bytes).map_err(|e| refused(e.to_string()))?;
            if review::artifact_hash(&value) != binding.attempt_hash {
                return Err(refused(
                    "the retained review candidate was superseded; review it again before asking",
                ));
            }
            binding.metadata.insert(
                path.clone(),
                crate::execution::publication::metadata_token(&file),
            );
            binding.documents.insert(
                path,
                String::from_utf8(file.bytes).map_err(|e| refused(e.to_string()))?,
            );
        }
        // Current complete reviewer questions can be copied, never synthesized from fix text.
        if let Some(prompt) = &f.question_prompt {
            let value = serde_json::to_value(prompt).map_err(|e| refused(e.to_string()))?;
            if crate::operator_question::check(&value, "").is_empty() {
                let _publication = self
                    .inner
                    .publication
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                crate::execution::publication::require_metadata(self.root(), &binding.metadata)?;
                let fresh = Project::load(self.root())?;
                current_source(&fresh, &binding)?;
                if !recorded_question(&fresh, &binding)? {
                    let changes = question_changes(&fresh, &binding, prompt, None)?;
                    self.apply_changes(&changes)?;
                }
                drop(_publication);
                self.reload();
                return Ok(Outcome::Done);
            }
        }
        let bytes = serde_json::to_vec(&binding).map_err(|e| refused(e.to_string()))?;
        if bytes.len() > MAX_INPUT {
            return Err(refused(
                "question framing input budget exceeded; refine this finding's scope",
            ));
        }
        let id = crate::hash::sha256_hex(&bytes);
        let input = format!("{PREFIX}{id}.input.json");
        if let Some(prior) = crate::fsio::confined::inspect(self.root(), &input, MAX_INPUT)? {
            if prior.bytes != bytes {
                return Err(refused(
                    "immutable finding binding already exists with different bytes",
                ));
            }
        } else {
            self.write(&input, &bytes)?;
        }
        self.reload();
        let project = Project::load(self.root())?;
        let params = Params {
            values: vec![
                ("layer", binding.scope.clone()),
                ("project_name", project.name.clone()),
                ("question_binding", input),
            ],
        };
        let spec = self.spec(
            &project,
            Kind::QuestionFraming,
            &binding.scope,
            &params,
            None,
        )?;
        self.review(spec, guard).await
    }

    pub(super) fn publish_framed_question(
        &self,
        _project: &Project,
        value: &Value,
        ledger: &mut Ledger,
    ) -> Result<Outcome, CoreError> {
        if !crate::operator_question::check(value, "").is_empty()
            || ledger.status != ReviewStatus::Accepted
            || ledger
                .attempts
                .last()
                .is_none_or(|a| !a.passed || a.findings.iter().any(|f| f.asks() || f.blocks()))
        {
            return Err(refused(
                "question framing still needs a verified repair or operator decision",
            ));
        }
        let path = input_path(&ledger.artifact)?;
        let fresh = Project::load(self.root())?;
        if let Some(outcome) =
            crate::knowledge::store::generations::committed_question_outcome(&fresh, ledger, value)?
        {
            return Ok(outcome);
        }
        let binding = load(&fresh, &path)?;
        crate::execution::require_current(ledger, self.root())?;
        let prompt: crate::operator_question::OperatorQuestion =
            serde_json::from_value(value.clone()).map_err(|e| refused(e.to_string()))?;
        if recorded_question(&fresh, &binding)? {
            return Ok(Outcome::Done);
        }
        let mut changes = question_changes(&fresh, &binding, &prompt, Some(&path))?;
        if crate::knowledge::store::generations::enabled(&fresh)? {
            let pending = review::pending_path(&ledger.run_id);
            let existing = crate::fsio::read_project_text(self.root(), &pending)?;
            let content = existing
                .filter(|s| serde_json::from_str::<Value>(s).ok().as_ref() == Some(value))
                .map(Ok)
                .unwrap_or_else(|| serde_json::to_string_pretty(value).map(|s| s + "\n"))
                .map_err(|e| refused(e.to_string()))?;
            changes.files.push((pending, content));
            let intent = crate::execution::publication::round::Intent::prepare(
                &fresh,
                value.clone(),
                ledger.clone(),
                changes,
                0,
                now_rfc3339(),
                None,
                None,
            )?;
            let outputs: Vec<_> = intent.outputs().collect();
            let result = intent.apply(self.root(), |point| {
                if point > 0 && point <= outputs.len() {
                    let (path, content) = outputs[point - 1];
                    self.inner
                        .tags
                        .record(&self.root().join(path), content.as_bytes());
                }
                self.publication_checkpoint(&ledger.scope, point)
            });
            self.question_publication_changed(&intent);
            result?;
            return Ok(Outcome::Done);
        }
        self.apply_reviewed(&changes, ledger)?;
        self.record_inner(ledger, Some(value), None)?;
        Ok(Outcome::Done)
    }
}
