//! Semantic checks for the interviewer, the answer analyst, diagram sets, spec drafts
//! and review findings (spec/05 README).
//! Schema validation has already passed. A missing field is read as empty, and
//! these checks do not panic when a value is not the shape the schema promised.

use qboot_diagram::ir::{Body, Er, Graph, Sequence, State, Wireframe};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One semantic problem, located by a JSON pointer into the output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SemanticIssue {
    /// Stable check code, e.g. `question_batch.duplicate_question`.
    pub code: String,
    /// JSON pointer, e.g. `/questions/2/question`; empty for the root.
    pub path: String,
    pub message: String,
}

/// What the interviewer's output is checked against.
pub struct QuestionBatchContext {
    /// `[interview].batch_size`.
    pub batch_size: usize,
    /// The layer's category list (spec/06 G3), compared case-insensitively.
    pub categories: Vec<String>,
    /// Text of every open or answered question of this scope.
    pub existing_questions: Vec<String>,
    /// Every requirement, assumption and question ID that exists (for `between`).
    pub known_ids: Vec<String>,
    /// Contradictions already raised that are still open or were skipped.
    pub earlier_contradictions: Vec<EarlierContradiction>,
}

/// A contradiction question raised before (spec/03 §3b), for repeat checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlierContradiction {
    /// The ad-hoc question that asks about it.
    pub qid: String,
    /// The IDs it named.
    pub between: Vec<String>,
    /// The user skipped it (otherwise it is still open).
    pub skipped: bool,
}

pub fn question_batch(output: &Value, ctx: &QuestionBatchContext) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    issues.extend(crate::operator_question::check_array(output, "questions"));
    check_questions(output, ctx, &mut issues);
    check_between(output, ctx, &mut issues);
    check_contradictions(
        output,
        "question_batch",
        &ctx.earlier_contradictions,
        &mut issues,
    );
    issues
}

/// How a question of this round was answered (spec/04 §3 grammar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerKind {
    Unanswered,
    Default,
    Skip,
    Option,
    Free,
}

pub struct AnswerAnalysisContext {
    /// Question IDs of this round (including ad-hoc questions ingested with it).
    pub round_qids: Vec<String>,
    /// Each answered question of this round and how it was answered.
    pub answers: Vec<(String, AnswerKind)>,
    /// IDs of requirements that exist and are `active`.
    pub active_requirements: Vec<String>,
    /// Active requirements owned by this scope; only these may be superseded.
    pub supersedable_requirements: Vec<String>,
    /// IDs of requirements that exist but are superseded.
    pub superseded_requirements: Vec<String>,
    /// The questions being analysed (id, text): a contradiction must not ask
    /// one of them again.
    pub analysed_questions: Vec<(String, String)>,
    /// IDs of active assumptions of this scope, the only ones `retired` may name.
    pub active_assumptions: Vec<String>,
    /// Contradictions already raised that are still open or were skipped.
    pub earlier_contradictions: Vec<EarlierContradiction>,
}

pub fn answer_analysis(output: &Value, ctx: &AnswerAnalysisContext) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    // Keys and cited sources are collected while the requirements array is read,
    // then the later sections are checked against them.
    let (keys, cited) = check_requirements(output, ctx, &mut issues);
    check_superseded(output, ctx, &keys, &mut issues);
    check_retired(output, ctx, &mut issues);
    let assumption_sources = check_assumptions(output, ctx, &mut issues);
    check_missing_assumptions(ctx, &assumption_sources, &mut issues);
    // An explicit category update covers every free or option answer (spec/05).
    if !has_entries(output, "category_updates") {
        check_unused_answers(ctx, &cited, &mut issues);
    }
    check_contradictions(
        output,
        "answer_analysis",
        &ctx.earlier_contradictions,
        &mut issues,
    );
    check_contradiction_answered(output, ctx, &mut issues);
    issues
}

/// Words a contradiction question needs when it does not end with `?`.
const MIN_QUESTION_WORDS: usize = 4;

/// An ID, key or slug standing in for a question (`Q-VIS-007`, `tmp:2`,
/// `q-1-actors`), or a short fragment that asks nothing.
fn not_a_question(text: &str) -> bool {
    let words = text.split_whitespace().count();
    words < 2 || (words < MIN_QUESTION_WORDS && !text.ends_with('?'))
}

/// The same contradiction again: it shares at least half of the smaller `between`
/// set with one already raised, or names that contradiction's question.
fn repeats(between: &[&str], earlier: &EarlierContradiction) -> bool {
    if between.iter().any(|id| *id == earlier.qid) {
        return true;
    }
    let shared = between
        .iter()
        .filter(|id| earlier.between.iter().any(|e| e == *id))
        .count();
    let smaller = between.len().min(earlier.between.len());
    smaller > 0 && shared * 2 >= smaller
}

/// Contradiction questions must be real questions, and a contradiction that is
/// still open or that the user skipped must not be raised again (spec/03 §3b).
fn check_contradictions(
    output: &Value,
    role: &str,
    earlier: &[EarlierContradiction],
    issues: &mut Vec<SemanticIssue>,
) {
    for (index, contradiction) in entries(output, "contradictions").iter().enumerate() {
        issues.extend(crate::operator_question::check(
            contradiction,
            &format!("/contradictions/{index}"),
        ));
        let question = field(contradiction, "question").trim();
        if not_a_question(question) {
            issues.push(issue(
                &format!("{role}.contradiction_not_a_question"),
                format!("/contradictions/{index}/question"),
                format!(
                    "\"{question}\" is not a question the user can answer, so write the question in plain words, naming the conflicting statements and ending with \"?\"."
                ),
            ));
        }
        let between: Vec<&str> = entries(contradiction, "between")
            .iter()
            .map(text_of)
            .collect();
        if let Some(e) = earlier.iter().find(|e| repeats(&between, e)) {
            let state = if e.skipped {
                "the user skipped it, so it stays an open assumption"
            } else {
                "it is still waiting for an answer"
            };
            issues.push(issue(
                &format!("{role}.contradiction_repeated"),
                format!("/contradictions/{index}/between"),
                format!(
                    "This contradiction was already raised as {} ({state}), so remove it from contradictions.",
                    e.qid
                ),
            ));
        }
    }
}

/// Lowercase, punctuation removed, whitespace collapsed.
///
/// Letters and digits are kept. Anything else that is not whitespace is
/// punctuation or a symbol and is deleted. Whitespace runs become one space,
/// and the ends are trimmed.
pub fn normalise(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut spaced = false;
    for c in text.chars() {
        if c.is_whitespace() {
            spaced = !out.is_empty();
            continue;
        }
        if !c.is_alphanumeric() {
            continue;
        }
        if spaced {
            out.push(' ');
            spaced = false;
        }
        for lower in c.to_lowercase() {
            out.push(lower);
        }
    }
    out
}

/// Similarity of two texts in 0.0..=1.0 after `normalise`: 1 − (Levenshtein distance /
/// length of the longer string), on chars. Levenshtein is a two-row DP.
pub fn similarity(a: &str, b: &str) -> f64 {
    let a = normalise(a);
    let b = normalise(b);
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let longer = a.len().max(b.len());
    if longer == 0 {
        return 1.0;
    }
    let distance = levenshtein(&a, &b);
    1.0 - (distance as f64) / (longer as f64)
}

/// Questions this similar or more are duplicates (spec/05 README).
pub const DUPLICATE_SIMILARITY: f64 = 0.9;

fn issue(code: &str, path: impl Into<String>, message: impl Into<String>) -> SemanticIssue {
    SemanticIssue {
        code: code.to_string(),
        path: path.into(),
        message: message.into(),
    }
}

fn entries<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    match value.get(key).and_then(Value::as_array) {
        Some(items) => items.as_slice(),
        None => &[],
    }
}

fn has_entries(value: &Value, key: &str) -> bool {
    value
        .get(key)
        .and_then(Value::as_array)
        .is_some_and(|items| !items.is_empty())
}

fn field<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn text_of(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}

fn contains_str(ids: &[String], id: &str) -> bool {
    ids.iter().any(|candidate| candidate == id)
}

fn is_duplicate_text(a: &str, b: &str) -> bool {
    similarity(a, b) >= DUPLICATE_SIMILARITY
}

fn first_similar<'a>(candidates: &'a [String], text: &str) -> Option<&'a str> {
    candidates
        .iter()
        .find(|candidate| is_duplicate_text(text, candidate))
        .map(String::as_str)
}

fn first_similar_ref<'a>(candidates: &[&'a str], text: &str) -> Option<&'a str> {
    candidates
        .iter()
        .copied()
        .find(|candidate| is_duplicate_text(text, candidate))
}

/// Two-row Wagner–Fischer. A transposition is two edits, not one.
fn levenshtein(a: &[char], b: &[char]) -> usize {
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let substitute = prev[j] + usize::from(ca != cb);
            let delete = prev[j + 1] + 1;
            let insert = curr[j] + 1;
            curr[j + 1] = substitute.min(delete).min(insert);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

fn check_questions(output: &Value, ctx: &QuestionBatchContext, issues: &mut Vec<SemanticIssue>) {
    let questions = entries(output, "questions");
    if questions.len() > ctx.batch_size {
        let count = questions.len();
        let limit = ctx.batch_size;
        issues.push(issue(
            "question_batch.too_many",
            "/questions",
            format!(
                "This batch has {count} questions, which is more than the configured batch size of {limit}."
            ),
        ));
    }
    let mut earlier_text: Vec<&str> = Vec::new();
    let mut earlier_keys: Vec<&str> = Vec::new();
    for (index, question) in questions.iter().enumerate() {
        check_one_question(issues, index, question, ctx, &earlier_text, &earlier_keys);
        earlier_text.push(field(question, "question"));
        earlier_keys.push(field(question, "key"));
    }
}

fn check_one_question(
    issues: &mut Vec<SemanticIssue>,
    index: usize,
    question: &Value,
    ctx: &QuestionBatchContext,
    earlier_text: &[&str],
    earlier_keys: &[&str],
) {
    let category = field(question, "category");
    // Trimmed and case-insensitive only. Internal spacing is not collapsed.
    if !category_allowed(category, &ctx.categories) {
        issues.push(issue(
            "question_batch.unknown_category",
            format!("/questions/{index}/category"),
            unknown_category_message(category, &ctx.categories),
        ));
    }

    let text = field(question, "question");
    if let Some(existing) = first_similar(&ctx.existing_questions, text) {
        issues.push(issue(
            "question_batch.duplicate_question",
            format!("/questions/{index}/question"),
            format!(
                "Question \"{text}\" is too similar to the existing question \"{existing}\", so rewrite it or drop it."
            ),
        ));
    }
    if let Some(earlier) = first_similar_ref(earlier_text, text) {
        issues.push(issue(
            "question_batch.duplicate_in_batch",
            format!("/questions/{index}/question"),
            format!(
                "Question \"{text}\" repeats the earlier question \"{earlier}\" in this batch, so rewrite it or drop it."
            ),
        ));
    }

    let key = field(question, "key");
    if earlier_keys.contains(&key) {
        issues.push(issue(
            "question_batch.duplicate_key",
            format!("/questions/{index}/key"),
            format!(
                "Key \"{key}\" is already used by an earlier question, so give this question a different key."
            ),
        ));
    }
}

fn category_allowed(category: &str, allowed: &[String]) -> bool {
    let needle = category.trim().to_lowercase();
    allowed
        .iter()
        .any(|candidate| candidate.trim().to_lowercase() == needle)
}

fn unknown_category_message(category: &str, allowed: &[String]) -> String {
    let shown = category.trim();
    let name = if shown.is_empty() {
        "\"\"".to_string()
    } else {
        format!("\"{shown}\"")
    };
    if allowed.is_empty() {
        format!("Category {name} is not in this layer's category list, which is empty.")
    } else {
        format!(
            "Category {name} is not in this layer's category list: {}.",
            allowed.join(", ")
        )
    }
}

fn check_between(output: &Value, ctx: &QuestionBatchContext, issues: &mut Vec<SemanticIssue>) {
    for (index, contradiction) in entries(output, "contradictions").iter().enumerate() {
        for (slot, id) in entries(contradiction, "between").iter().enumerate() {
            let id = text_of(id);
            if !contains_str(&ctx.known_ids, id) {
                issues.push(issue(
                    "question_batch.unknown_id",
                    format!("/contradictions/{index}/between/{slot}"),
                    format!(
                        "\"{id}\" does not match any requirement, assumption or question, so cite an id that exists."
                    ),
                ));
            }
        }
    }
}

fn check_requirements<'a>(
    output: &'a Value,
    ctx: &AnswerAnalysisContext,
    issues: &mut Vec<SemanticIssue>,
) -> (Vec<&'a str>, Vec<&'a str>) {
    let mut keys = Vec::new();
    let mut cited = Vec::new();
    for (index, requirement) in entries(output, "new_requirements").iter().enumerate() {
        let key = field(requirement, "key");
        if keys.contains(&key) {
            issues.push(issue(
                "answer_analysis.duplicate_key",
                format!("/new_requirements/{index}/key"),
                format!(
                    "Key \"{key}\" is already used by an earlier new requirement, so give this requirement a different key."
                ),
            ));
        }
        keys.push(key);
        for (slot, source) in entries(requirement, "sources").iter().enumerate() {
            let qid = text_of(source);
            cited.push(qid);
            if !contains_str(&ctx.round_qids, qid) {
                issues.push(issue(
                    "answer_analysis.source_not_in_round",
                    format!("/new_requirements/{index}/sources/{slot}"),
                    not_in_round_message(qid, &ctx.round_qids),
                ));
            }
        }
    }
    (keys, cited)
}

/// A contradiction that asks again what one of the analysed questions just
/// answered: record the answer instead.
fn check_contradiction_answered(
    output: &Value,
    ctx: &AnswerAnalysisContext,
    issues: &mut Vec<SemanticIssue>,
) {
    for (index, c) in entries(output, "contradictions").iter().enumerate() {
        let question = field(c, "question");
        if let Some((qid, _)) = ctx
            .analysed_questions
            .iter()
            .find(|(_, text)| similarity(question, text) >= 0.8)
        {
            issues.push(issue(
                "answer_analysis.contradiction_answered",
                format!("/contradictions/{index}/question"),
                format!(
                    "This asks again what {qid} just answered, so record that answer as a requirement or assumption and remove it from contradictions."
                ),
            ));
        }
    }
}

/// Every retired ID is an active assumption, listed once.
fn check_retired(output: &Value, ctx: &AnswerAnalysisContext, issues: &mut Vec<SemanticIssue>) {
    let items = entries(output, "retired");
    for (index, item) in items.iter().enumerate() {
        let id = field(item, "id");
        if items[..index].iter().any(|e| field(e, "id") == id) {
            issues.push(issue(
                "answer_analysis.retired_twice",
                format!("/retired/{index}/id"),
                format!("Assumption \"{id}\" is retired twice, so list it once."),
            ));
        } else if !contains_str(&ctx.active_assumptions, id) {
            issues.push(issue(
                "answer_analysis.retired_inactive",
                format!("/retired/{index}/id"),
                format!(
                    "\"{id}\" is not an active assumption of this layer, so retire only this layer's assumptions; an earlier layer changes only through its own interview."
                ),
            ));
        }
    }
}

fn check_superseded(
    output: &Value,
    ctx: &AnswerAnalysisContext,
    keys: &[&str],
    issues: &mut Vec<SemanticIssue>,
) {
    for (index, item) in entries(output, "superseded").iter().enumerate() {
        let old = field(item, "old");
        if contains_str(&ctx.superseded_requirements, old) {
            issues.push(issue(
                "answer_analysis.superseded_inactive",
                format!("/superseded/{index}/old"),
                format!(
                    "Requirement \"{old}\" is already superseded, so supersede an active requirement instead."
                ),
            ));
        } else if !contains_str(&ctx.active_requirements, old) {
            issues.push(issue(
                "answer_analysis.superseded_unknown",
                format!("/superseded/{index}/old"),
                format!("Requirement \"{old}\" does not exist, so it cannot be superseded."),
            ));
        } else if !contains_str(&ctx.supersedable_requirements, old) {
            issues.push(issue(
                "answer_analysis.superseded_scope",
                format!("/superseded/{index}/old"),
                format!("Requirement \"{old}\" belongs to another scope. Preserve it and add this scope's refinement as a new requirement; raise a contradiction if the upstream design must change."),
            ));
        }
        let by = field(item, "by");
        if !keys.contains(&by) {
            issues.push(issue(
                "answer_analysis.superseded_by_unknown",
                format!("/superseded/{index}/by"),
                format!(
                    "\"{by}\" is not the key of a new requirement in this output, so point it at one of this output's new requirement keys."
                ),
            ));
        }
    }
}

fn check_assumptions<'a>(
    output: &'a Value,
    ctx: &AnswerAnalysisContext,
    issues: &mut Vec<SemanticIssue>,
) -> Vec<&'a str> {
    let mut sources = Vec::new();
    for (index, assumption) in entries(output, "assumptions").iter().enumerate() {
        let source = field(assumption, "source");
        sources.push(source);
        if !contains_str(&ctx.round_qids, source) {
            issues.push(issue(
                "answer_analysis.source_not_in_round",
                format!("/assumptions/{index}/source"),
                not_in_round_message(source, &ctx.round_qids),
            ));
        }
        if let Some((because, expected)) = expected_assumption_kind(ctx, source) {
            let actual = field(assumption, "kind");
            if actual != expected {
                issues.push(issue(
                    "answer_analysis.wrong_assumption_kind",
                    format!("/assumptions/{index}/kind"),
                    format!(
                        "Assumption for {source} has kind \"{actual}\" but the answer was {because}, so the kind must be \"{expected}\"."
                    ),
                ));
            }
        }
    }
    sources
}

fn expected_assumption_kind(
    ctx: &AnswerAnalysisContext,
    qid: &str,
) -> Option<(&'static str, &'static str)> {
    let kind = ctx
        .answers
        .iter()
        .find(|(id, _)| id == qid)
        .map(|(_, kind)| *kind)?;
    match kind {
        AnswerKind::Default => Some(("accepted as the default", "default")),
        AnswerKind::Skip => Some(("skipped", "skipped")),
        AnswerKind::Unanswered | AnswerKind::Option | AnswerKind::Free => None,
    }
}

fn not_in_round_message(qid: &str, round_qids: &[String]) -> String {
    if round_qids.is_empty() {
        format!("Source \"{qid}\" is not a question of this round, which has no question ids.")
    } else {
        format!(
            "Source \"{qid}\" is not a question of this round, so cite one of {}.",
            round_qids.join(", ")
        )
    }
}

fn check_missing_assumptions(
    ctx: &AnswerAnalysisContext,
    assumption_sources: &[&str],
    issues: &mut Vec<SemanticIssue>,
) {
    for (qid, kind) in &ctx.answers {
        let message = match kind {
            AnswerKind::Default => format!(
                "Answer {qid} was accepted as the default but assumptions has no entry with source {qid} and kind \"default\"."
            ),
            AnswerKind::Skip => format!(
                "Answer {qid} was skipped but assumptions has no entry with source {qid} and kind \"skipped\"."
            ),
            AnswerKind::Unanswered | AnswerKind::Option | AnswerKind::Free => continue,
        };
        if assumption_sources.contains(&qid.as_str()) {
            continue;
        }
        issues.push(issue(
            "answer_analysis.missing_assumption",
            "/assumptions",
            message,
        ));
    }
}

fn check_unused_answers(
    ctx: &AnswerAnalysisContext,
    cited: &[&str],
    issues: &mut Vec<SemanticIssue>,
) {
    for (qid, kind) in &ctx.answers {
        let how = match kind {
            AnswerKind::Free => "free",
            AnswerKind::Option => "option",
            AnswerKind::Unanswered | AnswerKind::Default | AnswerKind::Skip => continue,
        };
        if cited.contains(&qid.as_str()) {
            continue;
        }
        issues.push(issue(
            "answer_analysis.unused_answer",
            "/new_requirements",
            format!(
                "The {how} answer {qid} is not cited by any new requirement and category_updates is empty, so cite {qid} from a requirement or add a category_updates entry."
            ),
        ));
    }
}

/// What a playback drafter's output is checked against.
pub struct DiagramSetContext {
    /// Diagrams the layer must have: (name, kind), spec/07 §5 (vision: [("context", Graph)]).
    pub required: Vec<(String, qboot_diagram::Kind)>,
    /// At least this many diagrams of a kind (architecture: one sequence).
    pub min_of_kind: Vec<(qboot_diagram::Kind, usize)>,
    /// Requirement, assumption and ADR ids that exist and are active (plain, e.g. "R-VIS-001").
    pub active_ids: Vec<String>,
    /// Open questions that exist (plain ids, e.g. "Q-VIS-009"); tagged as "?Q-VIS-009".
    pub open_questions: Vec<String>,
    /// Active requirements of this layer: each must be cited by some element or listed in not_drawn.
    pub layer_requirements: Vec<String>,
    /// AC tags are allowed (story-scope wireframes only).
    pub allow_ac: bool,
}

/// One diagram that parsed, with its index in `diagrams`.
struct ParsedDiagram {
    index: usize,
    diagram: qboot_diagram::Diagram,
}

/// A tag and the JSON pointer of that array element.
struct LocatedTag<'a> {
    path: String,
    tag: &'a str,
}

/// Semantic checks for a `diagram_set` (spec/05 README, spec/07 §5, G13a).
///
/// A diagram that does not parse is reported first and skipped. The other
/// problems follow check order, and within a check, JSON-pointer order.
pub fn diagram_set(output: &Value, ctx: &DiagramSetContext) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    issues.extend(crate::operator_question::check_array(
        output,
        "new_questions",
    ));
    let diagrams = read_diagrams(output, &mut issues);
    extend_by_path(&mut issues, duplicate_names(&diagrams));
    extend_by_path(&mut issues, element_problems(&diagrams));
    extend_by_path(&mut issues, missing_diagrams(&diagrams, ctx));
    let tags = element_tags(&diagrams);
    extend_by_path(&mut issues, unknown_tags(&tags, ctx));
    extend_by_path(&mut issues, tmp_without_question(output, &tags));
    extend_by_path(&mut issues, question_without_tmp(output, &tags));
    extend_by_path(&mut issues, requirement_not_drawn(output, ctx, &tags));
    extend_by_path(&mut issues, not_drawn_but_cited(output, &tags));
    extend_by_path(&mut issues, not_drawn_unknown(output, ctx));
    issues
}

fn read_diagrams(output: &Value, issues: &mut Vec<SemanticIssue>) -> Vec<ParsedDiagram> {
    let mut parsed = Vec::new();
    for (index, item) in entries(output, "diagrams").iter().enumerate() {
        match serde_json::from_value::<qboot_diagram::Diagram>(item.clone()) {
            Ok(diagram) => parsed.push(ParsedDiagram { index, diagram }),
            Err(_) => issues.push(issue(
                "diagram_set.invalid_diagram",
                format!("/diagrams/{index}"),
                format!(
                    "The value at /diagrams/{index} is not a diagram, so rewrite it to match the diagram schema."
                ),
            )),
        }
    }
    parsed
}

fn duplicate_names(diagrams: &[ParsedDiagram]) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    for (pos, parsed) in diagrams.iter().enumerate() {
        let name = parsed.diagram.name.as_str();
        let seen = diagrams[..pos]
            .iter()
            .any(|earlier| earlier.diagram.name == name);
        if !seen {
            continue;
        }
        let index = parsed.index;
        issues.push(issue(
            "diagram_set.duplicate_name",
            format!("/diagrams/{index}/name"),
            format!(
                "Diagram name \"{name}\" is already used by an earlier diagram, so give this diagram a different name."
            ),
        ));
    }
    issues
}

fn element_problems(diagrams: &[ParsedDiagram]) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    for parsed in diagrams {
        for problem in qboot_diagram::validate::check(&parsed.diagram) {
            let index = parsed.index;
            issues.push(issue(
                "diagram_set.invalid_element",
                join_pointer(&format!("/diagrams/{index}"), &problem.path),
                problem.message,
            ));
        }
    }
    issues
}

fn missing_diagrams(diagrams: &[ParsedDiagram], ctx: &DiagramSetContext) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    for (name, kind) in &ctx.required {
        let present = diagrams
            .iter()
            .any(|parsed| parsed.diagram.name == name.as_str() && parsed.diagram.kind == *kind);
        if present {
            continue;
        }
        let kind = kind.as_str();
        issues.push(issue(
            "diagram_set.missing_diagram",
            "/diagrams",
            format!("Diagram \"{name}\" of kind {kind} is required and is missing, so add it."),
        ));
    }
    for (kind, min) in &ctx.min_of_kind {
        let count = diagrams
            .iter()
            .filter(|parsed| parsed.diagram.kind == *kind)
            .count();
        if count >= *min {
            continue;
        }
        let kind = kind.as_str();
        issues.push(issue(
            "diagram_set.missing_diagram",
            "/diagrams",
            format!(
                "This set has {count} diagrams of kind {kind} and needs at least {min}, so add enough {kind} diagrams to reach {min}."
            ),
        ));
    }
    issues
}

fn unknown_tags(tags: &[LocatedTag<'_>], ctx: &DiagramSetContext) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    for located in tags {
        let Some(message) = unknown_tag_message(located.tag, ctx) else {
            continue;
        };
        issues.push(issue(
            "diagram_set.unknown_tag",
            located.path.clone(),
            message,
        ));
    }
    issues
}

fn unknown_tag_message(tag: &str, ctx: &DiagramSetContext) -> Option<String> {
    if tmp_key(tag).is_some() {
        return None;
    }
    if tag.starts_with("?Q-") {
        let id = tag.strip_prefix('?').unwrap_or(tag);
        if contains_str(&ctx.open_questions, id) {
            return None;
        }
        return Some(format!(
            "Tag \"{tag}\" does not name an open question, so cite an open question or replace it with a ?tmp:N tag and a new_questions entry."
        ));
    }
    if is_ac_tag(tag) {
        if ctx.allow_ac {
            return None;
        }
        return Some(format!(
            "Tag \"{tag}\" is only allowed on story-scope wireframes, so remove it."
        ));
    }
    if contains_str(&ctx.active_ids, tag) {
        return None;
    }
    Some(format!(
        "Tag \"{tag}\" does not match an active requirement, assumption or ADR, so cite one that exists."
    ))
}

/// `?tmp:N` with 1 to 3 digits. The paired `new_questions` key is `tmp:N`.
fn tmp_key(tag: &str) -> Option<&str> {
    let rest = tag.strip_prefix("?tmp:")?;
    if (1..=3).contains(&rest.len()) && rest.bytes().all(|byte| byte.is_ascii_digit()) {
        tag.strip_prefix('?')
    } else {
        None
    }
}

/// `AC<n>` with 1 or 2 digits (story-scope wireframes).
fn is_ac_tag(tag: &str) -> bool {
    let Some(rest) = tag.strip_prefix("AC") else {
        return false;
    };
    (1..=2).contains(&rest.len()) && rest.bytes().all(|byte| byte.is_ascii_digit())
}

fn tmp_without_question(output: &Value, tags: &[LocatedTag<'_>]) -> Vec<SemanticIssue> {
    let keys = question_keys(output);
    let mut issues = Vec::new();
    for located in tags {
        let Some(key) = tmp_key(located.tag) else {
            continue;
        };
        if keys.iter().any(|(_, existing)| *existing == key) {
            continue;
        }
        issues.push(issue(
            "diagram_set.tmp_without_question",
            located.path.clone(),
            format!(
                "Tag \"{}\" has no new_questions entry with key \"{key}\", so add that question or remove the tag.",
                located.tag
            ),
        ));
    }
    issues
}

fn question_without_tmp(output: &Value, tags: &[LocatedTag<'_>]) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    for (index, key) in question_keys(output) {
        let used = tags.iter().any(|located| tmp_key(located.tag) == Some(key));
        if used {
            continue;
        }
        issues.push(issue(
            "diagram_set.question_without_tmp",
            format!("/new_questions/{index}"),
            format!(
                "new_questions key \"{key}\" is not used by any ?tmp:N tag, so tag an element with \"?{key}\" or remove the question."
            ),
        ));
    }
    issues
}

fn question_keys(output: &Value) -> Vec<(usize, &str)> {
    entries(output, "new_questions")
        .iter()
        .enumerate()
        .map(|(index, question)| (index, field(question, "key")))
        .collect()
}

fn requirement_not_drawn(
    output: &Value,
    ctx: &DiagramSetContext,
    tags: &[LocatedTag<'_>],
) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    for id in &ctx.layer_requirements {
        if cites(tags, id) || not_drawn_lists(output, id) {
            continue;
        }
        issues.push(issue(
            "diagram_set.requirement_not_drawn",
            "/not_drawn",
            format!(
                "Requirement \"{id}\" is not cited by any element and is not listed in not_drawn, so cite it or add it to not_drawn with a reason."
            ),
        ));
    }
    issues
}

fn not_drawn_but_cited(output: &Value, tags: &[LocatedTag<'_>]) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    for (index, item) in entries(output, "not_drawn").iter().enumerate() {
        let id = field(item, "id");
        if !cites(tags, id) {
            continue;
        }
        issues.push(issue(
            "diagram_set.not_drawn_but_cited",
            format!("/not_drawn/{index}/id"),
            format!(
                "\"{id}\" is listed in not_drawn but an element cites it, so remove it from not_drawn."
            ),
        ));
    }
    issues
}

fn not_drawn_unknown(output: &Value, ctx: &DiagramSetContext) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    for (index, item) in entries(output, "not_drawn").iter().enumerate() {
        let id = field(item, "id");
        if contains_str(&ctx.layer_requirements, id) {
            continue;
        }
        issues.push(issue(
            "diagram_set.not_drawn_unknown",
            format!("/not_drawn/{index}/id"),
            format!(
                "\"{id}\" is not an active requirement of this layer, so remove it from not_drawn."
            ),
        ));
    }
    issues
}

fn cites(tags: &[LocatedTag<'_>], id: &str) -> bool {
    tags.iter().any(|located| located.tag == id)
}

fn not_drawn_lists(output: &Value, id: &str) -> bool {
    entries(output, "not_drawn")
        .iter()
        .any(|item| field(item, "id") == id)
}

fn element_tags(diagrams: &[ParsedDiagram]) -> Vec<LocatedTag<'_>> {
    let mut tags = Vec::new();
    for parsed in diagrams {
        if let Some(body) = parsed.diagram.body() {
            collect_tags(parsed.index, body, &mut tags);
        }
    }
    tags
}

fn collect_tags<'a>(index: usize, body: Body<'a>, tags: &mut Vec<LocatedTag<'a>>) {
    match body {
        Body::Graph(graph) => collect_graph(index, graph, tags),
        Body::Sequence(sequence) => collect_sequence(index, sequence, tags),
        Body::State(state) => collect_state(index, state, tags),
        Body::Er(er) => collect_er(index, er, tags),
        Body::Wireframe(wireframe) => collect_wireframe(index, wireframe, tags),
    }
}

fn collect_graph<'a>(index: usize, graph: &'a Graph, tags: &mut Vec<LocatedTag<'a>>) {
    for (slot, group) in graph.groups.iter().enumerate() {
        push_tags(
            tags,
            &format!("/diagrams/{index}/graph/groups/{slot}"),
            &group.tags,
        );
    }
    for (slot, node) in graph.nodes.iter().enumerate() {
        push_tags(
            tags,
            &format!("/diagrams/{index}/graph/nodes/{slot}"),
            &node.tags,
        );
    }
    for (slot, edge) in graph.edges.iter().enumerate() {
        push_tags(
            tags,
            &format!("/diagrams/{index}/graph/edges/{slot}"),
            &edge.tags,
        );
    }
}

fn collect_sequence<'a>(index: usize, sequence: &'a Sequence, tags: &mut Vec<LocatedTag<'a>>) {
    for (slot, participant) in sequence.participants.iter().enumerate() {
        push_tags(
            tags,
            &format!("/diagrams/{index}/sequence/participants/{slot}"),
            &participant.tags,
        );
    }
    for (slot, message) in sequence.messages.iter().enumerate() {
        push_tags(
            tags,
            &format!("/diagrams/{index}/sequence/messages/{slot}"),
            &message.tags,
        );
    }
}

fn collect_state<'a>(index: usize, state: &'a State, tags: &mut Vec<LocatedTag<'a>>) {
    for (slot, node) in state.states.iter().enumerate() {
        push_tags(
            tags,
            &format!("/diagrams/{index}/state/states/{slot}"),
            &node.tags,
        );
    }
    for (slot, transition) in state.transitions.iter().enumerate() {
        push_tags(
            tags,
            &format!("/diagrams/{index}/state/transitions/{slot}"),
            &transition.tags,
        );
    }
}

fn collect_er<'a>(index: usize, er: &'a Er, tags: &mut Vec<LocatedTag<'a>>) {
    for (entity_index, entity) in er.entities.iter().enumerate() {
        push_tags(
            tags,
            &format!("/diagrams/{index}/er/entities/{entity_index}"),
            &entity.tags,
        );
        for (field_index, column) in entity.fields.iter().enumerate() {
            push_tags(
                tags,
                &format!("/diagrams/{index}/er/entities/{entity_index}/fields/{field_index}"),
                &column.tags,
            );
        }
    }
    for (slot, relation) in er.relations.iter().enumerate() {
        push_tags(
            tags,
            &format!("/diagrams/{index}/er/relations/{slot}"),
            &relation.tags,
        );
    }
}

fn collect_wireframe<'a>(index: usize, wireframe: &'a Wireframe, tags: &mut Vec<LocatedTag<'a>>) {
    for (slot, annotation) in wireframe.annotations.iter().enumerate() {
        push_tags(
            tags,
            &format!("/diagrams/{index}/wireframe/annotations/{slot}"),
            &annotation.tags,
        );
    }
}

fn push_tags<'a>(tags: &mut Vec<LocatedTag<'a>>, base: &str, values: &'a [String]) {
    for (index, tag) in values.iter().enumerate() {
        tags.push(LocatedTag {
            path: format!("{base}/tags/{index}"),
            tag: tag.as_str(),
        });
    }
}

fn join_pointer(base: &str, path: &str) -> String {
    if path.is_empty() {
        base.to_string()
    } else if let Some(rest) = path.strip_prefix('/') {
        format!("{base}/{rest}")
    } else {
        format!("{base}/{path}")
    }
}

fn extend_by_path(issues: &mut Vec<SemanticIssue>, mut batch: Vec<SemanticIssue>) {
    batch.sort_by(|left, right| cmp_pointer(&left.path, &right.path));
    issues.append(&mut batch);
}

/// JSON-pointer order: numeric segments compare as numbers, so `/nodes/10` follows `/nodes/2`.
fn cmp_pointer(left: &str, right: &str) -> std::cmp::Ordering {
    let mut left = left.split('/');
    let mut right = right.split('/');
    loop {
        match (left.next(), right.next()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(left_seg), Some(right_seg)) => {
                let order = cmp_segment(left_seg, right_seg);
                if order != std::cmp::Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

fn cmp_segment(left: &str, right: &str) -> std::cmp::Ordering {
    match (left.parse::<u64>(), right.parse::<u64>()) {
        (Ok(left_n), Ok(right_n)) => left_n.cmp(&right_n),
        _ => left.cmp(right),
    }
}

/// What a spec writer's output is checked against.
pub struct SpecDraftContext<'a> {
    /// Layer key: `vision`, `architecture`, `contracts`.
    pub layer: String,
    /// Requirement, assumption (incl. `A-INTAKE-In`) and ADR ids that exist and are active.
    pub active_ids: Vec<String>,
    /// Superseded id → its replacement ("" if unknown).
    pub superseded: Vec<(String, String)>,
    /// Open questions that exist (plain ids, `Q-VIS-009`), cited as `?Q-VIS-009`.
    pub open_questions: Vec<String>,
    /// Required headings of a logical document (`vision`, `adr`, `contract:x` + form); `None` = unknown document.
    #[allow(clippy::type_complexity)]
    pub headings: &'a dyn Fn(&str, Option<&str>) -> Option<Vec<String>>,
}

/// Semantic checks for a `spec_draft` (spec/05 README, G5, G6).
///
/// Problems follow check order, and within a check, JSON-pointer order.
pub fn spec_draft(output: &Value, ctx: &SpecDraftContext) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    issues.extend(crate::operator_question::check_array(
        output,
        "new_questions",
    ));
    extend_by_path(&mut issues, doc_not_allowed(output, ctx));
    extend_by_path(&mut issues, duplicate_docs(output));
    extend_by_path(&mut issues, missing_doc(output, ctx));
    extend_by_path(&mut issues, form_problems(output));
    extend_by_path(&mut issues, adr_key_problems(output));
    extend_by_path(&mut issues, heading_problems(output, ctx));
    extend_by_path(&mut issues, unknown_traces(output, ctx));
    extend_by_path(&mut issues, superseded_traces(output, ctx));
    extend_by_path(&mut issues, untraced_blocks(output));
    extend_by_path(&mut issues, draft_tmp_without_question(output));
    extend_by_path(&mut issues, duplicate_question_keys(output));
    issues
}

/// `lens` is the lens that was requested (spec/05 README `review_findings`).
///
/// A mismatch is `review_findings.lens` at `/lens`.
pub fn review_findings(output: &Value, lens: &str) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    let got = field(output, "lens");
    if got != lens {
        issues.push(issue(
            "review_findings.lens",
            "/lens",
            format!(
                "Lens \"{got}\" is not the requested lens \"{lens}\", so set lens to \"{lens}\"."
            ),
        ));
    }
    for (i, finding) in entries(output, "findings").iter().enumerate() {
        if let Some(q) = finding.get("question_for_user") {
            issues.extend(crate::operator_question::check(
                q,
                &format!("/findings/{i}/question_for_user"),
            ));
            if finding.get("fix").is_some() {
                issues.push(issue("review_findings.decision_and_fix", format!("/findings/{i}/fix"),
                    "A decision cannot authorize an automatic fix. Supply a framed question, or a fix requiring no new information, never both."));
            }
        }
    }
    issues
}

fn doc_not_allowed(output: &Value, ctx: &SpecDraftContext) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    for (index, document) in entries(output, "documents").iter().enumerate() {
        let doc = field(document, "doc");
        if doc_allowed(&ctx.layer, doc) {
            continue;
        }
        let allowed = allowed_docs(&ctx.layer);
        let layer = ctx.layer.as_str();
        issues.push(issue(
            "spec_draft.doc_not_allowed",
            format!("/documents/{index}/doc"),
            format!("Document \"{doc}\" is not allowed for the {layer} layer, so use {allowed}."),
        ));
    }
    issues
}

fn allowed_docs(layer: &str) -> &'static str {
    match layer {
        "vision" => "vision",
        "architecture" => "architecture or adr",
        "contracts" => "contract:<slug> or glossary",
        _ => "a document this layer allows",
    }
}

fn doc_allowed(layer: &str, doc: &str) -> bool {
    match layer {
        "vision" => doc == "vision",
        "architecture" => doc == "architecture" || doc == "adr",
        "contracts" => doc == "glossary" || is_contract_doc(doc),
        _ => false,
    }
}

/// `contract:<slug>` with a 1–40 character slug of `[a-z0-9-]`.
fn is_contract_doc(doc: &str) -> bool {
    let Some(slug) = doc.strip_prefix("contract:") else {
        return false;
    };
    (1..=40).contains(&slug.len())
        && slug
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn duplicate_docs(output: &Value) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    let documents = entries(output, "documents");
    for (index, document) in documents.iter().enumerate() {
        let doc = field(document, "doc");
        // An ADR file is one decision; a layer may record several.
        if doc.is_empty() || doc == "adr" {
            continue;
        }
        let seen = documents[..index]
            .iter()
            .any(|earlier| field(earlier, "doc") == doc);
        if !seen {
            continue;
        }
        issues.push(issue(
            "spec_draft.duplicate_doc",
            format!("/documents/{index}/doc"),
            format!("Document \"{doc}\" appears more than once, so keep only one."),
        ));
    }
    issues
}

fn missing_doc(output: &Value, ctx: &SpecDraftContext) -> Vec<SemanticIssue> {
    let Some(needed) = required_layer_doc(&ctx.layer) else {
        return Vec::new();
    };
    let present = entries(output, "documents")
        .iter()
        .any(|document| field(document, "doc") == needed);
    if present {
        return Vec::new();
    }
    let layer = ctx.layer.as_str();
    vec![issue(
        "spec_draft.missing_doc",
        "/documents",
        format!("The {layer} layer has no {needed} document, so add one."),
    )]
}

fn required_layer_doc(layer: &str) -> Option<&'static str> {
    match layer {
        "vision" => Some("vision"),
        "architecture" => Some("architecture"),
        _ => None,
    }
}

fn form_problems(output: &Value) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    for (index, document) in entries(output, "documents").iter().enumerate() {
        let doc = field(document, "doc");
        let contract = doc.starts_with("contract:");
        if contract && !form_present(document) {
            issues.push(issue(
                "spec_draft.form",
                format!("/documents/{index}"),
                format!(
                    "Contract document \"{doc}\" has no form, so set form to \"entity\" or \"module\"."
                ),
            ));
        } else if !contract && form_present(document) {
            issues.push(issue(
                "spec_draft.form",
                format!("/documents/{index}/form"),
                format!("Document \"{doc}\" must not have a form, so remove form."),
            ));
        }
    }
    issues
}

fn form_present(document: &Value) -> bool {
    match document.get("form") {
        None | Some(Value::Null) => false,
        Some(Value::String(text)) => !text.is_empty(),
        Some(_) => true,
    }
}

fn form_arg(document: &Value) -> Option<&str> {
    document
        .get("form")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

fn adr_key_problems(output: &Value) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    let documents = entries(output, "documents");
    for (index, document) in documents.iter().enumerate() {
        let doc = field(document, "doc");
        if doc == "adr" {
            match adr_key_text(document) {
                None => issues.push(issue(
                    "spec_draft.adr_key",
                    format!("/documents/{index}/adr_key"),
                    "This adr has no adr_key, so set adr_key to a tmp:N key.",
                )),
                Some(key) => {
                    let seen = documents[..index].iter().any(|earlier| {
                        field(earlier, "doc") == "adr" && adr_key_text(earlier) == Some(key)
                    });
                    if seen {
                        issues.push(issue(
                            "spec_draft.adr_key",
                            format!("/documents/{index}/adr_key"),
                            format!(
                                "adr_key \"{key}\" is already used by an earlier adr, so give this adr a different adr_key."
                            ),
                        ));
                    }
                }
            }
        } else if adr_key_field_present(document) {
            issues.push(issue(
                "spec_draft.adr_key",
                format!("/documents/{index}/adr_key"),
                format!("Document \"{doc}\" is not an adr, so remove adr_key."),
            ));
        }
    }
    issues
}

fn adr_key_text(document: &Value) -> Option<&str> {
    document
        .get("adr_key")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

fn adr_key_field_present(document: &Value) -> bool {
    match document.get("adr_key") {
        None | Some(Value::Null) => false,
        Some(Value::String(text)) => !text.is_empty(),
        Some(_) => true,
    }
}

fn heading_problems(output: &Value, ctx: &SpecDraftContext) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    for (doc_index, document) in entries(output, "documents").iter().enumerate() {
        let doc = field(document, "doc");
        let Some(required) = (ctx.headings)(doc, form_arg(document)) else {
            continue;
        };
        let actual = section_headings(document);
        push_missing_headings(&mut issues, doc_index, &required, &actual);
        push_unknown_headings(&mut issues, doc_index, &required, &actual);
        push_duplicate_headings(&mut issues, doc_index, &actual);
        if let Some((index, heading)) = first_misordered(&required, &actual) {
            issues.push(issue(
                "spec_draft.headings",
                format!("/documents/{doc_index}/sections/{index}/heading"),
                format!(
                    "Heading \"{}\" is out of order, so put the sections in this order: {}.",
                    heading.trim(),
                    required.join(", ")
                ),
            ));
        }
    }
    issues
}

fn section_headings(document: &Value) -> Vec<(usize, String)> {
    entries(document, "sections")
        .iter()
        .enumerate()
        .map(|(index, section)| (index, field(section, "heading").to_string()))
        .collect()
}

fn same_heading(left: &str, right: &str) -> bool {
    left.trim().eq_ignore_ascii_case(right.trim())
}

fn required_index(required: &[String], heading: &str) -> Option<usize> {
    required.iter().position(|item| same_heading(item, heading))
}

fn push_missing_headings(
    issues: &mut Vec<SemanticIssue>,
    doc_index: usize,
    required: &[String],
    actual: &[(usize, String)],
) {
    for item in required {
        if actual
            .iter()
            .any(|(_, heading)| same_heading(heading, item))
        {
            continue;
        }
        issues.push(issue(
            "spec_draft.headings",
            format!("/documents/{doc_index}/sections"),
            format!("Heading \"{item}\" is missing, so add a section with that heading."),
        ));
    }
}

fn push_unknown_headings(
    issues: &mut Vec<SemanticIssue>,
    doc_index: usize,
    required: &[String],
    actual: &[(usize, String)],
) {
    for (index, heading) in actual {
        if required_index(required, heading).is_some() {
            continue;
        }
        let shown = heading.trim();
        let message = if required.is_empty() {
            format!("Heading \"{shown}\" is not a heading of this document, so remove it.")
        } else {
            format!(
                "Heading \"{shown}\" is not a heading of this document, so use one of: {}.",
                required.join(", ")
            )
        };
        issues.push(issue(
            "spec_draft.headings",
            format!("/documents/{doc_index}/sections/{index}/heading"),
            message,
        ));
    }
}

fn push_duplicate_headings(
    issues: &mut Vec<SemanticIssue>,
    doc_index: usize,
    actual: &[(usize, String)],
) {
    for (pos, (index, heading)) in actual.iter().enumerate() {
        let seen = actual[..pos]
            .iter()
            .any(|(_, earlier)| same_heading(earlier, heading));
        if !seen {
            continue;
        }
        issues.push(issue(
            "spec_draft.headings",
            format!("/documents/{doc_index}/sections/{index}/heading"),
            format!(
                "Heading \"{}\" is repeated, so keep it once.",
                heading.trim()
            ),
        ));
    }
}

/// The first required heading that shows up after one the template places later.
fn first_misordered(required: &[String], actual: &[(usize, String)]) -> Option<(usize, String)> {
    let mut seen: Option<usize> = None;
    for (index, heading) in actual {
        let Some(rank) = required_index(required, heading) else {
            continue;
        };
        if seen.is_some_and(|previous| rank < previous) {
            return Some((*index, heading.clone()));
        }
        seen = Some(seen.map_or(rank, |previous| previous.max(rank)));
    }
    None
}

enum TraceFate {
    Kept,
    Superseded(String),
    Unknown,
}

fn trace_fate(trace: &str, ctx: &SpecDraftContext) -> TraceFate {
    if contains_str(&ctx.active_ids, trace) {
        return TraceFate::Kept;
    }
    if let Some(id) = open_question_cite(trace) {
        if contains_str(&ctx.open_questions, id) {
            return TraceFate::Kept;
        }
        return TraceFate::Unknown;
    }
    if tmp_key(trace).is_some() {
        return TraceFate::Kept;
    }
    if let Some(replacement) = superseded_replacement(ctx, trace) {
        return TraceFate::Superseded(replacement.to_string());
    }
    TraceFate::Unknown
}

fn open_question_cite(trace: &str) -> Option<&str> {
    let id = trace.strip_prefix('?')?;
    id.starts_with("Q-").then_some(id)
}

fn superseded_replacement<'a>(ctx: &'a SpecDraftContext<'_>, id: &str) -> Option<&'a str> {
    ctx.superseded
        .iter()
        .find(|(old, _)| old == id)
        .map(|(_, replacement)| replacement.as_str())
}

fn unknown_traces(output: &Value, ctx: &SpecDraftContext) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    for_each_trace(output, |doc, section, block, index, trace| {
        if !matches!(trace_fate(trace, ctx), TraceFate::Unknown) {
            return;
        }
        issues.push(issue(
            "spec_draft.unknown_trace",
            trace_path(doc, section, block, index),
            unknown_trace_message(trace),
        ));
    });
    issues
}

fn unknown_trace_message(trace: &str) -> String {
    if trace.starts_with("?Q-") {
        return format!(
            "Trace \"{trace}\" does not name an open question, so cite an open question or replace it with a ?tmp:N trace and a new_questions entry."
        );
    }
    if trace.starts_with("?tmp:") {
        return format!(
            "Trace \"{trace}\" is not a ?tmp:N tag, so use ?tmp:N with 1 to 3 digits or cite an active id."
        );
    }
    format!(
        "Trace \"{trace}\" does not match an active requirement, assumption or ADR, so cite one that exists."
    )
}

fn superseded_traces(output: &Value, ctx: &SpecDraftContext) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    for_each_trace(output, |doc, section, block, index, trace| {
        let TraceFate::Superseded(replacement) = trace_fate(trace, ctx) else {
            return;
        };
        let message = if replacement.is_empty() {
            format!("{trace} was superseded, so cite the id that replaced it.")
        } else {
            format!("{trace} was superseded by {replacement}, so cite {replacement}.")
        };
        issues.push(issue(
            "spec_draft.superseded_trace",
            trace_path(doc, section, block, index),
            message,
        ));
    });
    issues
}

fn untraced_blocks(output: &Value) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    for (doc_index, document) in entries(output, "documents").iter().enumerate() {
        for (section_index, section) in entries(document, "sections").iter().enumerate() {
            for (block_index, block) in entries(section, "blocks").iter().enumerate() {
                let traces = entries(block, "traces");
                let has_plain_id = traces.iter().any(|trace| !text_of(trace).starts_with('?'));
                if has_plain_id {
                    continue;
                }
                issues.push(issue(
                    "spec_draft.untraced_block",
                    format!(
                        "/documents/{doc_index}/sections/{section_index}/blocks/{block_index}/traces"
                    ),
                    "This block's traces are only question tags, so add a trace to an active requirement, assumption or ADR.",
                ));
            }
        }
    }
    issues
}

fn draft_tmp_without_question(output: &Value) -> Vec<SemanticIssue> {
    let keys = question_keys(output);
    let mut issues = Vec::new();
    for_each_trace(output, |doc, section, block, index, trace| {
        let Some(key) = tmp_key(trace) else {
            return;
        };
        if keys.iter().any(|(_, existing)| *existing == key) {
            return;
        }
        issues.push(issue(
            "spec_draft.tmp_without_question",
            trace_path(doc, section, block, index),
            format!(
                "Trace \"{trace}\" has no new_questions entry with key \"{key}\", so add that question or remove the trace."
            ),
        ));
    });
    issues
}

fn duplicate_question_keys(output: &Value) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    let keys = question_keys(output);
    for (pos, (index, key)) in keys.iter().enumerate() {
        if key.is_empty() {
            continue;
        }
        let seen = keys[..pos].iter().any(|(_, earlier)| earlier == key);
        if !seen {
            continue;
        }
        issues.push(issue(
            "spec_draft.duplicate_question_key",
            format!("/new_questions/{index}/key"),
            format!(
                "new_questions key \"{key}\" is already used, so give this question a different key."
            ),
        ));
    }
    issues
}

fn for_each_trace<'a>(
    output: &'a Value,
    mut visit: impl FnMut(usize, usize, usize, usize, &'a str),
) {
    for (doc_index, document) in entries(output, "documents").iter().enumerate() {
        for (section_index, section) in entries(document, "sections").iter().enumerate() {
            for (block_index, block) in entries(section, "blocks").iter().enumerate() {
                for (trace_index, trace) in entries(block, "traces").iter().enumerate() {
                    visit(
                        doc_index,
                        section_index,
                        block_index,
                        trace_index,
                        text_of(trace),
                    );
                }
            }
        }
    }
}

fn trace_path(doc: usize, section: usize, block: usize, trace: usize) -> String {
    format!("/documents/{doc}/sections/{section}/blocks/{block}/traces/{trace}")
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    fn at(code: &str, path: &str, message: &str) -> SemanticIssue {
        SemanticIssue {
            code: code.to_string(),
            path: path.to_string(),
            message: message.to_string(),
        }
    }

    fn owned(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    fn qctx(
        batch_size: usize,
        categories: &[&str],
        existing: &[&str],
        known: &[&str],
    ) -> QuestionBatchContext {
        QuestionBatchContext {
            batch_size,
            categories: owned(categories),
            existing_questions: owned(existing),
            known_ids: owned(known),
            earlier_contradictions: Vec::new(),
        }
    }

    fn question(key: &str, category: &str, text: &str) -> Value {
        json!({
            "key": key,
            "category": category,
            "question": text,
            "why": "It decides a design point.", "recommendation_reason":"I recommend this choice because it keeps the fixture within its stated pilot scope.",
            "proposed_default": "The sensible default.",
            "options": ["The sensible default.", "An alternative agreed by the operator."],
            "blocks": [],
            "priority": 1
        })
    }

    fn batch(questions: Vec<Value>, contradictions: Value) -> Value {
        json!({
            "questions": questions,
            "contradictions": contradictions,
            "coverage_view": []
        })
    }

    fn actx(
        round: &[&str],
        answers: &[(&str, AnswerKind)],
        active: &[&str],
        superseded: &[&str],
    ) -> AnswerAnalysisContext {
        AnswerAnalysisContext {
            round_qids: owned(round),
            answers: answers
                .iter()
                .map(|(id, kind)| ((*id).to_string(), *kind))
                .collect(),
            active_requirements: owned(active),
            supersedable_requirements: owned(active),
            superseded_requirements: owned(superseded),
            active_assumptions: owned(&["A-VIS-001", "A-INTAKE-I9"]),
            analysed_questions: Vec::new(),
            earlier_contradictions: Vec::new(),
        }
    }

    fn requirement(key: &str, sources: &[&str]) -> Value {
        json!({
            "key": key,
            "text": "The answer states one testable fact.",
            "sources": sources
        })
    }

    fn assumption(source: &str, kind: &str) -> Value {
        json!({
            "source": source,
            "text": "The recorded assumption.",
            "kind": kind
        })
    }

    fn analysis(
        requirements: Vec<Value>,
        superseded: Value,
        assumptions: Vec<Value>,
        category_updates: Value,
    ) -> Value {
        json!({
            "new_requirements": requirements,
            "superseded": superseded,
            "assumptions": assumptions,
            "category_updates": category_updates,
            "contradictions": []
        })
    }

    fn codes(issues: &[SemanticIssue]) -> Vec<(&str, &str)> {
        issues
            .iter()
            .map(|issue| (issue.code.as_str(), issue.path.as_str()))
            .collect()
    }

    #[test]
    fn valid_batch_has_no_issues() {
        let output = batch(
            vec![question("tmp:1", " Actors ", "Who starts a session?")],
            json!([{
                "between": ["R-VIS-001", "A-VIS-001"],
                "explanation": "These two disagree about who starts.",
                "question": "Which of them should win?",
                "why":"This resolves conflicting statements. I recommend retaining the stated requirement because it records explicit intent.", "recommendation_reason":"I recommend this choice because it keeps the fixture within its stated pilot scope.",
                "proposed_default":"Retain the requirement", "options":["Retain the requirement", "Retain the assumption"]
            }]),
        );
        let ctx = qctx(
            1,
            &["actors", "goals"],
            &["Which database?"],
            &["R-VIS-001", "A-VIS-001", "Q-VIS-001"],
        );
        assert_eq!(question_batch(&output, &ctx), vec![]);
    }

    #[test]
    fn below_threshold_is_not_a_duplicate() {
        let output = batch(
            vec![question("tmp:1", "actors", "Which databa?")],
            json!([]),
        );
        let ctx = qctx(1, &["actors"], &["Which database?"], &[]);
        assert_eq!(question_batch(&output, &ctx), vec![]);
    }

    #[test]
    fn question_batch_too_many() {
        let output = batch(
            vec![
                question("tmp:1", "actors", "Who starts a session?"),
                question("tmp:2", "goals", "What does the first release prove?"),
            ],
            json!([]),
        );
        let ctx = qctx(1, &["actors", "goals"], &[], &[]);
        assert_eq!(
            question_batch(&output, &ctx),
            vec![at(
                "question_batch.too_many",
                "/questions",
                "This batch has 2 questions, which is more than the configured batch size of 1."
            )]
        );
    }

    #[test]
    fn question_batch_unknown_category() {
        let output = batch(vec![question("tmp:1", " billing ", "Who pays?")], json!([]));
        let ctx = qctx(1, &["actors", "goals"], &[], &[]);
        assert_eq!(
            question_batch(&output, &ctx),
            vec![at(
                "question_batch.unknown_category",
                "/questions/0/category",
                "Category \"billing\" is not in this layer's category list: actors, goals."
            )]
        );
    }

    #[test]
    fn question_batch_duplicate_question() {
        let output = batch(
            vec![question("tmp:1", "actors", "Which databas?")],
            json!([]),
        );
        let ctx = qctx(1, &["actors"], &["Which database?"], &[]);
        assert_eq!(
            question_batch(&output, &ctx),
            vec![at(
                "question_batch.duplicate_question",
                "/questions/0/question",
                "Question \"Which databas?\" is too similar to the existing question \"Which database?\", so rewrite it or drop it."
            )]
        );
    }

    #[test]
    fn question_batch_duplicate_in_batch() {
        let output = batch(
            vec![
                question("tmp:1", "actors", "Which database?"),
                question("tmp:2", "goals", "Which database ?"),
            ],
            json!([]),
        );
        let ctx = qctx(2, &["actors", "goals"], &[], &[]);
        assert_eq!(
            question_batch(&output, &ctx),
            vec![at(
                "question_batch.duplicate_in_batch",
                "/questions/1/question",
                "Question \"Which database ?\" repeats the earlier question \"Which database?\" in this batch, so rewrite it or drop it."
            )]
        );
    }

    #[test]
    fn question_batch_duplicate_key() {
        let output = batch(
            vec![
                question("tmp:1", "actors", "Who starts a session?"),
                question("tmp:1", "goals", "What does the first release prove?"),
            ],
            json!([]),
        );
        let ctx = qctx(2, &["actors", "goals"], &[], &[]);
        assert_eq!(
            question_batch(&output, &ctx),
            vec![at(
                "question_batch.duplicate_key",
                "/questions/1/key",
                "Key \"tmp:1\" is already used by an earlier question, so give this question a different key."
            )]
        );
    }

    #[test]
    fn question_batch_unknown_id() {
        let output = batch(
            vec![question("tmp:1", "actors", "Who starts a session?")],
            json!([{
                "between": ["R-NO-1", "R-VIS-001", "A-NO-2"],
                "explanation": "These do not line up.",
                "question": "Which statement stays?",
                "why":"This resolves conflicting statements. I recommend retaining the stated requirement because it records explicit intent.", "recommendation_reason":"I recommend this choice because it keeps the fixture within its stated pilot scope.",
                "proposed_default":"Retain the requirement", "options":["Retain the requirement", "Retain the assumption"]
            }]),
        );
        let ctx = qctx(1, &["actors"], &[], &["R-VIS-001"]);
        assert_eq!(
            question_batch(&output, &ctx),
            vec![
                at(
                    "question_batch.unknown_id",
                    "/contradictions/0/between/0",
                    "\"R-NO-1\" does not match any requirement, assumption or question, so cite an id that exists."
                ),
                at(
                    "question_batch.unknown_id",
                    "/contradictions/0/between/2",
                    "\"A-NO-2\" does not match any requirement, assumption or question, so cite an id that exists."
                ),
            ]
        );
    }

    #[test]
    fn question_batch_reads_in_order() {
        let output = batch(
            vec![
                question("tmp:1", "actors", "Which database?"),
                question("tmp:1", "billing", "Which database ?"),
            ],
            json!([{
                "between": ["R-VIS-001", "R-NO-1"],
                "explanation": "These do not line up.",
                "question": "Which statement stays?",
                "why":"This resolves conflicting statements. I recommend retaining the stated requirement because it records explicit intent.", "recommendation_reason":"I recommend this choice because it keeps the fixture within its stated pilot scope.",
                "proposed_default":"Retain the requirement", "options":["Retain the requirement", "Retain the assumption"]
            }]),
        );
        let ctx = qctx(1, &["actors"], &["Which database?"], &["R-VIS-001"]);
        assert_eq!(
            codes(&question_batch(&output, &ctx)),
            vec![
                ("question_batch.too_many", "/questions"),
                ("question_batch.duplicate_question", "/questions/0/question"),
                ("question_batch.unknown_category", "/questions/1/category"),
                ("question_batch.duplicate_question", "/questions/1/question"),
                ("question_batch.duplicate_in_batch", "/questions/1/question"),
                ("question_batch.duplicate_key", "/questions/1/key"),
                ("question_batch.unknown_id", "/contradictions/0/between/1"),
            ]
        );
    }

    #[test]
    fn valid_analysis_has_no_issues() {
        let output = analysis(
            vec![
                requirement("tmp:1", &["Q-VIS-003"]),
                requirement("tmp:2", &["Q-VIS-004"]),
            ],
            json!([{
                "old": "R-VIS-001",
                "by": "tmp:1",
                "reason": "The new answer replaces it."
            }]),
            vec![
                assumption("Q-VIS-001", "default"),
                assumption("Q-VIS-002", "skipped"),
            ],
            json!([]),
        );
        let ctx = actx(
            &["Q-VIS-001", "Q-VIS-002", "Q-VIS-003", "Q-VIS-004"],
            &[
                ("Q-VIS-001", AnswerKind::Default),
                ("Q-VIS-002", AnswerKind::Skip),
                ("Q-VIS-003", AnswerKind::Free),
                ("Q-VIS-004", AnswerKind::Option),
            ],
            &["R-VIS-001"],
            &["R-VIS-002"],
        );
        assert_eq!(answer_analysis(&output, &ctx), vec![]);
    }

    #[test]
    fn a_contradiction_may_not_ask_an_analysed_question_again() {
        let mut output = analysis(
            vec![requirement("tmp:1", &["Q-VIS-003"])],
            json!([]),
            vec![],
            json!([]),
        );
        output["contradictions"] = json!([{
            "question": "Does retried every 5 minutes mean a fixed interval or exponential backoff?",
            "between": ["R-VIS-001", "A-VIS-001"]
        }]);
        let mut ctx = actx(
            &["Q-VIS-003"],
            &[("Q-VIS-003", AnswerKind::Free)],
            &["R-VIS-001"],
            &[],
        );
        ctx.analysed_questions = vec![(
            "Q-VIS-003".into(),
            "Does 'retried every 5 minutes' mean a fixed interval, or exponential backoff?".into(),
        )];
        assert!(codes(&answer_analysis(&output, &ctx)).contains(&(
            "answer_analysis.contradiction_answered",
            "/contradictions/0/question"
        )));
        ctx.analysed_questions = vec![("Q-VIS-003".into(), "Who invites pilot users?".into())];
        assert!(
            !codes(&answer_analysis(&output, &ctx))
                .iter()
                .any(|(c, _)| *c == "answer_analysis.contradiction_answered")
        );
    }

    #[test]
    fn retired_assumptions_must_be_active_and_listed_once() {
        let mut output = analysis(
            vec![requirement("tmp:1", &["Q-VIS-003"])],
            json!([]),
            vec![],
            json!([]),
        );
        let ctx = actx(&["Q-VIS-003"], &[("Q-VIS-003", AnswerKind::Free)], &[], &[]);
        output["retired"] = json!([
            {"id": "A-INTAKE-I9", "reason": "The relay is an external system after all."}
        ]);
        assert_eq!(answer_analysis(&output, &ctx), vec![]);
        output["retired"] = json!([
            {"id": "A-VIS-001", "reason": "Token auth replaces it."},
            {"id": "A-VIS-001", "reason": "Again."},
            {"id": "A-VIS-099", "reason": "Does not exist."}
        ]);
        assert_eq!(
            codes(&answer_analysis(&output, &ctx)),
            vec![
                ("answer_analysis.retired_twice", "/retired/1/id"),
                ("answer_analysis.retired_inactive", "/retired/2/id"),
            ]
        );
    }

    #[test]
    fn category_update_covers_uncited_answers() {
        let output = analysis(
            vec![],
            json!([]),
            vec![],
            json!([{
                "category": "actors",
                "status": "confirmed",
                "evidence": ["R-VIS-001"]
            }]),
        );
        let ctx = actx(
            &["Q-VIS-003", "Q-VIS-004"],
            &[
                ("Q-VIS-003", AnswerKind::Free),
                ("Q-VIS-004", AnswerKind::Option),
            ],
            &[],
            &[],
        );
        assert_eq!(answer_analysis(&output, &ctx), vec![]);
    }

    #[test]
    fn answer_analysis_source_not_in_round() {
        let output = analysis(
            vec![requirement("tmp:1", &["Q-VIS-003", "Q-VIS-999"])],
            json!([]),
            vec![assumption("Q-VIS-998", "default")],
            json!([]),
        );
        let ctx = actx(&["Q-VIS-003"], &[("Q-VIS-003", AnswerKind::Free)], &[], &[]);
        assert_eq!(
            answer_analysis(&output, &ctx),
            vec![
                at(
                    "answer_analysis.source_not_in_round",
                    "/new_requirements/0/sources/1",
                    "Source \"Q-VIS-999\" is not a question of this round, so cite one of Q-VIS-003."
                ),
                at(
                    "answer_analysis.source_not_in_round",
                    "/assumptions/0/source",
                    "Source \"Q-VIS-998\" is not a question of this round, so cite one of Q-VIS-003."
                ),
            ]
        );
    }

    #[test]
    fn answer_analysis_missing_assumption() {
        let output = analysis(
            vec![requirement("tmp:1", &["Q-VIS-003"])],
            json!([]),
            vec![],
            json!([]),
        );
        let ctx = actx(
            &["Q-VIS-001", "Q-VIS-002", "Q-VIS-003"],
            &[
                ("Q-VIS-001", AnswerKind::Default),
                ("Q-VIS-002", AnswerKind::Skip),
                ("Q-VIS-003", AnswerKind::Free),
            ],
            &[],
            &[],
        );
        assert_eq!(
            answer_analysis(&output, &ctx),
            vec![
                at(
                    "answer_analysis.missing_assumption",
                    "/assumptions",
                    "Answer Q-VIS-001 was accepted as the default but assumptions has no entry with source Q-VIS-001 and kind \"default\"."
                ),
                at(
                    "answer_analysis.missing_assumption",
                    "/assumptions",
                    "Answer Q-VIS-002 was skipped but assumptions has no entry with source Q-VIS-002 and kind \"skipped\"."
                ),
            ]
        );
    }

    #[test]
    fn answer_analysis_wrong_assumption_kind() {
        let output = analysis(
            vec![],
            json!([]),
            vec![
                assumption("Q-VIS-001", "skipped"),
                assumption("Q-VIS-002", "default"),
            ],
            json!([]),
        );
        let ctx = actx(
            &["Q-VIS-001", "Q-VIS-002"],
            &[
                ("Q-VIS-001", AnswerKind::Default),
                ("Q-VIS-002", AnswerKind::Skip),
            ],
            &[],
            &[],
        );
        assert_eq!(
            answer_analysis(&output, &ctx),
            vec![
                at(
                    "answer_analysis.wrong_assumption_kind",
                    "/assumptions/0/kind",
                    "Assumption for Q-VIS-001 has kind \"skipped\" but the answer was accepted as the default, so the kind must be \"default\"."
                ),
                at(
                    "answer_analysis.wrong_assumption_kind",
                    "/assumptions/1/kind",
                    "Assumption for Q-VIS-002 has kind \"default\" but the answer was skipped, so the kind must be \"skipped\"."
                ),
            ]
        );
    }

    #[test]
    fn answer_analysis_unused_answer() {
        let output = analysis(
            vec![requirement("tmp:1", &["Q-VIS-003"])],
            json!([]),
            vec![],
            json!([]),
        );
        let ctx = actx(
            &["Q-VIS-003", "Q-VIS-004", "Q-VIS-005"],
            &[
                ("Q-VIS-003", AnswerKind::Free),
                ("Q-VIS-004", AnswerKind::Option),
                ("Q-VIS-005", AnswerKind::Free),
            ],
            &[],
            &[],
        );
        assert_eq!(
            answer_analysis(&output, &ctx),
            vec![
                at(
                    "answer_analysis.unused_answer",
                    "/new_requirements",
                    "The option answer Q-VIS-004 is not cited by any new requirement and category_updates is empty, so cite Q-VIS-004 from a requirement or add a category_updates entry."
                ),
                at(
                    "answer_analysis.unused_answer",
                    "/new_requirements",
                    "The free answer Q-VIS-005 is not cited by any new requirement and category_updates is empty, so cite Q-VIS-005 from a requirement or add a category_updates entry."
                ),
            ]
        );
    }

    #[test]
    fn answer_analysis_cannot_supersede_a_requirement_from_another_scope() {
        let output = analysis(
            vec![requirement("tmp:1", &[])],
            json!([{ "old": "R-CON-011", "by": "tmp:1", "reason": "Refined here." }]),
            vec![],
            json!([]),
        );
        let mut ctx = actx(&[], &[], &["R-CON-011", "R-STY-001"], &[]);
        ctx.supersedable_requirements = owned(&["R-STY-001"]);
        let issues = answer_analysis(&output, &ctx);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "answer_analysis.superseded_scope");
        assert_eq!(issues[0].path, "/superseded/0/old");
    }

    #[test]
    fn answer_analysis_superseded_unknown() {
        let output = analysis(
            vec![requirement("tmp:1", &[])],
            json!([{ "old": "R-VIS-999", "by": "tmp:1", "reason": "Replaced." }]),
            vec![],
            json!([]),
        );
        let ctx = actx(&[], &[], &["R-VIS-001"], &["R-VIS-002"]);
        assert_eq!(
            answer_analysis(&output, &ctx),
            vec![at(
                "answer_analysis.superseded_unknown",
                "/superseded/0/old",
                "Requirement \"R-VIS-999\" does not exist, so it cannot be superseded."
            )]
        );
    }

    #[test]
    fn answer_analysis_superseded_inactive() {
        let output = analysis(
            vec![requirement("tmp:1", &[])],
            json!([{ "old": "R-VIS-002", "by": "tmp:1", "reason": "Replaced." }]),
            vec![],
            json!([]),
        );
        let ctx = actx(&[], &[], &["R-VIS-001"], &["R-VIS-002"]);
        assert_eq!(
            answer_analysis(&output, &ctx),
            vec![at(
                "answer_analysis.superseded_inactive",
                "/superseded/0/old",
                "Requirement \"R-VIS-002\" is already superseded, so supersede an active requirement instead."
            )]
        );
    }

    #[test]
    fn answer_analysis_superseded_by_unknown() {
        let output = analysis(
            vec![requirement("tmp:1", &[])],
            json!([{ "old": "R-VIS-001", "by": "tmp:9", "reason": "Replaced." }]),
            vec![],
            json!([]),
        );
        let ctx = actx(&[], &[], &["R-VIS-001"], &[]);
        assert_eq!(
            answer_analysis(&output, &ctx),
            vec![at(
                "answer_analysis.superseded_by_unknown",
                "/superseded/0/by",
                "\"tmp:9\" is not the key of a new requirement in this output, so point it at one of this output's new requirement keys."
            )]
        );
    }

    #[test]
    fn answer_analysis_duplicate_key() {
        let output = analysis(
            vec![
                requirement("tmp:1", &["Q-VIS-003"]),
                requirement("tmp:1", &["Q-VIS-003"]),
            ],
            json!([]),
            vec![],
            json!([]),
        );
        let ctx = actx(&["Q-VIS-003"], &[("Q-VIS-003", AnswerKind::Free)], &[], &[]);
        assert_eq!(
            answer_analysis(&output, &ctx),
            vec![at(
                "answer_analysis.duplicate_key",
                "/new_requirements/1/key",
                "Key \"tmp:1\" is already used by an earlier new requirement, so give this requirement a different key."
            )]
        );
    }

    #[test]
    fn answer_analysis_reads_in_order() {
        let output = analysis(
            vec![
                requirement("tmp:1", &["Q-VIS-003", "Q-BAD-1"]),
                requirement("tmp:1", &["Q-VIS-004"]),
            ],
            json!([
                { "old": "R-VIS-999", "by": "tmp:9", "reason": "Missing." },
                { "old": "R-VIS-002", "by": "tmp:1", "reason": "Already gone." }
            ]),
            vec![
                assumption("Q-VIS-001", "skipped"),
                assumption("Q-BAD-2", "default"),
            ],
            json!([]),
        );
        let ctx = actx(
            &["Q-VIS-001", "Q-VIS-002", "Q-VIS-003", "Q-VIS-004"],
            &[
                ("Q-VIS-001", AnswerKind::Default),
                ("Q-VIS-002", AnswerKind::Skip),
                ("Q-VIS-003", AnswerKind::Free),
                ("Q-VIS-004", AnswerKind::Option),
                ("Q-VIS-005", AnswerKind::Free),
            ],
            &["R-VIS-001"],
            &["R-VIS-002"],
        );
        assert_eq!(
            codes(&answer_analysis(&output, &ctx)),
            vec![
                (
                    "answer_analysis.source_not_in_round",
                    "/new_requirements/0/sources/1"
                ),
                ("answer_analysis.duplicate_key", "/new_requirements/1/key"),
                ("answer_analysis.superseded_unknown", "/superseded/0/old"),
                ("answer_analysis.superseded_by_unknown", "/superseded/0/by"),
                ("answer_analysis.superseded_inactive", "/superseded/1/old"),
                (
                    "answer_analysis.wrong_assumption_kind",
                    "/assumptions/0/kind"
                ),
                (
                    "answer_analysis.source_not_in_round",
                    "/assumptions/1/source"
                ),
                ("answer_analysis.missing_assumption", "/assumptions"),
                ("answer_analysis.unused_answer", "/new_requirements"),
            ]
        );
    }

    #[test]
    fn odd_shapes_do_not_panic() {
        let questions = qctx(2, &[], &[], &[]);
        assert_eq!(question_batch(&Value::Null, &questions), vec![]);
        let malformed_questions = question_batch(
            &json!({"questions": [1, "x"], "contradictions": {"between": ["nope"]}}),
            &questions,
        );
        assert_eq!(
            codes(&malformed_questions[..12]),
            vec![
                ("operator_question.question", "/questions/0/question"),
                ("operator_question.why", "/questions/0/why"),
                (
                    "operator_question.recommendation_reason",
                    "/questions/0/recommendation_reason"
                ),
                (
                    "operator_question.proposed_default",
                    "/questions/0/proposed_default"
                ),
                ("operator_question.options", "/questions/0/options"),
                (
                    "operator_question.proposed_default",
                    "/questions/0/proposed_default"
                ),
                ("operator_question.question", "/questions/1/question"),
                ("operator_question.why", "/questions/1/why"),
                (
                    "operator_question.recommendation_reason",
                    "/questions/1/recommendation_reason"
                ),
                (
                    "operator_question.proposed_default",
                    "/questions/1/proposed_default"
                ),
                ("operator_question.options", "/questions/1/options"),
                (
                    "operator_question.proposed_default",
                    "/questions/1/proposed_default"
                ),
            ]
        );
        assert_eq!(
            malformed_questions[12..],
            vec![
                at(
                    "question_batch.unknown_category",
                    "/questions/0/category",
                    "Category \"\" is not in this layer's category list, which is empty."
                ),
                at(
                    "question_batch.unknown_category",
                    "/questions/1/category",
                    "Category \"\" is not in this layer's category list, which is empty."
                ),
                at(
                    "question_batch.duplicate_in_batch",
                    "/questions/1/question",
                    "Question \"\" repeats the earlier question \"\" in this batch, so rewrite it or drop it."
                ),
                at(
                    "question_batch.duplicate_key",
                    "/questions/1/key",
                    "Key \"\" is already used by an earlier question, so give this question a different key."
                ),
            ]
        );

        let answers = actx(
            &[],
            &[
                ("Q-VIS-001", AnswerKind::Default),
                ("Q-VIS-003", AnswerKind::Free),
            ],
            &[],
            &[],
        );
        assert_eq!(
            answer_analysis(&Value::Null, &answers),
            vec![
                at(
                    "answer_analysis.missing_assumption",
                    "/assumptions",
                    "Answer Q-VIS-001 was accepted as the default but assumptions has no entry with source Q-VIS-001 and kind \"default\"."
                ),
                at(
                    "answer_analysis.unused_answer",
                    "/new_requirements",
                    "The free answer Q-VIS-003 is not cited by any new requirement and category_updates is empty, so cite Q-VIS-003 from a requirement or add a category_updates entry."
                ),
            ]
        );
    }

    #[test]
    fn normalise_cases() {
        assert_eq!(normalise("Which Database?"), "which database");
        assert_eq!(normalise("  Hello,   WORLD! "), "hello world");
        assert_eq!(normalise("end-to-end"), "endtoend");
        assert_eq!(normalise("don't"), "dont");
        assert_eq!(normalise("  \n\t "), "");
        assert_eq!(normalise("A\t\tB"), "a b");
        assert_eq!(normalise("???"), "");
        assert_eq!(normalise("foo_bar"), "foobar");
        assert_eq!(normalise("v1.2 release"), "v12 release");
        assert_eq!(normalise("a\u{00a0}b"), "a b");
    }

    #[test]
    fn similarity_values() {
        assert_eq!(similarity("Which database?", "Which database?"), 1.0);
        assert_eq!(similarity("ABC", "abc"), 1.0);
        let punctuated = similarity("Which database?", "Which database ?");
        assert!(
            punctuated >= DUPLICATE_SIMILARITY,
            "{punctuated} should be at least {DUPLICATE_SIMILARITY}"
        );
        let unrelated = similarity("Which database?", "How many pilot users complete the task?");
        assert!(unrelated < 0.5, "{unrelated} should be under 0.5");
        assert_eq!(similarity("", ""), 1.0);
        assert_eq!(similarity("???", "   "), 1.0);
        assert_eq!(similarity("kitten", "sitting"), 1.0 - 3.0 / 7.0);
        // A transposition is two edits in Levenshtein.
        assert_eq!(similarity("ab", "ba"), 0.0);
        let one_edit = similarity("which database", "which databas");
        assert!(
            one_edit >= DUPLICATE_SIMILARITY,
            "{one_edit} should be at least {DUPLICATE_SIMILARITY}"
        );
        let two_edits = similarity("which database", "which databa");
        assert!(
            two_edits < DUPLICATE_SIMILARITY,
            "{two_edits} should be under {DUPLICATE_SIMILARITY}"
        );
    }

    fn contradiction(between: &[&str], question: &str) -> Value {
        json!({"between": between, "explanation": "They disagree.", "question": question, "why":"This resolves which requirement controls. I recommend following the requirement because it records explicit intent.", "recommendation_reason":"I recommend this choice because it keeps the fixture within its stated pilot scope.", "proposed_default":"Follow the requirement", "options":["Follow the requirement", "Keep the assumption"]})
    }

    fn earlier(qid: &str, between: &[&str], skipped: bool) -> EarlierContradiction {
        EarlierContradiction {
            qid: qid.into(),
            between: owned(between),
            skipped,
        }
    }

    #[test]
    fn contradiction_questions_must_be_real_questions() {
        let known = ["A-INTAKE-I9", "R-VIS-004", "Q-VIS-007"];
        let ctx = qctx(6, &["actors"], &[], &known);
        for bad in [
            "q-1-actors",
            "Q-VIS-007",
            "tmp:2",
            "SMTP relay conflict",
            "",
        ] {
            let out = batch(
                vec![],
                json!([contradiction(&["A-INTAKE-I9", "R-VIS-004"], bad)]),
            );
            let issues = question_batch(&out, &ctx);
            assert_eq!(
                issues
                    .iter()
                    .map(|i| (i.code.as_str(), i.path.as_str()))
                    .collect::<Vec<_>>(),
                if bad.is_empty() {
                    vec![
                        ("operator_question.question", "/contradictions/0/question"),
                        (
                            "question_batch.contradiction_not_a_question",
                            "/contradictions/0/question",
                        ),
                    ]
                } else {
                    vec![(
                        "question_batch.contradiction_not_a_question",
                        "/contradictions/0/question",
                    )]
                },
                "{bad}"
            );
        }
        let good = contradiction(
            &["A-INTAKE-I9", "R-VIS-004"],
            "The intake says no external systems, but invitations use the SMTP relay: which is right?",
        );
        assert_eq!(question_batch(&batch(vec![], json!([good])), &ctx), vec![]);
    }

    #[test]
    fn open_or_skipped_contradictions_are_not_raised_again() {
        let mut ctx = actx(&["Q-VIS-009"], &[("Q-VIS-009", AnswerKind::Skip)], &[], &[]);
        ctx.earlier_contradictions = vec![
            earlier("Q-VIS-007", &["A-INTAKE-I9", "R-VIS-002"], true),
            earlier("Q-VIS-008", &["A-INTAKE-I10", "R-VIS-005"], false),
        ];
        let question = "The intake says no external systems, but email is sent: which is right?";
        let out = |between: &[&str]| {
            json!({
                "new_requirements": [], "superseded": [],
                "assumptions": [{"source": "Q-VIS-009", "text": "Left open.", "kind": "skipped"}],
                "category_updates": [],
                "contradictions": [contradiction(between, question)]
            })
        };
        // The same anchor with different requirements is the same contradiction.
        let issues = answer_analysis(&out(&["A-INTAKE-I9", "R-VIS-004", "R-VIS-005"]), &ctx);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert_eq!(issues[0].code, "answer_analysis.contradiction_repeated");
        assert!(issues[0].message.contains("Q-VIS-007") && issues[0].message.contains("skipped"));
        // Naming the earlier contradiction question is a repeat too; an open one says so.
        let issues = answer_analysis(&out(&["Q-VIS-008", "R-VIS-009"]), &ctx);
        assert!(issues[0].message.contains("still waiting"), "{issues:?}");
        // A contradiction about other statements is new.
        assert_eq!(
            answer_analysis(&out(&["R-VIS-010", "R-VIS-011"]), &ctx),
            vec![]
        );
    }

    fn dctx(
        required: &[(&str, qboot_diagram::Kind)],
        min_of_kind: &[(qboot_diagram::Kind, usize)],
        active: &[&str],
        open: &[&str],
        layer: &[&str],
        allow_ac: bool,
    ) -> DiagramSetContext {
        DiagramSetContext {
            required: required
                .iter()
                .map(|(name, kind)| ((*name).to_string(), *kind))
                .collect(),
            min_of_kind: min_of_kind.to_vec(),
            active_ids: owned(active),
            open_questions: owned(open),
            layer_requirements: owned(layer),
            allow_ac,
        }
    }

    fn ctx_vision(allow_ac: bool) -> DiagramSetContext {
        dctx(
            &[("context", qboot_diagram::Kind::Graph)],
            &[(qboot_diagram::Kind::Graph, 1)],
            &["R-VIS-001", "R-VIS-002", "R-VIS-003", "A-VIS-001"],
            &["Q-VIS-009"],
            &["R-VIS-001", "R-VIS-002", "R-VIS-003"],
            allow_ac,
        )
    }

    fn context_graph(
        name: &str,
        author_tags: &[&str],
        system_tags: &[&str],
        smtp_tags: &[&str],
        edge_to: &str,
    ) -> Value {
        json!({
            "name": name,
            "kind": "graph",
            "title": "Context",
            "graph": {
                "direction": "LR",
                "nodes": [
                    {"id": "author", "label": "Author", "kind": "actor", "tags": author_tags},
                    {"id": "system", "label": "Approvals", "kind": "system", "tags": system_tags},
                    {"id": "smtp", "label": "SMTP relay", "kind": "external", "tags": smtp_tags}
                ],
                "edges": [{
                    "id": "submit",
                    "from": "author",
                    "to": edge_to,
                    "label": "submits",
                    "tags": ["A-VIS-001"]
                }]
            }
        })
    }

    fn vision_graph() -> Value {
        context_graph(
            "context",
            &["R-VIS-001"],
            &["R-VIS-002", "?tmp:1"],
            &["?Q-VIS-009"],
            "system",
        )
    }

    fn new_q(key: &str) -> Value {
        json!({
            "key": key,
            "category": "actors",
            "question": "Who else sends mail?",
            "why": "The relay is drawn but not required.", "recommendation_reason":"I recommend this choice because it keeps the fixture within its stated pilot scope.",
            "proposed_default": "Only the system sends mail.",
            "options": ["Only the system sends mail.", "Coordinators can send mail too."]
        })
    }

    fn not_drawn_entry(id: &str) -> Value {
        json!({"id": id, "reason": "A quality target, not a structure."})
    }

    fn set(diagrams: Vec<Value>, questions: Vec<Value>, not_drawn: Vec<Value>) -> Value {
        json!({
            "diagrams": diagrams,
            "new_questions": questions,
            "not_drawn": not_drawn
        })
    }

    fn vision_output() -> Value {
        set(
            vec![vision_graph()],
            vec![new_q("tmp:1")],
            vec![not_drawn_entry("R-VIS-003")],
        )
    }

    fn assert_unknown_at(diagram: Value, active: &[&str], path: &str) {
        let output = set(vec![diagram], vec![], vec![]);
        let ctx = dctx(&[], &[], active, &[], active, false);
        assert_eq!(
            codes(&diagram_set(&output, &ctx)),
            vec![("diagram_set.unknown_tag", path)],
            "{path}"
        );
    }

    #[test]
    fn valid_vision_set_has_no_issues() {
        assert_eq!(diagram_set(&vision_output(), &ctx_vision(false)), vec![]);
    }

    #[test]
    fn diagram_set_invalid_diagram() {
        let output = set(
            vec![vision_graph(), json!({"kind": "nope"})],
            vec![new_q("tmp:1")],
            vec![not_drawn_entry("R-VIS-003")],
        );
        assert_eq!(
            codes(&diagram_set(&output, &ctx_vision(false))),
            vec![("diagram_set.invalid_diagram", "/diagrams/1")]
        );
    }

    #[test]
    fn diagram_set_duplicate_name() {
        let output = set(
            vec![vision_graph(), vision_graph()],
            vec![new_q("tmp:1")],
            vec![not_drawn_entry("R-VIS-003")],
        );
        assert_eq!(
            codes(&diagram_set(&output, &ctx_vision(false))),
            vec![("diagram_set.duplicate_name", "/diagrams/1/name")]
        );
    }

    #[test]
    fn diagram_set_invalid_element() {
        let output = set(
            vec![context_graph(
                "context",
                &["R-VIS-001"],
                &["R-VIS-002", "?tmp:1"],
                &["?Q-VIS-009"],
                "missing",
            )],
            vec![new_q("tmp:1")],
            vec![not_drawn_entry("R-VIS-003")],
        );
        assert_eq!(
            codes(&diagram_set(&output, &ctx_vision(false))),
            vec![(
                "diagram_set.invalid_element",
                "/diagrams/0/graph/edges/0/to"
            )]
        );
    }

    #[test]
    fn diagram_set_missing_diagram() {
        let output = set(
            vec![context_graph(
                "containers",
                &["R-VIS-001"],
                &["R-VIS-002", "?tmp:1"],
                &["?Q-VIS-009"],
                "system",
            )],
            vec![new_q("tmp:1")],
            vec![not_drawn_entry("R-VIS-003")],
        );
        assert_eq!(
            codes(&diagram_set(&output, &ctx_vision(false))),
            vec![("diagram_set.missing_diagram", "/diagrams")]
        );
    }

    #[test]
    fn diagram_set_min_of_kind() {
        let mut ctx = ctx_vision(false);
        ctx.min_of_kind = vec![(qboot_diagram::Kind::Sequence, 1)];
        let issues = diagram_set(&vision_output(), &ctx);
        assert_eq!(
            codes(&issues),
            vec![("diagram_set.missing_diagram", "/diagrams")]
        );
        assert!(
            issues[0].message.contains("sequence"),
            "{}",
            issues[0].message
        );
    }

    #[test]
    fn diagram_set_unknown_tag() {
        let output = set(
            vec![context_graph(
                "context",
                &["R-VIS-001", "R-NO-1"],
                &["R-VIS-002", "?tmp:1"],
                &["?Q-VIS-009"],
                "system",
            )],
            vec![new_q("tmp:1")],
            vec![not_drawn_entry("R-VIS-003")],
        );
        assert_eq!(
            codes(&diagram_set(&output, &ctx_vision(false))),
            vec![(
                "diagram_set.unknown_tag",
                "/diagrams/0/graph/nodes/0/tags/1"
            )]
        );

        let mut ctx = ctx_vision(false);
        ctx.open_questions.clear();
        assert_eq!(
            codes(&diagram_set(&vision_output(), &ctx)),
            vec![(
                "diagram_set.unknown_tag",
                "/diagrams/0/graph/nodes/2/tags/0"
            )]
        );
    }

    #[test]
    fn diagram_set_ac_tags() {
        let output = set(
            vec![context_graph(
                "context",
                &["R-VIS-001", "AC1"],
                &["R-VIS-002", "?tmp:1"],
                &["?Q-VIS-009"],
                "system",
            )],
            vec![new_q("tmp:1")],
            vec![not_drawn_entry("R-VIS-003")],
        );
        assert_eq!(
            codes(&diagram_set(&output, &ctx_vision(false))),
            vec![(
                "diagram_set.unknown_tag",
                "/diagrams/0/graph/nodes/0/tags/1"
            )]
        );
        let mut listed = ctx_vision(false);
        listed.active_ids.push("AC1".to_string());
        assert_eq!(
            codes(&diagram_set(&output, &listed)),
            vec![(
                "diagram_set.unknown_tag",
                "/diagrams/0/graph/nodes/0/tags/1"
            )]
        );
        assert_eq!(diagram_set(&output, &ctx_vision(true)), vec![]);
    }

    #[test]
    fn diagram_set_tmp_without_question() {
        let output = set(
            vec![vision_graph()],
            vec![],
            vec![not_drawn_entry("R-VIS-003")],
        );
        assert_eq!(
            codes(&diagram_set(&output, &ctx_vision(false))),
            vec![(
                "diagram_set.tmp_without_question",
                "/diagrams/0/graph/nodes/1/tags/1"
            )]
        );
    }

    #[test]
    fn diagram_set_question_without_tmp() {
        let output = set(
            vec![context_graph(
                "context",
                &["R-VIS-001"],
                &["R-VIS-002"],
                &["?Q-VIS-009"],
                "system",
            )],
            vec![new_q("tmp:1")],
            vec![not_drawn_entry("R-VIS-003")],
        );
        assert_eq!(
            codes(&diagram_set(&output, &ctx_vision(false))),
            vec![("diagram_set.question_without_tmp", "/new_questions/0")]
        );
    }

    #[test]
    fn diagram_set_requirement_not_drawn() {
        let output = set(vec![vision_graph()], vec![new_q("tmp:1")], vec![]);
        assert_eq!(
            codes(&diagram_set(&output, &ctx_vision(false))),
            vec![("diagram_set.requirement_not_drawn", "/not_drawn")]
        );
    }

    #[test]
    fn diagram_set_not_drawn_but_cited() {
        let output = set(
            vec![vision_graph()],
            vec![new_q("tmp:1")],
            vec![not_drawn_entry("R-VIS-001"), not_drawn_entry("R-VIS-003")],
        );
        assert_eq!(
            codes(&diagram_set(&output, &ctx_vision(false))),
            vec![("diagram_set.not_drawn_but_cited", "/not_drawn/0/id")]
        );
    }

    #[test]
    fn diagram_set_not_drawn_unknown() {
        let output = set(
            vec![vision_graph()],
            vec![new_q("tmp:1")],
            vec![not_drawn_entry("R-VIS-003"), not_drawn_entry("R-VIS-999")],
        );
        assert_eq!(
            codes(&diagram_set(&output, &ctx_vision(false))),
            vec![("diagram_set.not_drawn_unknown", "/not_drawn/1/id")]
        );
    }

    #[test]
    fn diagram_set_unknown_tag_paths() {
        assert_unknown_at(
            json!({
                "name": "context",
                "kind": "graph",
                "title": "Context",
                "graph": {
                    "direction": "LR",
                    "groups": [{"id": "core", "label": "Core", "tags": ["R-NO-1"]}],
                    "nodes": [{
                        "id": "author",
                        "label": "Author",
                        "kind": "actor",
                        "group": "core",
                        "tags": ["R-VIS-001"]
                    }],
                    "edges": []
                }
            }),
            &["R-VIS-001"],
            "/diagrams/0/graph/groups/0/tags/0",
        );
        assert_unknown_at(
            json!({
                "name": "login",
                "kind": "sequence",
                "title": "Login",
                "sequence": {
                    "participants": [
                        {"id": "user", "label": "User", "tags": ["R-VIS-001"]},
                        {"id": "app", "label": "App", "tags": ["R-NO-1"]}
                    ],
                    "messages": [{
                        "id": "go",
                        "from": "user",
                        "to": "app",
                        "label": "starts",
                        "kind": "call",
                        "tags": ["R-VIS-002"]
                    }]
                }
            }),
            &["R-VIS-001", "R-VIS-002"],
            "/diagrams/0/sequence/participants/1/tags/0",
        );
        assert_unknown_at(
            json!({
                "name": "life",
                "kind": "state",
                "title": "Life",
                "state": {
                    "entity": "Document",
                    "states": [
                        {"id": "draft", "label": "Draft", "tags": ["R-VIS-001"]},
                        {"id": "done", "label": "Done", "tags": ["R-VIS-002"]}
                    ],
                    "transitions": [{
                        "id": "go",
                        "from": "draft",
                        "to": "done",
                        "event": "finish",
                        "tags": ["R-NO-1"]
                    }]
                }
            }),
            &["R-VIS-001", "R-VIS-002"],
            "/diagrams/0/state/transitions/0/tags/0",
        );
        assert_unknown_at(
            json!({
                "name": "data",
                "kind": "er",
                "title": "Data",
                "er": {
                    "entities": [{
                        "id": "doc",
                        "label": "Document",
                        "tags": ["R-VIS-001"],
                        "fields": [{"name": "id", "type": "text", "tags": ["R-NO-1"]}]
                    }],
                    "relations": []
                }
            }),
            &["R-VIS-001"],
            "/diagrams/0/er/entities/0/fields/0/tags/0",
        );
        assert_unknown_at(
            json!({
                "name": "data",
                "kind": "er",
                "title": "Data",
                "er": {
                    "entities": [
                        {
                            "id": "doc",
                            "label": "Document",
                            "tags": ["R-VIS-001"],
                            "fields": [{"name": "id", "type": "text"}]
                        },
                        {
                            "id": "user",
                            "label": "User",
                            "tags": ["R-VIS-002"],
                            "fields": [{"name": "id", "type": "text"}]
                        }
                    ],
                    "relations": [{
                        "id": "owns",
                        "from": "user",
                        "to": "doc",
                        "cardinality": "1-n",
                        "tags": ["R-NO-1"]
                    }]
                }
            }),
            &["R-VIS-001", "R-VIS-002"],
            "/diagrams/0/er/relations/0/tags/0",
        );
        assert_unknown_at(
            json!({
                "name": "home",
                "kind": "wireframe",
                "title": "Home",
                "wireframe": {
                    "screen": "Home",
                    "lines": ["+--+", "|  |", "+--+"],
                    "annotations": [{
                        "id": "title",
                        "line": 0,
                        "label": "Title",
                        "tags": ["R-NO-1"]
                    }]
                }
            }),
            &[],
            "/diagrams/0/wireframe/annotations/0/tags/0",
        );
    }

    #[test]
    fn diagram_set_reads_in_order() {
        let bad = context_graph(
            "context",
            &["R-VIS-001", "R-NO-1", "AC1"],
            &["R-VIS-002", "?tmp:1"],
            &["?Q-VIS-008"],
            "missing",
        );
        let output = set(
            vec![bad, vision_graph(), json!({"kind": "nope"})],
            vec![new_q("tmp:9")],
            vec![not_drawn_entry("R-VIS-001"), not_drawn_entry("R-VIS-999")],
        );
        let mut ctx = ctx_vision(false);
        ctx.required
            .push(("containers".to_string(), qboot_diagram::Kind::Graph));
        ctx.min_of_kind = vec![(qboot_diagram::Kind::Sequence, 1)];
        ctx.layer_requirements = owned(&["R-VIS-001", "R-VIS-002", "R-VIS-004"]);
        let issues = diagram_set(&output, &ctx);
        assert_eq!(
            codes(&issues),
            vec![
                ("diagram_set.invalid_diagram", "/diagrams/2"),
                ("diagram_set.duplicate_name", "/diagrams/1/name"),
                (
                    "diagram_set.invalid_element",
                    "/diagrams/0/graph/edges/0/to"
                ),
                ("diagram_set.missing_diagram", "/diagrams"),
                ("diagram_set.missing_diagram", "/diagrams"),
                (
                    "diagram_set.unknown_tag",
                    "/diagrams/0/graph/nodes/0/tags/1"
                ),
                (
                    "diagram_set.unknown_tag",
                    "/diagrams/0/graph/nodes/0/tags/2"
                ),
                (
                    "diagram_set.unknown_tag",
                    "/diagrams/0/graph/nodes/2/tags/0"
                ),
                (
                    "diagram_set.tmp_without_question",
                    "/diagrams/0/graph/nodes/1/tags/1"
                ),
                (
                    "diagram_set.tmp_without_question",
                    "/diagrams/1/graph/nodes/1/tags/1"
                ),
                ("diagram_set.question_without_tmp", "/new_questions/0"),
                ("diagram_set.requirement_not_drawn", "/not_drawn"),
                ("diagram_set.not_drawn_but_cited", "/not_drawn/0/id"),
                ("diagram_set.not_drawn_unknown", "/not_drawn/1/id"),
            ]
        );
        assert!(
            issues[3].message.contains("containers"),
            "{}",
            issues[3].message
        );
        assert!(
            issues[4].message.contains("sequence"),
            "{}",
            issues[4].message
        );
    }

    #[test]
    fn diagram_set_odd_shapes_do_not_panic() {
        let ctx = ctx_vision(false);
        assert_eq!(
            codes(&diagram_set(&Value::Null, &ctx)),
            vec![
                ("diagram_set.missing_diagram", "/diagrams"),
                ("diagram_set.missing_diagram", "/diagrams"),
                ("diagram_set.requirement_not_drawn", "/not_drawn"),
                ("diagram_set.requirement_not_drawn", "/not_drawn"),
                ("diagram_set.requirement_not_drawn", "/not_drawn"),
            ]
        );
        let output = json!({
            "diagrams": [1, {"name": "context", "kind": "graph", "title": "Context", "graph": {}}],
            "new_questions": [1, {"key": "tmp:9"}],
            "not_drawn": [1, {"id": "R-NO-1"}]
        });
        assert_eq!(
            codes(&diagram_set(&output, &ctx)),
            vec![
                ("operator_question.question", "/new_questions/0/question"),
                ("operator_question.why", "/new_questions/0/why"),
                (
                    "operator_question.recommendation_reason",
                    "/new_questions/0/recommendation_reason"
                ),
                (
                    "operator_question.proposed_default",
                    "/new_questions/0/proposed_default"
                ),
                ("operator_question.options", "/new_questions/0/options"),
                (
                    "operator_question.proposed_default",
                    "/new_questions/0/proposed_default"
                ),
                ("operator_question.question", "/new_questions/1/question"),
                ("operator_question.why", "/new_questions/1/why"),
                (
                    "operator_question.recommendation_reason",
                    "/new_questions/1/recommendation_reason"
                ),
                (
                    "operator_question.proposed_default",
                    "/new_questions/1/proposed_default"
                ),
                ("operator_question.options", "/new_questions/1/options"),
                (
                    "operator_question.proposed_default",
                    "/new_questions/1/proposed_default"
                ),
                ("diagram_set.invalid_diagram", "/diagrams/0"),
                ("diagram_set.invalid_diagram", "/diagrams/1"),
                ("diagram_set.missing_diagram", "/diagrams"),
                ("diagram_set.missing_diagram", "/diagrams"),
                ("diagram_set.question_without_tmp", "/new_questions/0"),
                ("diagram_set.question_without_tmp", "/new_questions/1"),
                ("diagram_set.requirement_not_drawn", "/not_drawn"),
                ("diagram_set.requirement_not_drawn", "/not_drawn"),
                ("diagram_set.requirement_not_drawn", "/not_drawn"),
                ("diagram_set.not_drawn_unknown", "/not_drawn/0/id"),
                ("diagram_set.not_drawn_unknown", "/not_drawn/1/id"),
            ]
        );
    }

    const VISION_HEADINGS: &[&str] = &[
        "Purpose",
        "Actors",
        "Goals",
        "Non-goals",
        "Success measures",
        "Constraints",
        "Risks",
    ];
    const ARCHITECTURE_HEADINGS: &[&str] = &[
        "Containers",
        "Data stores",
        "Communication",
        "Deployment",
        "Trust boundaries",
        "Failure handling",
        "Observability",
        "Performance targets",
    ];
    const ADR_HEADINGS: &[&str] = &["Context", "Decision", "Alternatives", "Consequences"];
    const ENTITY_HEADINGS: &[&str] = &["Fields", "Owner", "Invariants", "Lifecycle", "Errors"];
    const MODULE_HEADINGS: &[&str] = &["Signatures", "Errors", "Preconditions", "Postconditions"];

    fn test_headings(doc: &str, form: Option<&str>) -> Option<Vec<String>> {
        let list: &[&str] = match (doc, form) {
            ("vision", _) => VISION_HEADINGS,
            ("architecture", _) => ARCHITECTURE_HEADINGS,
            ("adr", _) => ADR_HEADINGS,
            ("glossary", _) => &["Terms"],
            (name, Some("entity")) if name.starts_with("contract:") => ENTITY_HEADINGS,
            (name, Some("module")) if name.starts_with("contract:") => MODULE_HEADINGS,
            _ => return None,
        };
        Some(owned(list))
    }

    fn vision_only_headings(doc: &str, _: Option<&str>) -> Option<Vec<String>> {
        if doc == "vision" {
            Some(owned(VISION_HEADINGS))
        } else {
            None
        }
    }

    fn short_headings(doc: &str, _: Option<&str>) -> Option<Vec<String>> {
        if doc == "vision" {
            Some(owned(&["Purpose", "Actors", "Goals"]))
        } else {
            None
        }
    }

    #[allow(clippy::type_complexity)]
    fn draft_ctx<'a>(
        layer: &str,
        active: &[&str],
        superseded: &[(&str, &str)],
        open: &[&str],
        headings: &'a dyn Fn(&str, Option<&str>) -> Option<Vec<String>>,
    ) -> SpecDraftContext<'a> {
        SpecDraftContext {
            layer: layer.to_string(),
            active_ids: owned(active),
            superseded: superseded
                .iter()
                .map(|(old, new)| ((*old).to_string(), (*new).to_string()))
                .collect(),
            open_questions: owned(open),
            headings,
        }
    }

    fn block(text: &str, traces: &[&str]) -> Value {
        json!({
            "type": "text",
            "text": text,
            "traces": traces
        })
    }

    fn section(heading: &str, traces: &[&str]) -> Value {
        json!({
            "heading": heading,
            "blocks": [block("A traced statement about the product.", traces)]
        })
    }

    fn traced_doc(doc: &str, headings: &[&str], trace: &str) -> Value {
        let sections: Vec<Value> = headings
            .iter()
            .map(|heading| section(heading, &[trace]))
            .collect();
        json!({
            "doc": doc,
            "title": "Title",
            "sections": sections
        })
    }

    fn traced_adr(key: &str, trace: &str) -> Value {
        let mut doc = traced_doc("adr", ADR_HEADINGS, trace);
        doc["adr_key"] = json!(key);
        doc
    }

    fn traced_contract(doc: &str, form: &str, headings: &[&str], trace: &str) -> Value {
        let mut value = traced_doc(doc, headings, trace);
        value["form"] = json!(form);
        value
    }

    fn spec(documents: Vec<Value>, questions: Vec<Value>) -> Value {
        json!({
            "documents": documents,
            "new_questions": questions
        })
    }

    fn draft_question(key: &str) -> Value {
        json!({
            "key": key,
            "category": "actors",
            "question": "Who approves a document?",
            "why": "It changes the flow.", "recommendation_reason":"I recommend this choice because it keeps the fixture within its stated pilot scope.",
            "proposed_default": "The author.",
            "options": ["The author.", "A separate reviewer."]
        })
    }

    fn vision_sections(trace: &str) -> Vec<Value> {
        let mut sections = vec![json!({
            "heading": " purpose ",
            "blocks": [block(
                "Authors submit work and a reviewer approves it.",
                &[trace, "?Q-VIS-009", "?tmp:1"]
            )]
        })];
        for heading in VISION_HEADINGS.iter().skip(1) {
            let heading = if *heading == "Actors" {
                " actors "
            } else {
                *heading
            };
            sections.push(section(heading, &[trace]));
        }
        sections
    }

    #[test]
    fn valid_vision_draft_has_no_issues() {
        let output = spec(
            vec![json!({
                "doc": "vision",
                "title": "Vision",
                "sections": vision_sections("R-VIS-001")
            })],
            vec![draft_question("tmp:1")],
        );
        let ctx = draft_ctx(
            "vision",
            &["R-VIS-001", "A-INTAKE-I1"],
            &[],
            &["Q-VIS-009"],
            &test_headings,
        );
        assert_eq!(spec_draft(&output, &ctx), vec![]);
    }

    #[test]
    fn spec_draft_doc_not_allowed() {
        let adr = json!({
            "doc": "adr",
            "adr_key": "tmp:1",
            "title": "Use files",
            "sections": [section("Nope", &["R-VIS-001"])]
        });
        let output = spec(
            vec![traced_doc("vision", VISION_HEADINGS, "R-VIS-001"), adr],
            vec![],
        );
        let ctx = draft_ctx("vision", &["R-VIS-001"], &[], &[], &vision_only_headings);
        assert_eq!(
            codes(&spec_draft(&output, &ctx)),
            vec![("spec_draft.doc_not_allowed", "/documents/1/doc")]
        );
    }

    #[test]
    fn spec_draft_duplicate_doc() {
        let output = spec(
            vec![
                traced_doc("vision", VISION_HEADINGS, "R-VIS-001"),
                traced_doc("vision", VISION_HEADINGS, "R-VIS-001"),
            ],
            vec![],
        );
        let ctx = draft_ctx("vision", &["R-VIS-001"], &[], &[], &test_headings);
        assert_eq!(
            codes(&spec_draft(&output, &ctx)),
            vec![("spec_draft.duplicate_doc", "/documents/1/doc")]
        );
    }

    #[test]
    fn spec_draft_missing_doc() {
        let output = spec(vec![traced_adr("tmp:1", "R-ARC-001")], vec![]);
        let ctx = draft_ctx("architecture", &["R-ARC-001"], &[], &[], &test_headings);
        assert_eq!(
            codes(&spec_draft(&output, &ctx)),
            vec![("spec_draft.missing_doc", "/documents")]
        );
    }

    #[test]
    fn spec_draft_form() {
        let glossary = json!({
            "doc": "glossary",
            "title": "Glossary",
            "form": "entity",
            "sections": [section("Terms", &["R-CON-001"])]
        });
        let contract = json!({
            "doc": "contract:pay",
            "title": "Pay",
            "sections": [section("Notes", &["R-CON-001"])]
        });
        let output = spec(vec![glossary, contract], vec![]);
        let ctx = draft_ctx("contracts", &["R-CON-001"], &[], &[], &test_headings);
        assert_eq!(
            codes(&spec_draft(&output, &ctx)),
            vec![
                ("spec_draft.form", "/documents/0/form"),
                ("spec_draft.form", "/documents/1"),
            ]
        );
    }

    #[test]
    fn spec_draft_adr_key() {
        let mut architecture = traced_doc("architecture", ARCHITECTURE_HEADINGS, "R-ARC-001");
        architecture["adr_key"] = json!("tmp:9");
        let missing = traced_doc("adr", ADR_HEADINGS, "R-ARC-001");
        let output = spec(
            vec![
                architecture,
                missing,
                traced_adr("tmp:1", "R-ARC-001"),
                traced_adr("tmp:1", "R-ARC-001"),
            ],
            vec![],
        );
        let ctx = draft_ctx("architecture", &["R-ARC-001"], &[], &[], &test_headings);
        assert_eq!(
            codes(&spec_draft(&output, &ctx)),
            vec![
                ("spec_draft.adr_key", "/documents/0/adr_key"),
                ("spec_draft.adr_key", "/documents/1/adr_key"),
                ("spec_draft.adr_key", "/documents/3/adr_key"),
            ]
        );
    }

    #[test]
    fn spec_draft_headings() {
        let sections = vec![
            section("Intro", &["R-VIS-001"]),
            section("Goals", &["R-VIS-001"]),
            section(" purpose ", &["R-VIS-001"]),
            section("PURPOSE", &["R-VIS-001"]),
        ];
        let output = spec(
            vec![json!({
                "doc": "vision",
                "title": "Vision",
                "sections": sections
            })],
            vec![],
        );
        let ctx = draft_ctx("vision", &["R-VIS-001"], &[], &[], &short_headings);
        let issues = spec_draft(&output, &ctx);
        assert_eq!(
            codes(&issues),
            vec![
                ("spec_draft.headings", "/documents/0/sections"),
                ("spec_draft.headings", "/documents/0/sections/0/heading"),
                ("spec_draft.headings", "/documents/0/sections/2/heading"),
                ("spec_draft.headings", "/documents/0/sections/3/heading"),
            ]
        );
        assert!(
            issues[0].message.contains("Actors"),
            "{}",
            issues[0].message
        );
        assert!(issues[1].message.contains("Intro"), "{}", issues[1].message);
        assert!(
            issues[2].message.contains("out of order"),
            "{}",
            issues[2].message
        );
        assert!(
            issues[3].message.contains("repeated"),
            "{}",
            issues[3].message
        );
    }

    #[test]
    fn spec_draft_unknown_trace() {
        let mut sections = vision_sections("R-VIS-001");
        sections[0] = json!({
            "heading": "Purpose",
            "blocks": [block("A traced statement.", &["R-VIS-001", "NOPE", "?Q-VIS-008"])]
        });
        let output = spec(
            vec![json!({
                "doc": "vision",
                "title": "Vision",
                "sections": sections
            })],
            vec![draft_question("tmp:1")],
        );
        let ctx = draft_ctx(
            "vision",
            &["R-VIS-001"],
            &[],
            &["Q-VIS-009"],
            &test_headings,
        );
        assert_eq!(
            codes(&spec_draft(&output, &ctx)),
            vec![
                (
                    "spec_draft.unknown_trace",
                    "/documents/0/sections/0/blocks/0/traces/1"
                ),
                (
                    "spec_draft.unknown_trace",
                    "/documents/0/sections/0/blocks/0/traces/2"
                ),
            ]
        );
    }

    #[test]
    fn spec_draft_superseded_trace() {
        let mut sections = vision_sections("R-VIS-001");
        sections[0] = json!({
            "heading": "Purpose",
            "blocks": [
                block("The old rule.", &["R-VIS-003"]),
                block("The other old rule.", &["R-VIS-004"])
            ]
        });
        let output = spec(
            vec![json!({
                "doc": "vision",
                "title": "Vision",
                "sections": sections
            })],
            vec![],
        );
        let ctx = draft_ctx(
            "vision",
            &["R-VIS-001"],
            &[("R-VIS-003", "R-VIS-007"), ("R-VIS-004", "")],
            &[],
            &test_headings,
        );
        assert_eq!(
            spec_draft(&output, &ctx),
            vec![
                at(
                    "spec_draft.superseded_trace",
                    "/documents/0/sections/0/blocks/0/traces/0",
                    "R-VIS-003 was superseded by R-VIS-007, so cite R-VIS-007."
                ),
                at(
                    "spec_draft.superseded_trace",
                    "/documents/0/sections/0/blocks/1/traces/0",
                    "R-VIS-004 was superseded, so cite the id that replaced it."
                ),
            ]
        );
    }

    #[test]
    fn spec_draft_untraced_block() {
        let mut sections = vision_sections("R-VIS-001");
        sections[0] = json!({
            "heading": "Purpose",
            "blocks": [block("Only a question.", &["?Q-VIS-009"])]
        });
        let output = spec(
            vec![json!({
                "doc": "vision",
                "title": "Vision",
                "sections": sections
            })],
            vec![],
        );
        let ctx = draft_ctx(
            "vision",
            &["R-VIS-001"],
            &[],
            &["Q-VIS-009"],
            &test_headings,
        );
        assert_eq!(
            codes(&spec_draft(&output, &ctx)),
            vec![(
                "spec_draft.untraced_block",
                "/documents/0/sections/0/blocks/0/traces"
            )]
        );
    }

    #[test]
    fn spec_draft_tmp_without_question() {
        let mut sections = vision_sections("R-VIS-001");
        sections[0] = json!({
            "heading": "Purpose",
            "blocks": [block("A traced statement.", &["R-VIS-001", "?tmp:4"])]
        });
        let output = spec(
            vec![json!({
                "doc": "vision",
                "title": "Vision",
                "sections": sections
            })],
            vec![draft_question("tmp:1")],
        );
        let ctx = draft_ctx("vision", &["R-VIS-001"], &[], &[], &test_headings);
        assert_eq!(
            codes(&spec_draft(&output, &ctx)),
            vec![(
                "spec_draft.tmp_without_question",
                "/documents/0/sections/0/blocks/0/traces/1"
            )]
        );
    }

    #[test]
    fn spec_draft_duplicate_question_key() {
        let output = spec(
            vec![traced_doc("vision", VISION_HEADINGS, "R-VIS-001")],
            vec![draft_question("tmp:1"), draft_question("tmp:1")],
        );
        let ctx = draft_ctx("vision", &["R-VIS-001"], &[], &[], &test_headings);
        assert_eq!(
            codes(&spec_draft(&output, &ctx)),
            vec![("spec_draft.duplicate_question_key", "/new_questions/1/key")]
        );
    }

    #[test]
    fn architecture_with_two_adrs_passes() {
        let output = spec(
            vec![
                traced_doc("architecture", ARCHITECTURE_HEADINGS, "R-ARC-001"),
                traced_adr("tmp:1", "R-ARC-001"),
                traced_adr("tmp:2", "R-ARC-001"),
            ],
            vec![],
        );
        let ctx = draft_ctx("architecture", &["R-ARC-001"], &[], &[], &test_headings);
        assert_eq!(spec_draft(&output, &ctx), vec![]);
    }

    #[test]
    fn contracts_with_form_passes() {
        let output = spec(
            vec![
                traced_contract("contract:billing", "entity", ENTITY_HEADINGS, "R-CON-001"),
                traced_contract("contract:api", "module", MODULE_HEADINGS, "R-CON-001"),
                traced_doc("glossary", &["Terms"], "R-CON-001"),
            ],
            vec![],
        );
        let ctx = draft_ctx("contracts", &["R-CON-001"], &[], &[], &test_headings);
        assert_eq!(spec_draft(&output, &ctx), vec![]);
    }

    #[test]
    fn spec_draft_reports_checks_in_order() {
        let mut first = json!({
            "doc": "vision",
            "title": "Vision",
            "form": "entity",
            "adr_key": "tmp:1",
            "sections": vision_sections("R-VIS-001")
        });
        first["sections"][0] = json!({
            "heading": "Purpose",
            "blocks": [
                block("Old and unknown.", &["R-VIS-003", "NOPE", "?tmp:2"]),
                block("Only a question.", &["?Q-VIS-009"])
            ]
        });
        let output = spec(
            vec![first, traced_doc("vision", VISION_HEADINGS, "R-VIS-001")],
            vec![draft_question("tmp:1"), draft_question("tmp:1")],
        );
        let ctx = draft_ctx(
            "vision",
            &["R-VIS-001"],
            &[("R-VIS-003", "R-VIS-007")],
            &["Q-VIS-009"],
            &test_headings,
        );
        assert_eq!(
            codes(&spec_draft(&output, &ctx)),
            vec![
                ("spec_draft.duplicate_doc", "/documents/1/doc"),
                ("spec_draft.form", "/documents/0/form"),
                ("spec_draft.adr_key", "/documents/0/adr_key"),
                (
                    "spec_draft.unknown_trace",
                    "/documents/0/sections/0/blocks/0/traces/1"
                ),
                (
                    "spec_draft.superseded_trace",
                    "/documents/0/sections/0/blocks/0/traces/0"
                ),
                (
                    "spec_draft.untraced_block",
                    "/documents/0/sections/0/blocks/1/traces"
                ),
                (
                    "spec_draft.tmp_without_question",
                    "/documents/0/sections/0/blocks/0/traces/2"
                ),
                ("spec_draft.duplicate_question_key", "/new_questions/1/key"),
            ]
        );
    }

    #[test]
    fn spec_draft_odd_shapes_do_not_panic() {
        let ctx = draft_ctx("vision", &[], &[], &[], &test_headings);
        assert_eq!(
            codes(&spec_draft(&Value::Null, &ctx)),
            vec![("spec_draft.missing_doc", "/documents")]
        );
        let output = json!({
            "documents": [1, {"doc": "vision", "sections": [1, {"heading": "Purpose", "blocks": [1]}]}],
            "new_questions": [1, {"key": "tmp:1"}, {"key": "tmp:1"}]
        });
        let issues = spec_draft(&output, &ctx);
        assert!(
            codes(&issues).contains(&("spec_draft.duplicate_question_key", "/new_questions/2/key"))
        );
        assert_eq!(
            review_findings(&Value::Null, "gaps"),
            vec![at(
                "review_findings.lens",
                "/lens",
                "Lens \"\" is not the requested lens \"gaps\", so set lens to \"gaps\"."
            )]
        );
    }

    #[test]
    fn review_findings_lens_mismatch() {
        let output = json!({"lens": "gaps", "findings": []});
        assert_eq!(review_findings(&output, "gaps"), vec![]);
        assert_eq!(
            review_findings(&output, "contradiction"),
            vec![at(
                "review_findings.lens",
                "/lens",
                "Lens \"gaps\" is not the requested lens \"contradiction\", so set lens to \"contradiction\"."
            )]
        );
    }
}
