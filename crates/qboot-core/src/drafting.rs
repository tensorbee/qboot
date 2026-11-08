//! Layer documents from the spec writer (spec/03 §5 `Draft`, spec/04 §9):
//! where they go, applying an accepted draft, the per-layer G5 and G6, and the
//! document view (spec/09 §5.8).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::blocks::DocBlock;
use crate::docs::{self, DraftDoc, IdIndex, SpecDraft};
use crate::evidence::normalise;
use crate::formats::doc::{DocFile, DocKind};
use crate::gates::{GateItem, GateReport, GateSeverity, Location};
use crate::interview::Changes;
use crate::project::Project;
use crate::review::{FindingRecord, ReviewPanel};
use crate::snapshot::Layer;
use crate::state::layer_key;

/// Earlier versions of layer documents, for "changed since last draft".
pub const HISTORY_DIR: &str = ".qboot/docs";

/// The file a logical document is written to.
pub fn doc_path(doc: &DraftDoc, adr_id: Option<&str>) -> String {
    match doc.doc.as_str() {
        "vision" => "docs/vision.md".into(),
        "architecture" => "docs/architecture.md".into(),
        "glossary" => "docs/glossary.md".into(),
        "adr" => format!(
            "docs/adr/{}-{}.md",
            adr_id.unwrap_or("ADR-0000"),
            slug(&doc.title)
        ),
        other => match other.strip_prefix("contract:") {
            Some(name) => format!("docs/contracts/{name}.md"),
            None => format!("docs/{other}.md"),
        },
    }
}

/// A title without a leading `ADR-NNNN:` (the number is added when written).
fn bare_title(title: &str) -> &str {
    let t = title.trim();
    match t.get(..8) {
        Some(id) if crate::formats::trace::is_id(id) && id.starts_with("ADR-") => {
            t[8..].trim_start_matches([':', ' ', '—', '-']).trim()
        }
        _ => t,
    }
}

pub(crate) fn slug(title: &str) -> String {
    let s: String = bare_title(title)
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    s.split('-')
        .filter(|p| !p.is_empty())
        .take(6)
        .collect::<Vec<_>>()
        .join("-")
}

/// The logical document of a file, and its contract form.
pub fn doc_of(path: &str, text: &str) -> Option<(String, Option<String>)> {
    let form = DocFile::parse(path, text, DocKind::Layer)
        .ok()
        .and_then(|d| d.attr("form").map(str::to_string));
    let doc = match path {
        "docs/vision.md" => "vision".to_string(),
        "docs/architecture.md" => "architecture".to_string(),
        "docs/glossary.md" => "glossary".to_string(),
        p if p.starts_with("docs/adr/") => "adr".to_string(),
        p => format!(
            "contract:{}",
            p.strip_prefix("docs/contracts/")?.strip_suffix(".md")?
        ),
    };
    Some((doc, form))
}

pub fn history_path(path: &str, version: u32) -> String {
    let stem = path.trim_start_matches("docs/").trim_end_matches(".md");
    format!("{HISTORY_DIR}/{stem}.v{version}.md")
}

/// The `version=` of a document's marker.
pub fn version_of(text: &str) -> Option<u32> {
    DocFile::parse("doc", text, DocKind::Layer)
        .ok()?
        .attr("version")?
        .parse()
        .ok()
}

fn read(project: &Project, rel: &str) -> Option<String> {
    std::fs::read_to_string(project.root.join(rel)).ok()
}

/// What trace tags may cite (spec/06 G5): active requirements and
/// assumptions; superseded requirements with their replacement.
pub fn id_index(project: &Project) -> IdIndex {
    let mut ix = IdIndex::default();
    for r in &project.requirements.items {
        match r.status.as_str() {
            "active" => {
                ix.active.insert(r.id.clone());
            }
            "superseded" => {
                ix.superseded.insert(r.id.clone(), r.superseded_by.clone());
            }
            _ => {}
        }
    }
    for a in &project.assumptions.items {
        if a.status == "active" {
            ix.active.insert(a.id.clone());
        }
    }
    ix.active.extend(project.adr_ids());
    ix
}

/// Write an accepted draft: open questions for its `?tmp:N` tags, each
/// document rendered with the next version, the previous version kept.
/// Returns the changes, the documents written and the new questions.
pub fn apply(
    project: &Project,
    layer: Layer,
    draft: &SpecDraft,
    created: &str,
) -> (Changes, Vec<String>, Vec<String>) {
    apply_with_review_questions(project, layer, draft, &[], created)
}

pub(crate) fn apply_with_review_questions(
    project: &Project,
    layer: Layer,
    draft: &SpecDraft,
    review_questions: &[(
        crate::playback::DiagramNewQuestion,
        crate::formats::stores::Extra,
    )],
    created: &str,
) -> (Changes, Vec<String>, Vec<String>) {
    let scope = layer_key(layer);
    let mut p = project.clone();
    let mut ids = p.ids.clone();
    let mut c = Changes::default();
    let mut builder = crate::playback::QuestionBuilder::new(&mut p, &mut ids, scope);
    let (mut keys, questions) = builder.add(&draft.new_questions, "review", |_| {
        let mut extra = crate::formats::stores::Extra::new();
        extra.insert("producer".into(), "spec-writer".into());
        extra
    });
    let review_prompts: Vec<_> = review_questions.iter().map(|(q, _)| q.clone()).collect();
    builder.add(&review_prompts, "review", |index| {
        review_questions[index].1.clone()
    });
    builder.finish(created, &mut c);
    let mut written = Vec::new();
    let mut adrs = false;
    // ADR numbers: an ADR redrafted under the same title keeps its number
    // (IDs are never reused, spec/03 §4); a new one gets the next number.
    let mut adr_ids: BTreeMap<String, String> = BTreeMap::new();
    for d in draft.documents.iter().filter(|d| d.doc == "adr") {
        let slug = slug(&d.title);
        let existing = project.files.iter().find_map(|f| {
            let name = f.strip_prefix("docs/adr/")?.strip_suffix(".md")?;
            (name.get(9..) == Some(slug.as_str())).then(|| name[..8].to_string())
        });
        let id = existing.unwrap_or_else(|| ids.next("ADR"));
        adrs = true;
        if let Some(key) = &d.adr_key {
            keys.insert(key.clone(), id.clone());
        }
        adr_ids.insert(d.title.clone(), id);
    }
    for d in &draft.documents {
        let mut d = d.clone();
        for s in &mut d.sections {
            for b in &mut s.blocks {
                for t in &mut b.traces {
                    if let Some(real) = keys.get(t.as_str()) {
                        *t = real.clone();
                    }
                }
            }
        }
        let adr = adr_ids.get(&d.title).cloned();
        if let Some(id) = &adr {
            d.title = format!("{id}: {}", bare_title(&d.title));
        }
        let path = doc_path(&d, adr.as_deref());
        let old = read(project, &path);
        let version = old.as_deref().and_then(version_of).map_or(1, |v| v + 1);
        if let Some(old) = old {
            c.files
                .push((history_path(&path, version.saturating_sub(1).max(1)), old));
        }
        c.files
            .push((path.clone(), docs::render(scope, &d, version)));
        written.push(path);
    }
    if adrs {
        c.files.retain(|(path, _)| path != crate::project::IDS);
        c.files.push((crate::project::IDS.into(), ids.write()));
    }
    (c, written, questions)
}

/// Statements under `##` headings: paragraphs, list items, table body rows.
fn statements(blocks: &[DocBlock]) -> usize {
    let mut under = false;
    let mut n = 0;
    for b in blocks {
        match b {
            DocBlock::Heading { level, .. } => under = *level >= 2,
            DocBlock::Paragraph { .. } | DocBlock::ListItem { .. } if under => n += 1,
            DocBlock::Table { rows, .. } if under => n += rows.len().saturating_sub(1),
            _ => {}
        }
    }
    n
}

fn issue_items(path: &str, issues: Vec<docs::DocIssue>) -> Vec<GateItem> {
    issues
        .into_iter()
        .map(|i| GateItem {
            severity: if i.warning {
                GateSeverity::Warning
            } else {
                GateSeverity::Error
            },
            message: format!("{path}:{}: {}", i.line, i.message),
            location: Some(Location {
                path: path.to_string(),
                line: Some(i.line),
            }),
        })
        .collect()
}

/// The layer's documents that exist, with their text.
fn documents(project: &Project, layer: Layer) -> Vec<(String, String)> {
    crate::gates::layer_documents(project, layer)
        .into_iter()
        .filter_map(|p| read(project, &p).map(|t| (p, t)))
        .collect()
}

fn missing_main(project: &Project, layer: Layer) -> Option<GateItem> {
    if layer == Layer::Contracts {
        let none = !crate::gates::layer_documents(project, layer)
            .iter()
            .any(|d| d.starts_with("docs/contracts/"));
        return none.then(|| GateItem {
            severity: GateSeverity::Error,
            message: "docs/contracts has no contract documents yet; draft the documents first"
                .into(),
            location: None,
        });
    }
    let main = crate::gates::main_document(layer)?;
    (!project.root.join(main).is_file()).then(|| GateItem {
        severity: GateSeverity::Error,
        message: format!("{main} does not exist yet; draft the documents first"),
        location: None,
    })
}

/// G5 for a layer (spec/06): every statement of its documents traced to an
/// active ID, and every diagram tag resolves.
pub fn g5(project: &Project, layer: Layer) -> GateReport {
    if layer == Layer::Backlog {
        return crate::planning::gates::traceability(project);
    }
    let ix = id_index(project);
    let mut items: Vec<GateItem> = missing_main(project, layer).into_iter().collect();
    let mut count = 0;
    for (path, text) in documents(project, layer) {
        count += statements(&crate::blocks::parse(&text));
        items.extend(issue_items(&path, docs::g5(&text, &ix, &[])));
    }
    for e in crate::playback::diagrams(project, layer) {
        for tag in crate::playback::tags_of(&e.diagram) {
            if tag.starts_with('?') || ix.active.contains(tag) {
                continue;
            }
            let path = crate::playback::ir_path(layer, &e.diagram.name);
            let message = match ix.superseded.get(tag) {
                Some(by) if !by.is_empty() => {
                    format!("{path}: cites superseded {tag} (now {by})")
                }
                Some(_) => format!("{path}: cites superseded {tag}"),
                None => format!("{path}: cites unknown {tag}"),
            };
            items.push(GateItem {
                severity: GateSeverity::Error,
                message,
                location: Some(Location { path, line: None }),
            });
        }
    }
    crate::gates::report(
        "G5",
        "Traceability",
        &format!("{count} statement{}", if count == 1 { "" } else { "s" }),
        items,
    )
}

/// G6 for a layer (spec/06): every document follows its template.
pub fn g6(project: &Project, layer: Layer) -> GateReport {
    if layer == Layer::Backlog {
        return crate::planning::gates::templates(project);
    }
    let mut items: Vec<GateItem> = missing_main(project, layer).into_iter().collect();
    let docs_ = documents(project, layer);
    for (path, text) in &docs_ {
        let Some((doc, form)) = doc_of(path, text) else {
            continue;
        };
        match docs::template(&doc, form.as_deref()) {
            Some(t) => items.extend(issue_items(path, docs::g6(text, &t))),
            None => items.push(GateItem {
                severity: GateSeverity::Error,
                message: format!("{path}: no template for this document"),
                location: Some(Location {
                    path: path.clone(),
                    line: None,
                }),
            }),
        }
    }
    let n = docs_.len();
    crate::gates::report(
        "G6",
        "Template completeness",
        &format!("{n} document{}", if n == 1 { "" } else { "s" }),
        items,
    )
}

/// `Required headings` placeholder for the spec writer.
pub fn required_headings(layer: Layer) -> String {
    let line = |doc: &str, form: Option<&str>| {
        docs::template(doc, form).map(|t| format!("{doc}: {}", t.required.join(", ")))
    };
    let parts: Vec<String> = match layer {
        Layer::Vision => vec![line("vision", None)],
        Layer::Architecture => vec![line("architecture", None), line("adr", None)],
        // Each contract names its form; the headings follow from it (G6).
        Layer::Contracts => {
            let form = |f: &str| {
                docs::template("contract:x", Some(f)).map(|t| {
                    format!(
                        "contract:<name> with form \"{f}\": {}",
                        t.required.join(", ")
                    )
                })
            };
            vec![
                form("entity"),
                form("module"),
                line("glossary", None).map(|l| format!("{l} (no form)")),
            ]
        }
        Layer::Backlog => Vec::new(),
    }
    .into_iter()
    .flatten()
    .collect();
    parts.join("; ")
}

// ── the document view (spec/09 §5.8) ─────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum MarkKind {
    /// A statement G5 fails.
    Untraced,
    /// A verified review finding.
    Finding,
    /// Changed since the last draft.
    Changed,
}

/// One gutter mark, at the line of the block it belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GutterMark {
    pub line: u32,
    pub kind: MarkKind,
    pub severity: Option<crate::review::Severity>,
    pub message: String,
    /// The finding's index in the review panel, for `Finding` marks.
    pub finding: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DocumentView {
    pub path: String,
    pub layer: Layer,
    pub version: u32,
    pub blocks: Vec<DocBlock>,
    pub marks: Vec<GutterMark>,
    /// Lines of each finding of the review panel (`None` = not located).
    pub finding_lines: Vec<Option<u32>>,
    pub review: Option<ReviewPanel>,
    /// The version "changed" marks compare against.
    pub previous_version: Option<u32>,
    /// Trace tag → its text, for the inspector.
    pub tag_text: std::collections::BTreeMap<String, String>,
}

fn block_line(b: &DocBlock) -> Option<u32> {
    match b {
        DocBlock::Heading { line, .. }
        | DocBlock::Paragraph { line, .. }
        | DocBlock::ListItem { line, .. }
        | DocBlock::Code { line, .. }
        | DocBlock::Quote { line, .. }
        | DocBlock::Table { line, .. }
        | DocBlock::Marker { line, .. }
        | DocBlock::Rule { line } => Some(*line),
    }
}

fn block_text(b: &DocBlock) -> String {
    use crate::blocks::Inline;
    let inl = |v: &[Inline]| {
        v.iter()
            .map(|i| match i {
                Inline::Text { text }
                | Inline::Strong { text }
                | Inline::Emphasis { text }
                | Inline::Code { text }
                | Inline::Link { text, .. } => text.clone(),
                Inline::Trace { ids } => format!("[{}]", ids.join(", ")),
            })
            .collect::<String>()
    };
    match b {
        DocBlock::Heading { inlines, .. }
        | DocBlock::Paragraph { inlines, .. }
        | DocBlock::ListItem { inlines, .. }
        | DocBlock::Quote { inlines, .. } => inl(inlines),
        DocBlock::Code { text, .. } | DocBlock::Marker { text, .. } => text.clone(),
        DocBlock::Table { rows, .. } => rows
            .iter()
            .map(|r| r.join(" | "))
            .collect::<Vec<_>>()
            .join("\n"),
        DocBlock::Rule { .. } => String::new(),
    }
}

/// The line of the block that contains `excerpt` (whitespace-normalised).
fn locate(blocks: &[DocBlock], text: &str, excerpt: &str) -> Option<u32> {
    let want = normalise(excerpt);
    if want.is_empty() {
        return None;
    }
    if let Some(b) = blocks
        .iter()
        .find(|b| normalise(&block_text(b)).contains(&want))
    {
        return block_line(b);
    }
    // Spanning blocks or markup: the source line where the excerpt starts.
    let flat = normalise(text);
    let at = flat.find(&want)?;
    let words_before = flat[..at].split(' ').count().saturating_sub(1);
    let mut seen = 0;
    for (i, line) in text.lines().enumerate() {
        seen += line.split_whitespace().count();
        if seen > words_before {
            return u32::try_from(i + 1).ok();
        }
    }
    None
}

/// One layer document for the viewer: blocks, gutter marks and its review.
pub fn document_view(project: &Project, path: &str) -> Option<DocumentView> {
    let text = read(project, path)?;
    let layer = Layer::ALL.into_iter().find(|&l| {
        crate::gates::layer_documents(project, l)
            .iter()
            .any(|d| d == path)
    })?;
    let blocks = crate::blocks::parse(&text);
    let version = version_of(&text).unwrap_or(1);
    let mut marks: Vec<GutterMark> = docs::g5(&text, &id_index(project), &[])
        .into_iter()
        .map(|i| GutterMark {
            line: i.line,
            kind: MarkKind::Untraced,
            severity: None,
            message: i.message,
            finding: None,
        })
        .collect();
    let review = crate::review::panel(project, path);
    let findings: &[FindingRecord] = review.as_ref().map_or(&[], |r| &r.findings);
    let finding_lines: Vec<Option<u32>> = findings
        .iter()
        .map(|f| {
            f.excerpt
                .as_deref()
                .filter(|_| f.verified())
                .and_then(|x| locate(&blocks, &text, x))
        })
        .collect();
    for (i, (f, line)) in findings.iter().zip(&finding_lines).enumerate() {
        if let Some(line) = line {
            marks.push(GutterMark {
                line: *line,
                kind: MarkKind::Finding,
                severity: Some(f.severity),
                message: f.claim.clone(),
                finding: u32::try_from(i).ok(),
            });
        }
    }
    // Changed since the last draft: blocks whose text the previous version lacks.
    let previous_version = (1..version)
        .rev()
        .find(|v| project.root.join(history_path(path, *v)).is_file());
    if let Some(prev) = previous_version.and_then(|v| read(project, &history_path(path, v))) {
        let old: std::collections::BTreeSet<String> = crate::blocks::parse(&prev)
            .iter()
            .map(|b| normalise(&block_text(b)))
            .collect();
        for b in &blocks {
            if matches!(b, DocBlock::Marker { .. } | DocBlock::Rule { .. }) {
                continue;
            }
            if !old.contains(&normalise(&block_text(b)))
                && let Some(line) = block_line(b)
            {
                marks.push(GutterMark {
                    line,
                    kind: MarkKind::Changed,
                    severity: None,
                    message: "changed since the last draft".into(),
                    finding: None,
                });
            }
        }
    }
    marks.sort_by_key(|m| (m.line, m.kind as u8));
    let tag_text = crate::playback::tag_text(project);
    Some(DocumentView {
        path: path.to_string(),
        layer,
        version,
        blocks,
        marks,
        finding_lines,
        review,
        previous_version,
        tag_text,
    })
}

/// A layer document in the sidebar of the document review screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DocInfo {
    pub path: String,
    pub version: u32,
    pub review: Option<crate::review::ReviewStatus>,
}

/// The layer in drafting or review (spec/09 §5.8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DraftingView {
    pub layer: Layer,
    pub documents: Vec<DocInfo>,
    /// G5 and G6 as the files stand (re-run on every reload).
    pub gates: Vec<GateReport>,
    /// The review record key of the layer's drafts (`docs/vision.md`, `docs/contracts`).
    pub key: String,
    /// The review panel of the layer's latest draft.
    pub review: Option<ReviewPanel>,
    /// Open questions of the layer: approval needs none (G4).
    pub open_questions: Vec<String>,
}

pub fn view(project: &Project, layer: Layer) -> DraftingView {
    let documents = crate::gates::layer_documents(project, layer)
        .into_iter()
        .map(|path| DocInfo {
            version: read(project, &path)
                .as_deref()
                .and_then(version_of)
                .unwrap_or(1),
            review: project.state.review.get(&path).map(|r| r.status),
            path,
        })
        .collect();
    DraftingView {
        layer,
        documents,
        gates: vec![g5(project, layer), g6(project, layer)],
        key: crate::gates::draft_key(layer)
            .unwrap_or_default()
            .to_string(),
        review: crate::gates::draft_key(layer).and_then(|m| crate::review::panel(project, m)),
        open_questions: project
            .questions
            .items
            .iter()
            .filter(|q| q.layer == layer_key(layer) && q.status == "open")
            .map(|q| q.id.clone())
            .collect(),
    }
}

/// D6 (spec/14, warn-only in v1): do the contracts' Rust signatures compile
/// against stub types? A report that always passes; problems are warnings.
/// `None` when the project has no Rust or the layer is not contracts.
pub fn d6(project: &Project, layer: Layer) -> Option<GateReport> {
    if layer != Layer::Contracts {
        return None;
    }
    let rust = project
        .intake
        .get("languages")
        .and_then(|v| v.as_array())
        .is_some_and(|l| l.iter().any(|x| x.as_str() == Some("rust")));
    if !rust {
        return None;
    }
    let docs: Vec<(String, String)> = documents(project, layer)
        .into_iter()
        .filter(|(p, _)| p.starts_with("docs/contracts/"))
        .collect();
    let dir = project.root.join(".qboot/review/work/contracts-check");
    let timeout = std::time::Duration::from_secs(project.checks_timeout_s());
    let cancel = tokio_util::sync::CancellationToken::new();
    let run = || crate::contracts_check::check(&dir, &docs, timeout, &cancel);
    // Blocking: cargo runs here; keep async callers' workers free.
    let check = match tokio::runtime::Handle::try_current() {
        Ok(h) if h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => {
            tokio::task::block_in_place(run)
        }
        _ => run(),
    };
    let items = check
        .problems
        .iter()
        .map(|p| GateItem {
            severity: GateSeverity::Warning,
            message: format!("{}:{}: {}", p.doc, p.line, p.message),
            location: Some(Location {
                path: p.doc.clone(),
                line: Some(p.line),
            }),
        })
        .collect();
    let mut report =
        crate::gates::report("D6", "Contracts compile (warn-only)", &check.summary, items);
    report.summary = check.summary;
    Some(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_headings_name_their_form() {
        assert_eq!(
            required_headings(Layer::Contracts),
            "contract:<name> with form \"entity\": Fields, Owner, Invariants, Lifecycle, Errors; \
             contract:<name> with form \"module\": Signatures, Errors, Preconditions, Postconditions; \
             glossary: Terms (no form)"
        );
    }

    #[test]
    fn adr_slugs_ignore_the_number_prefix() {
        assert_eq!(slug("Use SQLite for progress"), "use-sqlite-for-progress");
        assert_eq!(
            slug("ADR-0003: Use SQLite for progress"),
            "use-sqlite-for-progress"
        );
        assert_eq!(bare_title("ADR-0003 — Use SQLite"), "Use SQLite");
        assert_eq!(bare_title("Use SQLite"), "Use SQLite");
    }
}
