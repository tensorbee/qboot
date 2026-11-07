//! The interview loop's file logic (spec/03 §3, §3b): round files, the question
//! store, coverage, and applying accepted question batches and answer analyses.
//! Pure: every function returns the files to write; the engine writes them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::context::categories;
use crate::formats::round::{Answer, NewQuestion, RoundFile, render};
use crate::formats::stores::{self, Assumption, Category, Coverage, Extra, Question, Requirement};
use crate::formats::views;
use crate::hash::{ASSUMPTIONS, REQUIREMENTS};
use crate::ids::Ids;
use crate::project::{IDS, Project, QUESTIONS};
use crate::snapshot::Layer;

// ── model output shapes (spec/05) ────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchQuestion {
    pub key: String,
    pub category: String,
    pub question: String,
    pub why: String,
    #[serde(default)]
    pub recommendation_reason: String,
    pub proposed_default: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub blocks: Vec<String>,
    pub priority: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contradiction {
    pub between: Vec<String>,
    pub explanation: String,
    pub question: String,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub recommendation_reason: String,
    #[serde(default)]
    pub proposed_default: String,
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageView {
    pub category: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionBatch {
    pub questions: Vec<BatchQuestion>,
    #[serde(default)]
    pub contradictions: Vec<Contradiction>,
    #[serde(default)]
    pub coverage_view: Vec<CoverageView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewRequirement {
    pub key: String,
    pub text: String,
    pub sources: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Superseded {
    pub old: String,
    pub by: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewAssumption {
    pub source: String,
    pub text: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Retired {
    pub id: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryUpdate {
    pub category: String,
    pub status: String,
    #[serde(default)]
    pub evidence: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnswerAnalysis {
    #[serde(default)]
    pub new_requirements: Vec<NewRequirement>,
    #[serde(default)]
    pub superseded: Vec<Superseded>,
    #[serde(default)]
    pub assumptions: Vec<NewAssumption>,
    /// Active assumptions the answers settle or contradict.
    #[serde(default)]
    pub retired: Vec<Retired>,
    #[serde(default)]
    pub category_updates: Vec<CategoryUpdate>,
    #[serde(default)]
    pub contradictions: Vec<Contradiction>,
}

// ── reading ──────────────────────────────────────────────────────────────

/// Extra key in `coverage.toml`: new requirements from the last analysed round
/// (G3 condition 4; an extension of spec/04 §7).
pub const LAST_NEW: &str = "last_round_new_requirements";

/// Extra key on contradiction questions: the IDs the contradiction names.
pub const BETWEEN: &str = "between";

/// Contradictions of the scope that are still open or that the user skipped
/// (an answered one may be raised again if new answers contradict it).
pub fn earlier_contradictions(
    project: &Project,
    scope: &str,
) -> Vec<crate::validators::EarlierContradiction> {
    let skipped = |q: &Question| {
        q.status == "skipped"
            || (q.status == "open"
                && answers(project, scope)
                    .get(&q.id)
                    .is_some_and(|a| a.trim().eq_ignore_ascii_case("skip")))
    };
    project
        .questions
        .items
        .iter()
        .filter(|q| {
            crate::planning::in_scope(&q.layer, &q.story, scope) && q.origin == "contradiction"
        })
        .filter(|q| q.status == "open" || q.status == "skipped")
        .map(|q| crate::validators::EarlierContradiction {
            qid: q.id.clone(),
            between: q
                .extra
                .get(BETWEEN)
                .and_then(toml::Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
            skipped: skipped(q),
        })
        .collect()
}

pub fn dir(scope: &str) -> String {
    crate::planning::scope_story(scope).map_or_else(
        || format!("docs/interview/{scope}"),
        |id| format!("docs/interview/story/{id}"),
    )
}

pub fn round_path(scope: &str, n: u32) -> String {
    format!("{}/round-{n:02}.md", dir(scope))
}

pub fn adhoc_path(scope: &str) -> String {
    format!("{}/adhoc.md", dir(scope))
}

pub fn coverage_path(scope: &str) -> String {
    format!("{}/coverage.toml", dir(scope))
}

pub fn title(scope: &str) -> String {
    let mut c = scope.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

/// Layer code used in IDs (`VIS`, `ARC`, … ; story scope `STY`).
pub fn code(scope: &str) -> &'static str {
    match scope {
        "vision" => Layer::Vision.code(),
        "architecture" => Layer::Architecture.code(),
        "contracts" => Layer::Contracts.code(),
        "backlog" => Layer::Backlog.code(),
        _ => "STY",
    }
}

fn read_round(project: &Project, rel: &str) -> Option<RoundFile> {
    if !project.registered_artifact(rel) {
        return None;
    }
    let text = crate::fsio::read_project_text(&project.root, rel).ok()??;
    RoundFile::parse(rel, &text).ok()
}

/// Numbered rounds that parse, in order.
pub fn rounds(project: &Project, scope: &str) -> Vec<(u32, RoundFile)> {
    let prefix = format!("{}/round-", dir(scope));
    let mut out: Vec<(u32, RoundFile)> = project
        .files
        .iter()
        .filter(|f| f.starts_with(&prefix) && f.ends_with(".md"))
        .filter_map(|f| {
            read_round(project, f)
                .filter(|r| r.layer == scope && r.number > 0 && *f == round_path(scope, r.number))
        })
        .map(|r| (r.number, r))
        .collect();
    out.sort_by_key(|(n, _)| *n);
    out
}

pub fn last_round(project: &Project, scope: &str) -> Option<(u32, RoundFile)> {
    rounds(project, scope).pop()
}

pub fn adhoc(project: &Project, scope: &str) -> Option<RoundFile> {
    read_round(project, &adhoc_path(scope)).filter(|r| r.layer == scope && r.number == 0)
}

/// Whether a parsed question belongs to this exact canonical answer location.
/// An ID retained in history does not authorize an answer read or write.
pub fn owns_question(
    project: &Project,
    scope: &str,
    path: &str,
    round: &RoundFile,
    qid: &str,
) -> bool {
    let mut rows = project.questions.items.iter().filter(|q| q.id == qid);
    let Some(row) = rows.next() else {
        return false;
    };
    rows.next().is_none()
        && crate::planning::in_scope(&row.layer, &row.story, scope)
        && row.answer_ref == format!("{path}#{qid}")
        && round.layer == scope
        && if round.number == 0 {
            path == adhoc_path(scope)
        } else {
            path == round_path(scope, round.number)
        }
        && round.questions.iter().filter(|q| q.id == qid).count() == 1
        && round.answer(qid).is_some()
}

/// Answer content from canonical locations only, never historical ID matches.
pub fn answers(project: &Project, scope: &str) -> BTreeMap<String, String> {
    rounds(project, scope)
        .into_iter()
        .map(|(n, r)| (round_path(scope, n), r))
        .chain(adhoc(project, scope).map(|r| (adhoc_path(scope), r)))
        .flat_map(|(path, r)| {
            r.answers
                .iter()
                .filter(|a| owns_question(project, scope, &path, &r, &a.id))
                .map(|a| (a.id.clone(), a.content.clone()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The exact canonical file holding a question's answer block. No ID fallback.
pub fn file_of(project: &Project, scope: &str, qid: &str) -> Option<(String, RoundFile)> {
    let row = project.questions.items.iter().find(|q| q.id == qid)?;
    let (path, fragment) = row.answer_ref.split_once('#')?;
    if fragment != qid || !path.starts_with(&format!("{}/", dir(scope))) {
        return None;
    }
    let round = read_round(project, path)?;
    owns_question(project, scope, path, &round, qid).then(|| (path.to_string(), round))
}

/// The questions whose answers the next analysis takes: the last round plus
/// ad-hoc questions still open in the store.
pub fn pending(project: &Project, scope: &str) -> Vec<(String, String)> {
    last_round(project, scope)
        .map(|(n, r)| (round_path(scope, n), r, false))
        .into_iter()
        .chain(adhoc(project, scope).map(|r| (adhoc_path(scope), r, true)))
        .flat_map(|(path, r, is_adhoc)| {
            r.questions
                .iter()
                .filter(|q| owns_question(project, scope, &path, &r, &q.id))
                .filter(|q| {
                    !is_adhoc
                        || project
                            .questions
                            .items
                            .iter()
                            .any(|s| s.id == q.id && s.status == "open")
                })
                .map(|q| {
                    (
                        q.id.clone(),
                        r.answer(&q.id)
                            .map(|a| a.content.clone())
                            .unwrap_or_default(),
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

// ── writing ──────────────────────────────────────────────────────────────

/// Files to write, in order: `(relative path, text)`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    pub files: Vec<(String, String)>,
    /// Files to delete (relative paths).
    pub remove: Vec<String>,
}

impl Changes {
    fn put(&mut self, path: impl Into<String>, text: impl Into<String>) {
        self.files.push((path.into(), text.into()));
    }

    fn stores(&mut self, p: &Project, ids: &Ids, scope: &str, coverage: Option<&Coverage>) {
        self.put(REQUIREMENTS, stores::write(&p.requirements));
        self.put("docs/requirements.md", views::requirements(&p.requirements));
        self.put(ASSUMPTIONS, stores::write(&p.assumptions));
        self.put("docs/assumptions.md", views::assumptions(&p.assumptions));
        self.put(QUESTIONS, stores::write(&p.questions));
        self.put("docs/questions.md", views::questions(&p.questions));
        if let Some(c) = coverage {
            self.put(coverage_path(scope), stores::write(c));
            self.put(format!("{}/coverage.md", dir(scope)), views::coverage(c));
        }
        self.put(IDS, ids.write());
    }
}

fn cat_eq(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// `StartLayer`: coverage with every category `unknown` (spec/04 §7).
pub fn start(project: &Project, scope: &str) -> Changes {
    let coverage = Coverage {
        layer: scope.into(),
        round: 0,
        stop_rule_met: false,
        categories: categories(project, scope)
            .into_iter()
            .map(|name| Category {
                name,
                status: "unknown".into(),
                evidence: Vec::new(),
                asked: Vec::new(),
                open_questions: Vec::new(),
                extra: Extra::new(),
            })
            .collect(),
        extra: Extra::new(),
    };
    let mut c = Changes::default();
    c.put(coverage_path(scope), stores::write(&coverage));
    c.put(
        format!("{}/coverage.md", dir(scope)),
        views::coverage(&coverage),
    );
    c
}

pub fn coverage_for<'a>(project: &'a Project, scope: &str) -> Option<&'a Coverage> {
    match crate::planning::scope_story(scope) {
        Some(id) => project.story_coverage.get(id),
        None => Layer::ALL
            .into_iter()
            .find(|l| crate::state::layer_key(*l) == scope)
            .and_then(|l| project.coverage.get(&l)),
    }
}

fn coverage_of(project: &Project, scope: &str) -> Coverage {
    coverage_for(project, scope)
        .cloned()
        .unwrap_or_else(|| Coverage {
            layer: scope.into(),
            round: 0,
            stop_rule_met: false,
            categories: Vec::new(),
            extra: Extra::new(),
        })
}

/// Contradictions become mandatory open questions in `adhoc.md` (spec/03 §3b).
fn add_contradictions(
    p: &mut Project,
    scope: &str,
    round: u32,
    contradictions: &[Contradiction],
    ids: &mut Ids,
    c: &mut Changes,
) -> Vec<String> {
    if contradictions.is_empty() {
        return Vec::new();
    }
    let mut adhoc = adhoc(p, scope);
    let mut new = Vec::new();
    let mut made = Vec::new();
    for k in contradictions {
        let id = ids.next(&format!("Q-{}", code(scope)));
        new.push(NewQuestion {
            id: id.clone(),
            category: "contradictions".into(),
            priority: 1,
            text: k.question.clone(),
            why: format!(
                "{} ({})",
                crate::operator_question::canonical_why(
                    &format!("{} {}", k.explanation, k.why),
                    &k.recommendation_reason
                ),
                k.between.join(", ")
            ),
            default: k.proposed_default.clone(),
            options: k.options.clone(),
            blocks: Vec::new(),
            answer: String::new(),
        });
        p.questions.items.push(Question {
            id: id.clone(),
            layer: crate::planning::scope_parts(scope).0.into(),
            story: crate::planning::scope_parts(scope).1.into(),
            round,
            category: "contradictions".into(),
            priority: 1,
            text: k.question.clone(),
            why: crate::operator_question::canonical_why(
                format!("{} {}", k.explanation, k.why).trim(),
                &k.recommendation_reason,
            ),
            proposed_default: k.proposed_default.clone(),
            options: k.options.clone(),
            blocks: Vec::new(),
            mandatory: true,
            origin: "contradiction".into(),
            status: "open".into(),
            answer_ref: format!("{}#{id}", adhoc_path(scope)),
            // Kept so a repeat of this contradiction can be recognised.
            extra: Extra::from_iter([(
                BETWEEN.to_string(),
                toml::Value::Array(
                    k.between
                        .iter()
                        .map(|b| toml::Value::String(b.clone()))
                        .collect(),
                ),
            )]),
        });
        made.push(id);
    }
    let text = match adhoc.as_mut() {
        Some(r) => {
            let _ = r.append(&new);
            r.write()
        }
        None => render(&title(scope), scope, 0, &crate::engine::now_rfc3339(), &new),
    };
    c.put(adhoc_path(scope), text);
    made
}

/// Apply an accepted question batch: the next round file, the questions, the
/// coverage `asked` lists. Returns the changes and the new question IDs.
pub fn apply_batch(
    project: &Project,
    scope: &str,
    batch: &QuestionBatch,
    created: &str,
) -> (Changes, Vec<String>) {
    let mut p = project.clone();
    let mut ids = p.ids.clone();
    let n = last_round(&p, scope).map_or(1, |(n, _)| n + 1);
    let mut new = Vec::new();
    let mut made = Vec::new();
    let path = round_path(scope, n);
    for q in &batch.questions {
        let id = ids.next(&format!("Q-{}", code(scope)));
        new.push(NewQuestion {
            id: id.clone(),
            category: q.category.trim().to_lowercase(),
            priority: q.priority,
            text: q.question.clone(),
            why: crate::operator_question::canonical_why(&q.why, &q.recommendation_reason),
            default: q.proposed_default.clone(),
            options: q.options.clone(),
            blocks: q.blocks.clone(),
            answer: String::new(),
        });
        p.questions.items.push(Question {
            id: id.clone(),
            layer: crate::planning::scope_parts(scope).0.into(),
            story: crate::planning::scope_parts(scope).1.into(),
            round: n,
            category: q.category.trim().to_lowercase(),
            priority: q.priority,
            text: q.question.clone(),
            why: crate::operator_question::canonical_why(&q.why, &q.recommendation_reason),
            proposed_default: q.proposed_default.clone(),
            options: q.options.clone(),
            blocks: q.blocks.clone(),
            mandatory: false,
            origin: "interview".into(),
            status: "open".into(),
            answer_ref: format!("{path}#{id}"),
            extra: Extra::new(),
        });
        made.push(id);
    }
    let mut c = Changes::default();
    c.put(&path, render(&title(scope), scope, n, created, &new));
    let mut coverage = coverage_of(&p, scope);
    coverage.round = n;
    for (q, id) in batch.questions.iter().zip(&made) {
        if let Some(k) = coverage
            .categories
            .iter_mut()
            .find(|k| cat_eq(&k.name, &q.category))
        {
            k.asked.push(id.clone());
        }
    }
    made.extend(add_contradictions(
        &mut p,
        scope,
        n,
        &batch.contradictions,
        &mut ids,
        &mut c,
    ));
    refresh_open(&p, scope, &mut coverage);
    if batch.questions.is_empty() && batch.contradictions.is_empty() {
        mark_empty_round(&p, scope, &mut coverage);
    }
    c.stores(&p, &ids, scope, Some(&coverage));
    (c, made)
}

fn mark_empty_round(project: &Project, scope: &str, coverage: &mut Coverage) {
    // An accepted empty question batch cannot introduce requirements. There is
    // nothing to send to the analyst, but coverage and mandatory questions still
    // have to pass G3 in full.
    coverage
        .extra
        .insert(LAST_NEW.into(), toml::Value::Integer(0));
    let mut after = project.clone();
    if let Some(id) = crate::planning::scope_story(scope) {
        after.story_coverage.insert(id.into(), coverage.clone());
    } else if let Some(layer) = Layer::ALL
        .into_iter()
        .find(|l| crate::state::layer_key(*l) == scope)
    {
        after.coverage.insert(layer, coverage.clone());
    }
    coverage.stop_rule_met = crate::gates::g3(&after, scope).passed;
}

/// Upgrade an empty round accepted by an older qboot version through the normal
/// Ingest command. No answers or requirements are invented and no model runs.
pub fn complete_empty_round(project: &Project, scope: &str) -> Option<(Changes, RoundSummary)> {
    let (n, round) = last_round(project, scope)?;
    if !round.questions.is_empty()
        || project
            .questions
            .items
            .iter()
            .any(|q| crate::planning::in_scope(&q.layer, &q.story, scope) && q.status == "open")
    {
        return None;
    }
    let mut coverage = coverage_of(project, scope);
    mark_empty_round(project, scope, &mut coverage);
    let mut changes = Changes::default();
    changes.put(coverage_path(scope), stores::write(&coverage));
    changes.put(
        format!("{}/coverage.md", dir(scope)),
        views::coverage(&coverage),
    );
    Some((
        changes,
        RoundSummary {
            round: n,
            ..RoundSummary::default()
        },
    ))
}

/// Each category's `open_questions` from the store.
fn refresh_open(p: &Project, scope: &str, coverage: &mut Coverage) {
    for k in &mut coverage.categories {
        k.open_questions = p
            .questions
            .items
            .iter()
            .filter(|q| {
                crate::planning::in_scope(&q.layer, &q.story, scope)
                    && q.status == "open"
                    && cat_eq(&q.category, &k.name)
            })
            .map(|q| q.id.clone())
            .collect();
    }
}

/// `SetAnswer`: write one answer into its round file (spec/04 §3). Identical to
/// editing the file by hand.
pub fn set_answer(
    project: &Project,
    scope: &str,
    qid: &str,
    answer: &Answer,
) -> Result<Changes, String> {
    let (path, mut round) = file_of(project, scope, qid)
        .ok_or_else(|| format!("{qid} is not a question of the {scope} interview"))?;
    round.set_answer(qid, answer)?;
    let mut c = Changes::default();
    c.put(path, round.write());
    Ok(c)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SummaryItem {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SupersededItem {
    pub old: String,
    pub old_text: String,
    pub by: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CoverageChange {
    pub category: String,
    pub from: String,
    pub to: String,
}

/// The round summary card (spec/09 §5.6).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RoundSummary {
    pub round: u32,
    pub requirements: Vec<SummaryItem>,
    pub superseded: Vec<SupersededItem>,
    pub assumptions: Vec<SummaryItem>,
    /// Assumptions retired by these answers.
    pub retired: Vec<SummaryItem>,
    pub coverage: Vec<CoverageChange>,
    /// New mandatory questions raised by contradictions.
    pub contradictions: Vec<SummaryItem>,
}

fn status_for(answer: &str) -> &'static str {
    match Answer::parse(answer, &[]) {
        Ok(Answer::Default) => "defaulted",
        Ok(Answer::Skip) => "skipped",
        _ => "answered",
    }
}

/// Apply an accepted answer analysis (spec/03 §3 step 3).
pub fn apply_analysis(
    project: &Project,
    scope: &str,
    a: &AnswerAnalysis,
    created: &str,
) -> (Changes, RoundSummary) {
    let mut p = project.clone();
    let mut ids = p.ids.clone();
    let round = last_round(&p, scope).map_or(0, |(n, _)| n);
    let mut summary = RoundSummary {
        round,
        requirements: Vec::new(),
        superseded: Vec::new(),
        assumptions: Vec::new(),
        retired: Vec::new(),
        coverage: Vec::new(),
        contradictions: Vec::new(),
    };
    // tmp key → real ID, for evidence and `superseded.by`.
    let mut keys: BTreeMap<String, String> = BTreeMap::new();
    for r in &a.new_requirements {
        let id = ids.next(&format!("R-{}", code(scope)));
        keys.insert(r.key.clone(), id.clone());
        p.requirements.items.push(Requirement {
            id: id.clone(),
            layer: crate::planning::scope_parts(scope).0.into(),
            story: crate::planning::scope_parts(scope).1.into(),
            text: r.text.clone(),
            sources: r.sources.clone(),
            status: "active".into(),
            superseded_by: String::new(),
            created: created.into(),
            extra: Extra::new(),
        });
        summary.requirements.push(SummaryItem {
            id,
            text: r.text.clone(),
        });
    }
    for s in &a.superseded {
        let by = keys.get(&s.by).cloned().unwrap_or_else(|| s.by.clone());
        if let Some(old) = p.requirements.items.iter_mut().find(|r| {
            r.id == s.old
                && r.status == "active"
                && crate::planning::in_scope(&r.layer, &r.story, scope)
        }) {
            old.status = "superseded".into();
            old.superseded_by = by.clone();
            summary.superseded.push(SupersededItem {
                old: old.id.clone(),
                old_text: old.text.clone(),
                by,
            });
        }
    }
    for x in &a.assumptions {
        let id = ids.next(&format!("A-{}", code(scope)));
        p.assumptions.items.push(Assumption {
            id: id.clone(),
            layer: crate::planning::scope_parts(scope).0.into(),
            story: crate::planning::scope_parts(scope).1.into(),
            text: x.text.clone(),
            source: x.source.clone(),
            kind: if x.kind == "skipped" {
                "skipped".into()
            } else {
                "default".into()
            },
            status: "active".into(),
            extra: Extra::new(),
        });
        summary.assumptions.push(SummaryItem {
            id,
            text: x.text.clone(),
        });
    }
    for r in &a.retired {
        if let Some(x) = p.assumptions.items.iter_mut().find(|x| {
            x.id == r.id
                && x.status == "active"
                && crate::planning::in_scope(&x.layer, &x.story, scope)
        }) {
            x.status = "retired".into();
            x.extra.insert(
                "retired_reason".into(),
                toml::Value::String(r.reason.trim().to_string()),
            );
            summary.retired.push(SummaryItem {
                id: x.id.clone(),
                text: x.text.clone(),
            });
        }
    }
    // Answered questions leave the open list.
    for (qid, content) in pending(&p, scope) {
        if content.trim().is_empty() {
            continue;
        }
        if let Some(q) = p.questions.items.iter_mut().find(|q| q.id == qid) {
            q.status = status_for(&content).into();
        }
    }
    let mut c = Changes::default();
    let made = add_contradictions(&mut p, scope, round, &a.contradictions, &mut ids, &mut c);
    for id in made {
        let text = p
            .questions
            .items
            .iter()
            .find(|q| q.id == id)
            .map(|q| q.text.clone())
            .unwrap_or_default();
        summary.contradictions.push(SummaryItem { id, text });
    }
    let mut coverage = coverage_of(&p, scope);
    for u in &a.category_updates {
        if let Some(k) = coverage
            .categories
            .iter_mut()
            .find(|k| cat_eq(&k.name, &u.category))
        {
            let evidence: Vec<String> = u
                .evidence
                .iter()
                .map(|e| keys.get(e).cloned().unwrap_or_else(|| e.clone()))
                .collect();
            if k.status != u.status {
                summary.coverage.push(CoverageChange {
                    category: k.name.clone(),
                    from: k.status.clone(),
                    to: u.status.clone(),
                });
            }
            k.status = u.status.clone();
            for e in evidence {
                if !k.evidence.contains(&e) {
                    k.evidence.push(e);
                }
            }
        }
    }
    // Assumptions are evidence for the categories their questions belong to.
    for x in &summary.assumptions {
        let source = p
            .assumptions
            .items
            .iter()
            .find(|s| s.id == x.id)
            .map(|s| s.source.clone())
            .unwrap_or_default();
        let category = p
            .questions
            .items
            .iter()
            .find(|q| q.id == source)
            .map(|q| q.category.clone());
        if let Some(cat) = category
            && let Some(k) = coverage
                .categories
                .iter_mut()
                .find(|k| cat_eq(&k.name, &cat))
            && !k.evidence.contains(&x.id)
        {
            k.evidence.push(x.id.clone());
        }
    }
    coverage.extra.insert(
        LAST_NEW.into(),
        toml::Value::Integer(i64::try_from(a.new_requirements.len()).unwrap_or(0)),
    );
    refresh_open(&p, scope, &mut coverage);
    let mut after = p.clone();
    if let Some(layer) = Layer::ALL
        .into_iter()
        .find(|l| crate::state::layer_key(*l) == scope)
    {
        after.coverage.insert(layer, coverage.clone());
    } else if let Some(id) = crate::planning::scope_story(scope) {
        after
            .story_coverage
            .insert(id.to_string(), coverage.clone());
    }
    coverage.stop_rule_met = crate::gates::g3(&after, scope).passed;
    c.stores(&p, &ids, scope, Some(&coverage));
    (c, summary)
}

/// `AnswerCategory` at the round cap (spec/06 G3): a direct answer for a
/// category, recorded as an answered ad-hoc question and ingested like any answer.
pub fn answer_category(
    project: &Project,
    scope: &str,
    category: &str,
    text: &str,
) -> (Changes, String) {
    let mut p = project.clone();
    let mut ids = p.ids.clone();
    let round = last_round(&p, scope).map_or(0, |(n, _)| n);
    let id = ids.next(&format!("Q-{}", code(scope)));
    let q = NewQuestion {
        id: id.clone(),
        category: category.into(),
        priority: 1,
        text: format!("What should the design say about {category}?"),
        why: "Answered directly at the round cap.".into(),
        default: String::new(),
        options: Vec::new(),
        blocks: Vec::new(),
        answer: text.trim().into(),
    };
    p.questions.items.push(Question {
        id: id.clone(),
        layer: crate::planning::scope_parts(scope).0.into(),
        story: crate::planning::scope_parts(scope).1.into(),
        round,
        category: category.into(),
        priority: 1,
        text: q.text.clone(),
        why: q.why.clone(),
        proposed_default: String::new(),
        options: Vec::new(),
        blocks: Vec::new(),
        mandatory: false,
        origin: "interview".into(),
        status: "open".into(),
        answer_ref: format!("{}#{id}", adhoc_path(scope)),
        extra: Extra::new(),
    });
    let mut c = Changes::default();
    let text = match adhoc(&p, scope) {
        Some(mut r) => {
            let _ = r.append(std::slice::from_ref(&q));
            r.write()
        }
        None => render(&title(scope), scope, 0, &crate::engine::now_rfc3339(), &[q]),
    };
    c.put(adhoc_path(scope), text);
    let mut coverage = coverage_of(&p, scope);
    refresh_open(&p, scope, &mut coverage);
    c.stores(&p, &ids, scope, Some(&coverage));
    (c, id)
}

// ── the interview screen's view (spec/09 §5.6) ───────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum AnswerKind {
    Unanswered,
    Default,
    Skip,
    Option,
    Free,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct QuestionCard {
    pub id: String,
    /// The displayed semantics; this alone grants no canonical write authority.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub question_fingerprint: Option<String>,
    pub category: String,
    pub priority: u32,
    pub text: String,
    pub why: String,
    pub proposed_default: String,
    pub options: Vec<String>,
    pub blocks: Vec<String>,
    pub mandatory: bool,
    /// `interview`, `contradiction`, …
    pub origin: String,
    pub answer_kind: AnswerKind,
    /// The answer block's text (`default`, `skip`, `option: …`, free text).
    pub answer: String,
    /// When the answer block does not follow the grammar (spec/04 §3).
    pub answer_problem: Option<String>,
    /// The file the answer lives in.
    pub file: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CategoryView {
    pub name: String,
    /// `unknown` | `assumed` | `confirmed`.
    pub status: String,
    pub evidence: Vec<String>,
    pub asked: Vec<String>,
    pub open_questions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InterviewView {
    pub scope: String,
    /// The last round's number (0 before the first round).
    pub round: u32,
    pub max_rounds: u32,
    pub batch_size: u32,
    /// The last round and the open ad-hoc questions, in file order.
    pub questions: Vec<QuestionCard>,
    /// Every question above has an answer.
    pub all_answered: bool,
    /// The last round's answers were analysed (its questions are no longer open).
    pub ingested: bool,
    pub coverage: Vec<CategoryView>,
    /// G3 passes now.
    pub stop_rule_met: bool,
    /// Why G3 fails, one line each.
    pub stop_rule_problems: Vec<String>,
    pub cap_reached: bool,
    /// The review panel of the last analysis (spec/09 §5.13).
    pub analysis_review: Option<crate::review::ReviewPanel>,
}

fn answer_kind(a: &Answer) -> AnswerKind {
    match a {
        Answer::Unanswered => AnswerKind::Unanswered,
        Answer::Default => AnswerKind::Default,
        Answer::Skip => AnswerKind::Skip,
        Answer::Option(_) => AnswerKind::Option,
        Answer::Free(_) => AnswerKind::Free,
    }
}

/// How each pending answer was given, for the answer-analysis validator.
pub fn pending_kinds(project: &Project, scope: &str) -> Vec<(String, AnswerKind)> {
    pending(project, scope)
        .into_iter()
        .map(|(id, content)| {
            let options = project
                .questions
                .items
                .iter()
                .find(|q| q.id == id)
                .map(|q| q.options.clone())
                .unwrap_or_default();
            let kind =
                Answer::parse(&content, &options).map_or(AnswerKind::Free, |a| answer_kind(&a));
            (id, kind)
        })
        .collect()
}

pub fn view(project: &Project, scope: &str) -> InterviewView {
    let max_rounds = project.config_u32("interview", "max_rounds", 6);
    let batch_size = project.config_u32("interview", "batch_size", 6);
    let last = last_round(project, scope);
    let round = last.as_ref().map_or(0, |(n, _)| *n);
    let mut files: Vec<(String, RoundFile, bool)> = Vec::new();
    if let Some((n, r)) = last {
        files.push((round_path(scope, n), r, false));
    }
    if let Some(r) = adhoc(project, scope) {
        files.push((adhoc_path(scope), r, true));
    }
    let mut questions = Vec::new();
    let mut ingested = true;
    for (path, r, is_adhoc) in &files {
        for q in &r.questions {
            let Some(s) = project.questions.items.iter().find(|s| s.id == q.id) else {
                continue;
            };
            // IDs alone do not establish membership in the displayed source.
            // Preserve old rows, but pair only their exact canonical answer ref.
            if !owns_question(project, scope, path, r, &q.id) {
                continue;
            }
            let open = s.status == "open";
            if *is_adhoc && !open {
                continue;
            }
            if !is_adhoc && open {
                ingested = false;
            }
            let content = r
                .answer(&q.id)
                .map(|a| a.content.trim().to_string())
                .unwrap_or_default();
            let (kind, problem) = match Answer::parse(&content, &s.options) {
                Ok(a) => (answer_kind(&a), None),
                Err(e) => (AnswerKind::Free, Some(e)),
            };
            questions.push(QuestionCard {
                id: s.id.clone(),
                question_fingerprint: crate::knowledge::input::question_context_from_row(s, scope)
                    .and_then(|context| context.fingerprint().ok()),
                category: s.category.clone(),
                priority: s.priority,
                text: s.text.clone(),
                why: s.why.clone(),
                proposed_default: s.proposed_default.clone(),
                options: s.options.clone(),
                blocks: s.blocks.clone(),
                mandatory: s.mandatory,
                origin: s.origin.clone(),
                answer_kind: kind,
                answer: content,
                answer_problem: problem,
                file: path.clone(),
            });
        }
    }
    if round == 0 {
        ingested = false;
    }
    let coverage = coverage_of(project, scope);
    let g3 = crate::gates::g3(project, scope);
    // The latest analysis record of this scope's rounds.
    let analysis_review = (1..=round)
        .rev()
        .map(|n| format!("{}#analysis", round_path(scope, n)))
        .find_map(|key| crate::review::panel(project, &key));
    InterviewView {
        analysis_review,
        scope: scope.into(),
        round,
        max_rounds,
        batch_size,
        all_answered: !questions.is_empty()
            && questions
                .iter()
                .all(|q| q.answer_kind != AnswerKind::Unanswered && q.answer_problem.is_none()),
        questions,
        ingested,
        coverage: coverage
            .categories
            .iter()
            .map(|k| CategoryView {
                name: k.name.clone(),
                status: k.status.clone(),
                evidence: k.evidence.clone(),
                asked: k.asked.clone(),
                open_questions: k.open_questions.clone(),
            })
            .collect(),
        stop_rule_met: g3.passed,
        stop_rule_problems: g3.items.iter().map(|p| p.message.clone()).collect(),
        cap_reached: round >= max_rounds,
    }
}
