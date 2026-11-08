//! Committed question-generation provenance. Pair objects are data; only an
//! initialization-anchored journal prefix admits a publication operation.
use super::*;
use crate::{
    code_loop::CodeFile,
    formats::{stores, views},
    init::receipt,
    interview::Changes,
    knowledge::{generation::QuestionPairEvidence, input::question_context_from_row},
    project::{Project, QUESTIONS},
    review::Ledger,
};

pub(crate) const CHECKPOINT: &str = ".qboot/knowledge/generations.json";
pub(crate) const JOURNAL: &str = ".qboot/knowledge/generations.jsonl";
const MARKER: &str = "question_generation_version";
const SEQUENCE: &str = "question_generation_sequence";
const HEAD: &str = "question_generation_head";
const DOMAIN: &str = "qboot-question-publication-v1";
const LIMIT: usize = 8 * 1024 * 1024;
const MAX_OPERATIONS: usize = 512;
fn round_review() -> String {
    "question_batch".into()
}
fn is_round_review(kind: &str) -> bool {
    kind == "question_batch"
}
/// Accepted document revisions can share a real review run. Their publication
/// identity binds the actual accepted attempt rather than relabelling that run.
pub(crate) fn operation_id(ledger: &Ledger) -> Result<String, CoreError> {
    if !matches!(
        ledger.kind.as_str(),
        "spec_draft" | "story_set" | "test_list" | "task_cards"
    ) && !(ledger.kind == "diagram_set" && crate::planning::scope_story(&ledger.scope).is_some())
    {
        return Ok(ledger.run_id.clone());
    }
    let attempt = ledger
        .attempts
        .last()
        .ok_or_else(|| error("document publication has no reviewed attempt"))?;
    Ok(format!(
        "{}-{}",
        if ledger.kind == "spec_draft" {
            "document"
        } else if ledger.kind == "story_set" {
            "stories"
        } else if ledger.kind == "test_list" {
            "tests"
        } else if ledger.kind == "task_cards" {
            "cards"
        } else {
            "wireframe"
        },
        json_hash(&(
            &ledger.run_id,
            &ledger.scope,
            &ledger.artifact,
            ledger.attempts.len(),
            &attempt.artifact_hash
        ))?
    ))
}
fn lifecycle_only(before: &stores::Question, after: &stores::Question) -> bool {
    let mut allowed = before.clone();
    allowed.status = after.status.clone();
    allowed == *after
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    version: u32,
    sequence: usize,
    head: Option<String>,
    journal_sha256: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    domain: String,
    initialization: String,
    sequence: usize,
    previous: Option<String>,
    run: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_run: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    selection: Option<crate::knowledge::selection::Origin>,
    scope: String,
    artifact: String,
    candidate: String,
    #[serde(default = "round_review", skip_serializing_if = "is_round_review")]
    review_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    summary: Option<crate::interview::RoundSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    diagrams: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    document: Option<crate::execution::publication::round::DraftPublication>,
    before_questions: String,
    pairs: BTreeMap<String, String>,
    outputs: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    removed_outputs: BTreeMap<String, String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    id: String,
    body: Body,
}
struct Snapshot {
    journal: String,
    checkpoint: String,
    receipts: Vec<Receipt>,
}
pub(crate) struct Prepared {
    init: receipt::Receipt,
    before: Snapshot,
    before_questions: String,
    pairs: BTreeMap<String, String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Transition {
    init: receipt::Receipt,
    before_journal: String,
    before_checkpoint: String,
    receipt: Receipt,
}
fn encode<T: Serialize>(value: &T) -> Result<String, CoreError> {
    serde_json::to_string(value).map_err(io)
}
pub(crate) fn initial() -> Result<String, CoreError> {
    encode(&Checkpoint {
        version: 1,
        sequence: 0,
        head: None,
        journal_sha256: sha256_hex(b""),
    })
}
fn anchor(init: &receipt::Receipt) -> Result<(), CoreError> {
    init.validate()?;
    if init.body.created.get(CHECKPOINT) != Some(&sha256_hex(initial()?.as_bytes()))
        || init.body.created.get(JOURNAL) != Some(&sha256_hex(b""))
    {
        return Err(error(
            "question generation has no initialization-backed empty anchor",
        ));
    }
    Ok(())
}
pub(crate) fn enabled(project: &Project) -> Result<bool, CoreError> {
    let init = receipt::load(&project.root)?;
    let marker = project.state.project.extra.get(MARKER);
    let anchored = init.as_ref().is_some_and(|i| {
        i.body.created.contains_key(CHECKPOINT) || i.body.created.contains_key(JOURNAL)
    });
    if marker.is_none() && !anchored {
        return Ok(false);
    }
    if marker.and_then(toml::Value::as_integer) != Some(1) || !anchored {
        return Err(error(
            "known question-generation authority is missing or unsupported",
        ));
    }
    anchor(&init.ok_or_else(|| error("generation initialization receipt is missing"))?)?;
    Ok(true)
}
impl Receipt {
    fn validate(&self) -> Result<(), CoreError> {
        let b = &self.body;
        if b.domain != DOMAIN
            || b.sequence == 0
            || b.sequence > MAX_OPERATIONS
            || !digest(&self.id)
            || self.id != json_hash(b)?
            || !digest(&b.initialization)
            || !digest(&b.candidate)
            || !digest(&b.before_questions)
            || !matches!(
                b.review_kind.as_str(),
                "question_batch"
                    | "answer_analysis"
                    | "question_framing"
                    | "diagram_set"
                    | "spec_draft"
                    | "story_set"
                    | "test_list"
                    | "task_cards"
                    | "selected_finding"
            )
            || (b.review_kind == "answer_analysis") != b.summary.is_some()
            || (b.review_kind == "diagram_set") != b.diagrams.is_some()
            || (matches!(
                b.review_kind.as_str(),
                "spec_draft" | "story_set" | "test_list" | "task_cards"
            ) || (b.review_kind == "diagram_set"
                && crate::planning::scope_story(&b.scope).is_some()))
                != b.document.is_some()
            || (b.review_kind == "selected_finding") != b.selection.is_some()
            || b.selection
                .as_ref()
                .is_some_and(|o| !o.shape() || o.operation() != b.run || b.pairs.len() != 1)
            || (b.document.is_some() || b.selection.is_some()) != b.source_run.is_some()
            || b.source_run.as_ref().is_some_and(|r| {
                r.is_empty()
                    || r.len() > 128
                    || !r
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            })
            || b.document.as_ref().is_some_and(|d| {
                d.documents.is_empty()
                    || d.documents.len() > 128
                    || d.documents.iter().collect::<BTreeSet<_>>().len() != d.documents.len()
                    || d.documents.iter().any(|p| !b.outputs.contains_key(p))
                    || d.questions.iter().collect::<BTreeSet<_>>().len() != d.questions.len()
                    || d.questions.iter().any(|q| !b.pairs.contains_key(q))
                    || crate::ids::Ids::parse(crate::project::IDS, &d.before_ids).is_err()
            })
            || b.diagrams.as_ref().is_some_and(|names| {
                names.len() > 128
                    || names.iter().collect::<BTreeSet<_>>().len() != names.len()
                    || names.iter().any(|n| {
                        n.is_empty()
                            || n.len() > 128
                            || n.contains('/')
                            || crate::fsio::confined::validate_relative_path(n).is_err()
                    })
            })
            || b.previous.as_ref().is_some_and(|p| !digest(p))
            || b.run.is_empty()
            || b.run.len() > 128
            || !b
                .run
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            || b.pairs.len() > 128
            || b.outputs.len() + b.removed_outputs.len() > 256
            || b.removed_outputs.keys().any(|p| b.outputs.contains_key(p))
            || (!b.removed_outputs.is_empty()
                && !matches!(
                    b.review_kind.as_str(),
                    "diagram_set" | "story_set" | "task_cards"
                ))
            || !b.outputs.contains_key(QUESTIONS)
            || b.outputs
                .values()
                .chain(b.pairs.values())
                .chain(b.removed_outputs.values())
                .any(|h| !digest(h))
            || b.outputs.keys().chain(b.removed_outputs.keys()).any(|p| {
                crate::fsio::confined::validate_relative_path(p).is_err()
                    || p == CHECKPOINT
                    || p == JOURNAL
            })
        {
            return Err(error("invalid question-generation receipt"));
        }
        if encode(self)?.len() > 128 * 1024 {
            return Err(error("generation receipt exceeds its journal line budget"));
        }
        Ok(())
    }
}
impl Snapshot {
    fn require_state(&self, state: &crate::state::StateFile) -> Result<(), CoreError> {
        require_state_prefix(
            state,
            self.receipts.len(),
            self.receipts.last().map(|r| r.body.run.as_str()),
        )
    }
    fn decode(init: &receipt::Receipt, checkpoint: &str, journal: &str) -> Result<Self, CoreError> {
        anchor(init)?;
        if checkpoint.len() > 16 * 1024
            || journal.len() > LIMIT
            || (!journal.is_empty() && !journal.ends_with('\n'))
        {
            return Err(error(
                "generation history exceeds its bounds or has a partial tail",
            ));
        }
        let cp: Checkpoint = serde_json::from_str(checkpoint).map_err(io)?;
        let mut receipts = Vec::<Receipt>::new();
        let mut runs = BTreeSet::new();
        for line in journal.lines() {
            if receipts.len() >= MAX_OPERATIONS || line.len() > 128 * 1024 {
                return Err(error("generation operation budget exceeded"));
            }
            let r: Receipt = serde_json::from_str(line).map_err(io)?;
            r.validate()?;
            if encode(&r)? != line
                || r.body.initialization != init.id
                || r.body.sequence != receipts.len() + 1
                || r.body.previous != receipts.last().map(|r| r.id.clone())
                || !runs.insert(r.body.run.clone())
            {
                return Err(error(
                    "generation journal prefix differs from its recorded chain",
                ));
            }
            receipts.push(r);
        }
        let expected = Checkpoint {
            version: 1,
            sequence: receipts.len(),
            head: receipts.last().map(|r| r.id.clone()),
            journal_sha256: sha256_hex(journal.as_bytes()),
        };
        if cp != expected || encode(&cp)? != checkpoint {
            return Err(error(
                "generation journal differs from its durable checkpoint",
            ));
        }
        Ok(Self {
            journal: journal.into(),
            checkpoint: checkpoint.into(),
            receipts,
        })
    }
}
fn require_state_prefix(
    state: &crate::state::StateFile,
    sequence: usize,
    head: Option<&str>,
) -> Result<(), CoreError> {
    let extra = &state.project.extra;
    if extra.get(MARKER).and_then(toml::Value::as_integer) != Some(1)
        || extra.get(SEQUENCE).and_then(toml::Value::as_integer) != i64::try_from(sequence).ok()
        || match head {
            Some(head) => extra.get(HEAD).and_then(toml::Value::as_str) != Some(head),
            None => extra.contains_key(HEAD),
        }
    {
        return Err(error(
            "generation prefix differs from its known STATE sequence/head",
        ));
    }
    Ok(())
}
pub(crate) fn advance_state(
    state: &mut crate::state::StateFile,
    run: &str,
) -> Result<(), CoreError> {
    if state
        .project
        .extra
        .get(MARKER)
        .and_then(toml::Value::as_integer)
        != Some(1)
    {
        return Ok(());
    }
    let n = state
        .project
        .extra
        .get(SEQUENCE)
        .and_then(toml::Value::as_integer)
        .ok_or_else(|| error("generation STATE sequence is missing"))?;
    if n < 0 || n as usize >= MAX_OPERATIONS {
        return Err(error("generation STATE sequence exceeds its bound"));
    }
    state.project.extra.insert(SEQUENCE.into(), (n + 1).into());
    // The stable operation ID avoids a hash cycle with the receipt's full
    // STATE output hash. This head is a prefix witness, never a QID selector.
    state.project.extra.insert(HEAD.into(), run.into());
    Ok(())
}
pub(crate) fn require_current(project: &Project) -> Result<(), CoreError> {
    let init = receipt::load(&project.root)?
        .ok_or_else(|| error("generation initialization is missing"))?;
    Snapshot::decode(
        &init,
        &read_text(&project.root, CHECKPOINT, 16 * 1024)?,
        &read_text(&project.root, JOURNAL, LIMIT)?,
    )?
    .require_state(&project.state)
}

/// Verify every retained operation through the existing verifier, not only the
/// currently displayed questions. Returns only referenced immutable objects.
pub(crate) fn transport_objects(project: &Project) -> Result<BTreeSet<String>, CoreError> {
    if !enabled(project)? {
        return Ok(BTreeSet::new());
    }
    let init = receipt::load(&project.root)?
        .ok_or_else(|| error("generation initialization is missing"))?;
    let snapshot = Snapshot::decode(
        &init,
        &read_text(&project.root, CHECKPOINT, 16 * 1024)?,
        &read_text(&project.root, JOURNAL, LIMIT)?,
    )?;
    snapshot.require_state(&project.state)?;
    let mut objects = BTreeSet::new();
    let mut remaining = 256 * 1024 * 1024usize;
    let mut prefix = String::new();
    for (index, operation) in snapshot.receipts.iter().enumerate() {
        let checkpoint = encode(&Checkpoint {
            version: 1,
            sequence: index,
            head: operation.body.previous.clone(),
            journal_sha256: sha256_hex(prefix.as_bytes()),
        })?;
        let transition = Transition {
            init: init.clone(),
            before_journal: prefix.clone(),
            before_checkpoint: checkpoint,
            receipt: operation.clone(),
        };
        transition.verify_retained(|path| {
            if remaining == 0 {
                return Err(error("restoration provenance read budget is exhausted"));
            }
            let bytes = crate::fsio::read_project(&project.root, path, remaining.min(LIMIT))?
                .ok_or_else(|| error(format!("missing restoration provenance {path}")))?;
            remaining = remaining
                .checked_sub(bytes.len())
                .ok_or_else(|| error("restoration provenance exceeds its read budget"))?;
            if path.starts_with(".qboot/knowledge/objects/") {
                objects.insert(path.to_string());
            }
            Ok(bytes)
        })?;
        prefix.push_str(&encode(operation)?);
        prefix.push('\n');
    }
    let store = Store::open_read(&project.root)?;
    for question in &project.questions.items {
        let scope = if question.story.is_empty() {
            question.layer.clone()
        } else {
            crate::planning::story_scope(&question.story)
        };
        let pair = store.generated_question_pair_bounded(&question.id, &scope, &mut remaining)?;
        objects.insert(format!(".qboot/knowledge/objects/{}", pair.id()));
        objects.insert(format!(".qboot/knowledge/objects/{}", pair.block_sha256()));
    }
    Ok(objects)
}
fn read_text(root: &Path, path: &str, limit: usize) -> Result<String, CoreError> {
    let bytes = crate::fsio::read_project(root, path, limit)?
        .ok_or_else(|| error(format!("generation authority {path} is missing")))?;
    String::from_utf8(bytes).map_err(io)
}
impl Prepared {
    /// Consume actual producer buffers; never reconstruct a question block from
    /// its semantic row. Existing historical rows remain byte-semantically intact.
    pub(crate) fn capture(
        project: &Project,
        scope: &str,
        run: &str,
        changes: &mut Changes,
    ) -> Result<Option<Self>, CoreError> {
        if !enabled(project)? {
            return Ok(None);
        }
        let init = receipt::load(&project.root)?
            .ok_or_else(|| error("missing generation initialization"))?;
        let before = Snapshot::decode(
            &init,
            &read_text(&project.root, CHECKPOINT, 16 * 1024)?,
            &read_text(&project.root, JOURNAL, LIMIT)?,
        )?;
        before.require_state(&project.state)?;
        if before.receipts.iter().any(|r| r.body.run == run) {
            return Err(error(
                "this generation operation was already committed; it cannot allocate another round",
            ));
        }
        let original = read_text(&project.root, QUESTIONS, crate::knowledge::MAX_TEXT_BYTES)?;
        if project
            .catalogue
            .as_ref()
            .and_then(|c| c.entry(QUESTIONS))
            .and_then(|e| e.expected_hash.as_ref())
            != Some(&sha256_hex(original.as_bytes()))
        {
            return Err(error(
                "generation cannot adopt a dirty canonical question store",
            ));
        }
        let prior: stores::Questions = stores::parse(QUESTIONS, &original)?;
        if prior != project.questions {
            return Err(error("loaded generation question store changed"));
        }
        for (path, _) in &changes.files {
            let leaf = path.rsplit('/').next().unwrap_or("");
            if !path.starts_with("docs/interview/")
                || !(leaf == "adhoc.md" || (leaf.starts_with("round-") && leaf.ends_with(".md")))
            {
                continue;
            }
            let actual =
                crate::fsio::read_project(&project.root, path, crate::knowledge::MAX_TEXT_BYTES)?;
            let expected = project
                .catalogue
                .as_ref()
                .and_then(|c| c.entry(path))
                .and_then(|e| e.expected_hash.as_ref());
            if actual.as_ref().map(|b| sha256_hex(b)).as_ref() != expected {
                return Err(error(
                    "generation cannot adopt a dirty, missing or unregistered affected round",
                ));
            }
        }
        let text = changes
            .files
            .iter()
            .find(|(p, _)| p == QUESTIONS)
            .ok_or_else(|| error("producer omitted its question store"))?;
        let mut questions: stores::Questions = stores::parse(QUESTIONS, &text.1)?;
        let old: BTreeMap<_, _> = prior.items.iter().map(|q| (q.id.as_str(), q)).collect();
        if old.len() != prior.items.len()
            || questions
                .items
                .iter()
                .map(|q| &q.id)
                .collect::<BTreeSet<_>>()
                .len()
                != questions.items.len()
        {
            return Err(error(
                "generation requires unique canonical question identities",
            ));
        }
        if old.values().any(|old| {
            questions
                .items
                .iter()
                .find(|q| q.id == old.id)
                .is_none_or(|new| !lifecycle_only(old, new))
        }) {
            return Err(error(
                "reviewed round changed an existing question without a successor generation",
            ));
        }
        let mut store = Store::open_write(&project.root)?;
        store.require_capture_prefix()?;
        store
            .objects
            .publish(&sha256_hex(original.as_bytes()), original.as_bytes())?;
        let mut pairs = BTreeMap::new();
        for q in questions
            .items
            .iter_mut()
            .filter(|q| !old.contains_key(q.id.as_str()))
        {
            let context = question_context_from_row(q, scope)
                .ok_or_else(|| error("generated question has invalid semantic context"))?;
            let (path, _) = q
                .answer_ref
                .split_once('#')
                .ok_or_else(|| error("generated question has no canonical reference"))?;
            let round = changes
                .files
                .iter()
                .find(|(p, _)| p == path)
                .ok_or_else(|| error("producer omitted the actual question round"))?;
            let pair = QuestionPairEvidence::from_round(context, &q.answer_ref, &round.1)?;
            store.capture_question_pair(&pair)?;
            q.extra.insert("generation_operation".into(), run.into());
            q.extra.insert("generation_pair".into(), pair.id().into());
            pairs.insert(q.id.clone(), pair.id().into());
        }
        if pairs.len() > 128 {
            return Err(error("generation pair population exceeds its bound"));
        }
        for (path, text) in &mut changes.files {
            if path == QUESTIONS {
                *text = stores::write(&questions);
            }
            if path == "docs/questions.md" {
                *text = views::questions(&questions);
            }
        }
        Ok(Some(Self {
            init,
            before,
            before_questions: sha256_hex(original.as_bytes()),
            pairs,
        }))
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn finish(
        self,
        root: &Path,
        ledger: &Ledger,
        files: &[CodeFile],
        summary: Option<&crate::interview::RoundSummary>,
        diagrams: Option<&[String]>,
        document: Option<&crate::execution::publication::round::DraftPublication>,
        removed: &BTreeMap<String, String>,
    ) -> Result<Transition, CoreError> {
        let outputs: BTreeMap<_, _> = files
            .iter()
            .map(|f| (f.path.clone(), sha256_hex(f.content.as_bytes())))
            .collect();
        if outputs.len() != files.len() {
            return Err(error("generation has duplicate output paths"));
        }
        let body = Body {
            domain: DOMAIN.into(),
            initialization: self.init.id.clone(),
            sequence: self.before.receipts.len() + 1,
            previous: self.before.receipts.last().map(|r| r.id.clone()),
            run: operation_id(ledger)?,
            source_run: document.is_some().then(|| ledger.run_id.clone()),
            selection: None,
            scope: ledger.scope.clone(),
            artifact: ledger.artifact.clone(),
            candidate: ledger
                .attempts
                .last()
                .ok_or_else(|| error("generation has no reviewed candidate"))?
                .artifact_hash
                .clone(),
            review_kind: ledger.kind.clone(),
            summary: summary.cloned(),
            diagrams: diagrams.map(<[String]>::to_vec),
            document: document.cloned(),
            before_questions: self.before_questions.clone(),
            pairs: self.pairs.clone(),
            outputs,
            removed_outputs: removed
                .iter()
                .map(|(p, t)| (p.clone(), sha256_hex(t.as_bytes())))
                .collect(),
        };
        self.retain(root, body, files, removed)
    }
    pub(crate) fn finish_selection(
        self,
        root: &Path,
        origin: &crate::knowledge::selection::Origin,
        binding: &crate::knowledge::selection::Binding,
        files: &[CodeFile],
    ) -> Result<Transition, CoreError> {
        let outputs: BTreeMap<_, _> = files
            .iter()
            .map(|f| (f.path.clone(), sha256_hex(f.content.as_bytes())))
            .collect();
        if outputs.len() != files.len() {
            return Err(error("selection has duplicate outputs"));
        }
        let body = Body {
            domain: DOMAIN.into(),
            initialization: self.init.id.clone(),
            sequence: self.before.receipts.len() + 1,
            previous: self.before.receipts.last().map(|r| r.id.clone()),
            run: origin.operation(),
            source_run: Some(binding.source_run.clone()),
            selection: Some(origin.clone()),
            scope: binding.scope.clone(),
            artifact: binding.source_artifact.clone(),
            candidate: binding.attempt_hash.clone(),
            review_kind: "selected_finding".into(),
            summary: None,
            diagrams: None,
            document: None,
            before_questions: self.before_questions.clone(),
            pairs: self.pairs.clone(),
            outputs,
            removed_outputs: BTreeMap::new(),
        };
        self.retain(root, body, files, &BTreeMap::new())
    }
    fn retain(
        self,
        root: &Path,
        body: Body,
        files: &[CodeFile],
        removed: &BTreeMap<String, String>,
    ) -> Result<Transition, CoreError> {
        let receipt = Receipt {
            id: json_hash(&body)?,
            body,
        };
        receipt.validate()?;
        let store = Store::open_write(root)?;
        store.require_capture_prefix()?;
        let mut total = 0usize;
        for f in files {
            total = total.saturating_add(f.content.len());
            if total > 32 * 1024 * 1024 {
                return Err(error("generation originals exceed their byte budget"));
            }
            store
                .objects
                .publish(&sha256_hex(f.content.as_bytes()), f.content.as_bytes())?;
        }
        for text in removed.values() {
            total = total.saturating_add(text.len());
            if total > 32 * 1024 * 1024 {
                return Err(error("generation originals exceed their byte budget"));
            }
            store
                .objects
                .publish(&sha256_hex(text.as_bytes()), text.as_bytes())?;
        }
        store
            .objects
            .publish(&receipt.id, encode(&receipt.body)?.as_bytes())?;
        Ok(Transition {
            init: self.init,
            before_journal: self.before.journal,
            before_checkpoint: self.before.checkpoint,
            receipt,
        })
    }
}
impl Transition {
    pub(crate) fn require_before_state(
        &self,
        state: &crate::state::StateFile,
    ) -> Result<(), CoreError> {
        Snapshot::decode(&self.init, &self.before_checkpoint, &self.before_journal)?
            .require_state(state)
    }
    pub(crate) fn baselines(&self) -> Result<[(String, String); 4], CoreError> {
        Ok([
            (
                CHECKPOINT.into(),
                sha256_hex(self.before_checkpoint.as_bytes()),
            ),
            (JOURNAL.into(), sha256_hex(self.before_journal.as_bytes())),
            (QUESTIONS.into(), self.receipt.body.before_questions.clone()),
            (receipt::PATH.into(), sha256_hex(&self.init.encoded()?)),
        ])
    }
    pub(crate) fn wrap(&self, files: Vec<CodeFile>) -> Result<Vec<CodeFile>, CoreError> {
        self.validate(&files)?;
        let mut journal = self.before_journal.clone();
        journal.push_str(&encode(&self.receipt)?);
        journal.push('\n');
        if journal.len() > LIMIT {
            return Err(error("generation journal storage budget exceeded"));
        }
        let checkpoint = encode(&Checkpoint {
            version: 1,
            sequence: self.receipt.body.sequence,
            head: Some(self.receipt.id.clone()),
            journal_sha256: sha256_hex(journal.as_bytes()),
        })?;
        let mut result = vec![CodeFile {
            path: JOURNAL.into(),
            content: journal,
        }];
        result.extend(files);
        result.push(CodeFile {
            path: CHECKPOINT.into(),
            content: checkpoint,
        });
        Ok(result)
    }
    pub(crate) fn validate(&self, files: &[CodeFile]) -> Result<(), CoreError> {
        let before = Snapshot::decode(&self.init, &self.before_checkpoint, &self.before_journal)?;
        self.receipt.validate()?;
        let r = &self.receipt.body;
        let state = files
            .iter()
            .find(|f| f.path == crate::project::STATE)
            .ok_or_else(|| error("generation has no final STATE output"))?;
        let state = crate::state::StateFile::parse(crate::project::STATE, &state.content)?;
        require_state_prefix(&state, r.sequence, Some(&r.run))?;
        if r.initialization != self.init.id
            || r.sequence != before.receipts.len() + 1
            || r.previous != before.receipts.last().map(|r| r.id.clone())
            || before.receipts.iter().any(|old| old.body.run == r.run)
            || r.outputs
                != files
                    .iter()
                    .map(|f| (f.path.clone(), sha256_hex(f.content.as_bytes())))
                    .collect()
            || r.outputs.len() != files.len()
        {
            return Err(error(
                "generation transition differs from its frozen output population",
            ));
        }
        Ok(())
    }
    pub(crate) fn matches_review(&self, ledger: &Ledger) -> bool {
        let b = &self.receipt.body;
        b.selection.is_none()
            && b.source_run.as_deref().unwrap_or(&b.run) == ledger.run_id
            && operation_id(ledger).is_ok_and(|id| id == b.run)
            && b.review_kind == ledger.kind
            && b.scope == ledger.scope
            && b.artifact == ledger.artifact
            && ledger
                .attempts
                .last()
                .is_some_and(|a| a.artifact_hash == b.candidate)
    }
    pub(crate) fn selection(&self) -> Option<&crate::knowledge::selection::Origin> {
        self.receipt.body.selection.as_ref()
    }
    pub(crate) fn removed_outputs(&self) -> &BTreeMap<String, String> {
        &self.receipt.body.removed_outputs
    }
    pub(crate) fn document(
        &self,
    ) -> Option<&crate::execution::publication::round::DraftPublication> {
        self.receipt.body.document.as_ref()
    }
    pub(crate) fn diagrams(&self) -> Option<&[String]> {
        self.receipt.body.diagrams.as_deref()
    }
    pub(crate) fn summary(&self) -> Option<&crate::interview::RoundSummary> {
        self.receipt.body.summary.as_ref()
    }
    pub(crate) fn verify_retained(
        &self,
        mut read: impl FnMut(&str) -> Result<Vec<u8>, CoreError>,
    ) -> Result<(), CoreError> {
        if read(receipt::PATH)? != self.init.encoded()? {
            return Err(error("generation initialization changed"));
        }
        let object = |read: &mut dyn FnMut(&str) -> Result<Vec<u8>, CoreError>,
                      id: &str|
         -> Result<Vec<u8>, CoreError> {
            if !digest(id) {
                return Err(error("invalid generation object reference"));
            }
            let bytes = read(&format!(".qboot/knowledge/objects/{id}"))?;
            if sha256_hex(&bytes) != id {
                return Err(error("retained generation original changed"));
            }
            Ok(bytes)
        };
        let b = &self.receipt.body;
        if object(&mut read, &self.receipt.id)? != encode(b)?.as_bytes() {
            return Err(error("retained generation operation differs"));
        }
        for id in b.removed_outputs.values() {
            object(&mut read, id)?;
        }
        let original = object(&mut read, &b.before_questions)?;
        let original = std::str::from_utf8(&original).map_err(io)?;
        let before: stores::Questions = stores::parse(QUESTIONS, original)?;
        let mut originals = BTreeMap::new();
        for (path, id) in &b.outputs {
            originals.insert(path, object(&mut read, id)?);
        }
        let selected = if let Some(origin) = &b.selection {
            let (binding, _, state) = origin.validate(|id| object(&mut read, id))?;
            self.require_before_state(&state)?;
            let expected_questions = state
                .project
                .artifact_writes
                .get(QUESTIONS)
                .or_else(|| self.init.body.created.get(QUESTIONS));
            if binding.scope != b.scope
                || binding.source_artifact != b.artifact
                || Some(&binding.source_run) != b.source_run.as_ref()
                || binding.attempt_hash != b.candidate
                || expected_questions != Some(&b.before_questions)
            {
                return Err(error(
                    "selected-finding receipt differs from its actual source",
                ));
            }
            Some(binding)
        } else {
            None
        };
        if let Some(run) = b.source_run.as_ref().filter(|_| b.selection.is_none()) {
            let path = crate::review::ledger_path(run);
            let bytes = originals
                .get(&path)
                .ok_or_else(|| error("document generation omitted its real review original"))?;
            let ledger: Ledger =
                toml::from_str(std::str::from_utf8(bytes).map_err(io)?).map_err(io)?;
            if !self.matches_review(&ledger)
                || !matches!(
                    ledger.status,
                    crate::review::ReviewStatus::Accepted | crate::review::ReviewStatus::Overridden
                )
            {
                return Err(error(
                    "retained document review differs from its actual accepted revision",
                ));
            }
        }
        let final_bytes = originals
            .get(&QUESTIONS.to_string())
            .ok_or_else(|| error("generation has no retained question store"))?;
        let after: stores::Questions =
            stores::parse(QUESTIONS, std::str::from_utf8(final_bytes).map_err(io)?)?;
        let previous: BTreeMap<_, _> = before.items.iter().map(|q| (&q.id, q)).collect();
        if previous.len() != before.items.len()
            || after
                .items
                .iter()
                .map(|q| &q.id)
                .collect::<BTreeSet<_>>()
                .len()
                != after.items.len()
            || previous.values().any(|q| {
                after
                    .items
                    .iter()
                    .find(|a| a.id == q.id)
                    .is_none_or(|new| !lifecycle_only(q, new))
            })
            || after
                .items
                .iter()
                .filter(|q| !previous.contains_key(&q.id))
                .map(|q| q.id.clone())
                .collect::<BTreeSet<_>>()
                != b.pairs.keys().cloned().collect()
        {
            return Err(error(
                "generation operation does not bind its exact new question population",
            ));
        }
        for q in after.items.iter().filter(|q| b.pairs.contains_key(&q.id)) {
            let id = &b.pairs[&q.id];
            if q.extra
                .get("generation_operation")
                .and_then(toml::Value::as_str)
                != Some(b.run.as_str())
                || q.extra.get("generation_pair").and_then(toml::Value::as_str) != Some(id.as_str())
            {
                return Err(error(
                    "canonical generation references differ from the committed operation",
                ));
            }
            if let Some(binding) = &selected {
                let prompt = binding
                    .finding
                    .question_prompt
                    .as_ref()
                    .ok_or_else(|| error("selected prompt missing"))?;
                if q.text != prompt.question
                    || q.why
                        != crate::operator_question::canonical_why(
                            &prompt.why,
                            &prompt.recommendation_reason,
                        )
                    || q.options != prompt.options
                    || q.proposed_default != prompt.proposed_default
                    || q.origin != "review"
                    || q.extra.get("review_finding").and_then(toml::Value::as_str)
                        != b.selection.as_ref().map(|s| s.selection.as_str())
                    || q.extra
                        .get("review_source_run")
                        .and_then(toml::Value::as_str)
                        != Some(binding.source_run.as_str())
                {
                    return Err(error(
                        "selected question is not the literal verified prompt",
                    ));
                }
            }
            let context = question_context_from_row(q, &b.scope)
                .ok_or_else(|| error("invalid retained question context"))?;
            let path = q
                .answer_ref
                .split_once('#')
                .ok_or_else(|| error("invalid retained question reference"))?
                .0
                .to_string();
            let round = originals
                .get(&path)
                .ok_or_else(|| error("generation omitted its actual round original"))?;
            let pair = QuestionPairEvidence::from_round(
                context,
                &q.answer_ref,
                std::str::from_utf8(round).map_err(io)?,
            )?;
            if pair.id() != id
                || object(&mut read, id)? != pair.metadata()?
                || object(&mut read, pair.block_sha256())? != pair.block().as_bytes()
            {
                return Err(error(
                    "generation pair differs from its actual producer buffers",
                ));
            }
        }
        Ok(())
    }
}

fn read_held(
    store: &Store,
    path: &str,
    remaining: &mut usize,
) -> Result<Option<Vec<u8>>, CoreError> {
    if *remaining == 0 {
        return Err(error("generation read budget is exhausted"));
    }
    match crate::fsio::confined::inspect_at(&store.root.0, path, (*remaining).min(LIMIT)) {
        Ok(file) => {
            if let Some(f) = &file {
                *remaining -= f.bytes.len();
                if path.starts_with(".qboot/knowledge/objects/") && f.mode != 0o600 {
                    *remaining = 0;
                    return Err(error("retained generation object mode changed"));
                }
            }
            Ok(file.map(|f| f.bytes))
        }
        Err(e) => {
            *remaining = 0;
            Err(e)
        }
    }
}
impl Store {
    /// Resolve the canonical row and the committed operation from this held
    /// project root. Merely retaining or copying a pair cannot admit it. This is
    /// generation evidence, not an answer submission or design approval.
    pub fn generated_question_pair(
        &self,
        qid: &str,
        scope: &str,
    ) -> Result<QuestionPairEvidence, CoreError> {
        let mut remaining = 64 * 1024 * 1024;
        self.generated_question_pair_bounded(qid, scope, &mut remaining)
    }
    fn generated_question_pair_bounded(
        &self,
        qid: &str,
        scope: &str,
        remaining: &mut usize,
    ) -> Result<QuestionPairEvidence, CoreError> {
        if read_held(self, ".qboot/execution/publication.json", remaining)?.is_some() {
            return Err(error("question publication needs writable recovery"));
        }
        let mut read = |path: &str| {
            read_held(self, path, remaining)?
                .ok_or_else(|| error(format!("generation input {path} is missing")))
        };
        let init_bytes = read(receipt::PATH)?;
        let init: receipt::Receipt = serde_json::from_slice(&init_bytes).map_err(io)?;
        if init.encoded()? != init_bytes {
            return Err(error("generation initialization encoding changed"));
        }
        let state_bytes = read(crate::project::STATE)?;
        let state = crate::state::StateFile::parse(
            crate::project::STATE,
            std::str::from_utf8(&state_bytes).map_err(io)?,
        )?;
        if state
            .project
            .extra
            .get(MARKER)
            .and_then(toml::Value::as_integer)
            != Some(1)
        {
            return Err(error("question generation is not activated"));
        }
        let cp = read(CHECKPOINT)?;
        let journal = read(JOURNAL)?;
        let snapshot = Snapshot::decode(
            &init,
            std::str::from_utf8(&cp).map_err(io)?,
            std::str::from_utf8(&journal).map_err(io)?,
        )?;
        snapshot.require_state(&state)?;
        let questions_bytes = read(QUESTIONS)?;
        let expected = state
            .project
            .artifact_writes
            .get(QUESTIONS)
            .or_else(|| init.body.created.get(QUESTIONS));
        if expected != Some(&sha256_hex(&questions_bytes)) {
            return Err(error("canonical question store has an unaccepted edit"));
        }
        let questions: stores::Questions = stores::parse(
            QUESTIONS,
            std::str::from_utf8(&questions_bytes).map_err(io)?,
        )?;
        let mut matches = questions.items.iter().filter(|q| q.id == qid);
        let row = matches
            .next()
            .ok_or_else(|| error("canonical question is missing"))?;
        if matches.next().is_some() {
            return Err(error("canonical question identity is ambiguous"));
        }
        let context = question_context_from_row(row, scope)
            .ok_or_else(|| error("canonical question is outside the requested scope"))?;
        let run = row
            .extra
            .get("generation_operation")
            .and_then(toml::Value::as_str)
            .ok_or_else(|| error("question has no generation operation"))?;
        let pair_id = row
            .extra
            .get("generation_pair")
            .and_then(toml::Value::as_str)
            .ok_or_else(|| error("question has no generation pair"))?;
        let index = snapshot
            .receipts
            .iter()
            .position(|r| r.body.run == run)
            .ok_or_else(|| error("question operation is not in the committed generation prefix"))?;
        let operation = &snapshot.receipts[index];
        if operation.body.scope != scope
            || operation.body.pairs.get(qid).map(String::as_str) != Some(pair_id)
        {
            return Err(error(
                "question pair is not a member of its committed operation",
            ));
        }
        let before_journal = snapshot.receipts[..index]
            .iter()
            .map(encode)
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .map(|s| s + "\n")
            .collect::<String>();
        let before_checkpoint = encode(&Checkpoint {
            version: 1,
            sequence: index,
            head: operation.body.previous.clone(),
            journal_sha256: sha256_hex(before_journal.as_bytes()),
        })?;
        let transition = Transition {
            init,
            before_journal,
            before_checkpoint,
            receipt: operation.clone(),
        };
        transition.verify_retained(&mut read)?;
        let metadata = read(&format!(".qboot/knowledge/objects/{pair_id}"))?;
        let block_id = QuestionPairEvidence::block_reference(pair_id, &metadata)?;
        let block = read(&format!(".qboot/knowledge/objects/{block_id}"))?;
        let pair = QuestionPairEvidence::decode(pair_id, &metadata, &block)?;
        if pair.question() != &context || pair.answer_ref() != row.answer_ref {
            return Err(error(
                "canonical question meaning differs from its generated pair",
            ));
        }
        let path = row
            .answer_ref
            .split_once('#')
            .ok_or_else(|| error("question reference is missing"))?
            .0;
        let round = read(path)?;
        if state.project.artifact_writes.get(path) != Some(&sha256_hex(&round)) {
            return Err(error("question round has an unaccepted edit"));
        }
        if QuestionPairEvidence::from_round(
            context,
            &row.answer_ref,
            std::str::from_utf8(&round).map_err(io)?,
        )? != pair
        {
            return Err(error(
                "current question block differs from its generated original",
            ));
        }
        Ok(pair)
    }
}

pub(crate) fn committed_question_outcome(
    project: &Project,
    ledger: &Ledger,
    value: &serde_json::Value,
) -> Result<Option<crate::engine::Outcome>, CoreError> {
    committed_review_outcome_for(project, ledger, &crate::review::artifact_hash(value))
}

/// A finding may retain its real committed parent's evidence while later
/// generation operations advance the shared journal. Never discard an observed
/// prefix merely because a source ledger names it: verify that source operation.
pub(crate) fn committed_review_outcome(
    project: &Project,
    ledger: &Ledger,
) -> Result<Option<crate::engine::Outcome>, CoreError> {
    let Some(attempt) = ledger.attempts.last() else {
        return Ok(None);
    };
    committed_review_outcome_for(project, ledger, &attempt.artifact_hash)
}

fn committed_review_outcome_for(
    project: &Project,
    ledger: &Ledger,
    candidate: &str,
) -> Result<Option<crate::engine::Outcome>, CoreError> {
    if !enabled(project)? {
        return Ok(None);
    }
    let operation_run = operation_id(ledger)?;
    // Fresh initialized projects need not have an object directory yet. Inspect
    // the anchored journal without opening/creating a capture Store first.
    let initial = receipt::load(&project.root)?
        .ok_or_else(|| error("generation initialization is missing"))?;
    let observed = Snapshot::decode(
        &initial,
        &read_text(&project.root, CHECKPOINT, 16 * 1024)?,
        &read_text(&project.root, JOURNAL, LIMIT)?,
    )?;
    observed.require_state(&project.state)?;
    if !observed
        .receipts
        .iter()
        .any(|r| r.body.run == operation_run)
    {
        return Ok(None);
    }
    let store = Store::open_read(&project.root)?;
    let mut remaining = 64 * 1024 * 1024;
    if read_held(&store, ".qboot/execution/publication.json", &mut remaining)?.is_some() {
        return Err(error("question publication needs writable recovery"));
    }
    let mut read = |path: &str| {
        read_held(&store, path, &mut remaining)?
            .ok_or_else(|| error(format!("generation input {path} is missing")))
    };
    let init_bytes = read(receipt::PATH)?;
    let init: receipt::Receipt = serde_json::from_slice(&init_bytes).map_err(io)?;
    if init.encoded()? != init_bytes {
        return Err(error("generation initialization encoding changed"));
    }
    let cp = read(CHECKPOINT)?;
    let journal = read(JOURNAL)?;
    let snapshot = Snapshot::decode(
        &init,
        std::str::from_utf8(&cp).map_err(io)?,
        std::str::from_utf8(&journal).map_err(io)?,
    )?;
    if snapshot.journal != observed.journal
        || snapshot.checkpoint != observed.checkpoint
        || init != initial
    {
        return Err(error("generation retry history changed during inspection"));
    }
    let Some(index) = snapshot
        .receipts
        .iter()
        .position(|r| r.body.run == operation_run)
    else {
        return Ok(None);
    };
    let operation = &snapshot.receipts[index];
    let before_journal = snapshot.receipts[..index]
        .iter()
        .map(encode)
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|s| s + "\n")
        .collect::<String>();
    let before_checkpoint = encode(&Checkpoint {
        version: 1,
        sequence: index,
        head: operation.body.previous.clone(),
        journal_sha256: sha256_hex(before_journal.as_bytes()),
    })?;
    let transition = Transition {
        init,
        before_journal,
        before_checkpoint,
        receipt: operation.clone(),
    };
    if !transition.matches_review(ledger) || operation.body.candidate != candidate {
        return Err(error(
            "generation retry changed the committed candidate or review identity",
        ));
    }
    transition.verify_retained(&mut read)?;
    if let Some(summary) = &operation.body.summary {
        return Ok(Some(crate::engine::Outcome::Analysed {
            summary: summary.clone(),
        }));
    }
    if operation.body.review_kind == "question_framing" {
        return Ok(Some(crate::engine::Outcome::Done));
    }
    if let Some(document) = &operation.body.document {
        return Ok(Some(crate::engine::Outcome::Drafted {
            documents: document.documents.clone(),
            questions: document.questions.clone(),
        }));
    }
    if let Some(names) = &operation.body.diagrams {
        let bytes = read(&format!(
            ".qboot/knowledge/objects/{}",
            operation.body.outputs[QUESTIONS]
        ))?;
        let questions: stores::Questions =
            stores::parse(QUESTIONS, std::str::from_utf8(&bytes).map_err(io)?)?;
        return Ok(Some(crate::engine::Outcome::Drawn {
            diagrams: names.clone(),
            questions: questions
                .items
                .into_iter()
                .filter(|q| operation.body.pairs.contains_key(&q.id))
                .map(|q| q.id)
                .collect(),
        }));
    }
    let round_hash = operation
        .body
        .outputs
        .get(&operation.body.artifact)
        .ok_or_else(|| error("generation receipt has no original reviewed round"))?;
    let round = read(&format!(".qboot/knowledge/objects/{round_hash}"))?;
    let round = crate::formats::round::RoundFile::parse(
        &operation.body.artifact,
        std::str::from_utf8(&round).map_err(io)?,
    )?;
    if round.layer != operation.body.scope
        || round.number == 0
        || crate::interview::round_path(&round.layer, round.number) != operation.body.artifact
    {
        return Err(error("generation retry has a mismatched round identity"));
    }
    let questions_hash = &operation.body.outputs[QUESTIONS];
    let questions = read(&format!(".qboot/knowledge/objects/{questions_hash}"))?;
    let questions: stores::Questions =
        stores::parse(QUESTIONS, std::str::from_utf8(&questions).map_err(io)?)?;
    let ids = questions
        .items
        .into_iter()
        .filter(|q| operation.body.pairs.contains_key(&q.id))
        .map(|q| q.id)
        .collect();
    Ok(Some(crate::engine::Outcome::Round {
        round: round.number,
        questions: ids,
    }))
}

pub(crate) fn retain_selection(
    project: &Project,
    binding: &crate::knowledge::selection::Binding,
    ledger: &str,
    state: &str,
) -> Result<crate::knowledge::selection::Origin, CoreError> {
    let (origin, originals) =
        crate::knowledge::selection::Origin::originals(binding, ledger, state)?;
    let store = Store::open_write(&project.root)?;
    store.require_capture_prefix()?;
    for (id, bytes) in originals {
        store.objects.publish(&id, &bytes)?;
    }
    Ok(origin)
}

/// A repeated selection acknowledges retained framework evidence before current
/// source checks. It never restores the old canonical row, answer or review.
pub(crate) fn committed_selection(
    project: &Project,
    artifact: &str,
    source_run: &str,
    index: u32,
    finding: &crate::review::FindingRecord,
    layer: crate::Layer,
) -> Result<bool, CoreError> {
    if !enabled(project)? {
        return Ok(false);
    }
    let store = Store::open_read(&project.root)?;
    let mut remaining = 64 * 1024 * 1024;
    if read_held(
        &store,
        crate::execution::publication::INTENT,
        &mut remaining,
    )?
    .is_some()
    {
        return Err(error(
            "selected-question publication needs writable recovery",
        ));
    }
    let mut read = |path: &str| {
        read_held(&store, path, &mut remaining)?
            .ok_or_else(|| error(format!("generation input {path} is missing")))
    };
    let bytes = read(receipt::PATH)?;
    let init: receipt::Receipt = serde_json::from_slice(&bytes).map_err(io)?;
    if init.encoded()? != bytes {
        return Err(error("generation initialization encoding changed"));
    }
    let checkpoint = read(CHECKPOINT)?;
    let journal = read(JOURNAL)?;
    let snapshot = Snapshot::decode(
        &init,
        std::str::from_utf8(&checkpoint).map_err(io)?,
        std::str::from_utf8(&journal).map_err(io)?,
    )?;
    snapshot.require_state(&project.state)?;
    for (position, operation) in snapshot.receipts.iter().enumerate() {
        let b = &operation.body;
        let Some(origin) = b
            .selection
            .as_ref()
            .filter(|_| b.artifact == artifact && b.source_run.as_deref() == Some(source_run))
        else {
            continue;
        };
        let (binding, ledger, _) = origin.validate(|id| {
            let bytes = read(&format!(".qboot/knowledge/objects/{id}"))?;
            if sha256_hex(&bytes) != id {
                return Err(error("selected source original changed"));
            }
            Ok(bytes)
        })?;
        if &binding.finding != finding {
            continue;
        }
        let critique = ledger
            .attempts
            .iter()
            .rev()
            .find(|a| !a.lenses.is_empty())
            .ok_or_else(|| error("selected source has no critique"))?;
        let mut shown = critique.findings.clone();
        shown.sort_by_key(|f| (!f.verified(), f.severity));
        if shown.get(index as usize) != Some(finding)
            || crate::planning::scope_parts(&binding.scope).0 != crate::state::layer_key(layer)
        {
            return Err(error(
                "the displayed selected finding index or scope changed",
            ));
        }
        let before_journal = snapshot.receipts[..position]
            .iter()
            .map(encode)
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .map(|s| s + "\n")
            .collect::<String>();
        let before_checkpoint = encode(&Checkpoint {
            version: 1,
            sequence: position,
            head: b.previous.clone(),
            journal_sha256: sha256_hex(before_journal.as_bytes()),
        })?;
        let transition = Transition {
            init: init.clone(),
            before_journal,
            before_checkpoint,
            receipt: operation.clone(),
        };
        transition.verify_retained(&mut read)?;
        return Ok(true);
    }
    Ok(false)
}
