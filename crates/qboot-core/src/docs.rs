//! Layer documents (spec/04 §9, spec/06 G5–G6): `spec_draft` rendered to
//! Markdown, and the traceability and template gates over that Markdown.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};

use crate::error::line_at;
use crate::formats::trace::trace_tags;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecDraft {
    pub documents: Vec<DraftDoc>,
    #[serde(default)]
    pub new_questions: Vec<crate::playback::DiagramNewQuestion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftDoc {
    pub doc: String,
    #[serde(default)]
    pub adr_key: Option<String>,
    pub title: String,
    pub sections: Vec<DraftSection>,
    #[serde(default)]
    pub form: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftSection {
    pub heading: String,
    pub blocks: Vec<DraftBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftBlock {
    #[serde(rename = "type")]
    pub kind: BlockKind,
    #[serde(default)]
    pub language: Option<String>,
    pub text: String,
    pub traces: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    Text,
    Bullet,
    Code,
}

/// One document as Markdown. `layer` is the layer key (`vision`); `version` goes in the marker.
pub fn render(layer: &str, doc: &DraftDoc, version: u32) -> String {
    let mut out = marker(layer, doc, version);
    out.push('\n');
    out.push_str("# ");
    out.push_str(&doc.title);
    out.push('\n');
    for section in &doc.sections {
        out.push('\n');
        out.push_str("## ");
        out.push_str(&section.heading);
        out.push('\n');
        let mut started = false;
        let mut prev_bullet = false;
        for block in &section.blocks {
            let bullet = block.kind == BlockKind::Bullet;
            if started && !(prev_bullet && bullet) {
                out.push('\n');
            }
            started = true;
            prev_bullet = bullet;
            match block.kind {
                BlockKind::Text | BlockKind::Bullet => {
                    if bullet {
                        out.push_str("- ");
                    }
                    out.push_str(&with_tags(&collapse(&block.text), &block.traces));
                    out.push('\n');
                }
                BlockKind::Code => write_code(&mut out, block),
            }
        }
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn marker(layer: &str, doc: &DraftDoc, version: u32) -> String {
    let mut out = format!("<!-- qboot:doc layer={layer} version={version}");
    if doc.doc.starts_with("contract:")
        && let Some(form) = &doc.form
    {
        out.push_str(" form=");
        out.push_str(form);
    }
    out.push_str(" -->");
    out
}

fn write_code(out: &mut String, block: &DraftBlock) {
    out.push_str("```");
    if let Some(lang) = &block.language
        && !lang.is_empty()
    {
        out.push_str(lang);
    }
    out.push('\n');
    out.push_str(block.text.trim_end_matches('\n'));
    out.push('\n');
    out.push_str("```\n");
    out.push_str("Traces:");
    let tags = brackets(&block.traces);
    if !tags.is_empty() {
        out.push(' ');
        out.push_str(&tags.join(" "));
    }
    out.push('\n');
}

fn with_tags(text: &str, traces: &[String]) -> String {
    let mut line = text.to_string();
    for tag in brackets(traces) {
        if already_tagged(&line, &tag) {
            continue;
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(&tag);
    }
    line
}

fn brackets(traces: &[String]) -> Vec<String> {
    let mut ids = Vec::new();
    let mut questions = Vec::new();
    for trace in traces {
        let bucket = if trace.starts_with('?') {
            &mut questions
        } else {
            &mut ids
        };
        if !bucket.contains(trace) {
            bucket.push(trace.clone());
        }
    }
    let mut out = Vec::new();
    if !ids.is_empty() {
        out.push(format!("[{}]", ids.join(", ")));
    }
    if !questions.is_empty() {
        out.push(format!("[{}]", questions.join(", ")));
    }
    out
}

fn already_tagged(text: &str, tag: &str) -> bool {
    let trimmed = text.trim_end();
    if ends_with_tag(trimmed, tag) {
        return true;
    }
    if let Some(i) = trimmed.rfind('[') {
        let tail = &trimmed[i..];
        if tail.ends_with(']') && !tail[1..].contains('[') {
            return ends_with_tag(trimmed[..i].trim_end(), tag);
        }
    }
    false
}

fn ends_with_tag(text: &str, tag: &str) -> bool {
    let Some(head) = text.strip_suffix(tag) else {
        return false;
    };
    head.is_empty() || head.ends_with(char::is_whitespace)
}

fn collapse(text: &str) -> String {
    let mut out = String::new();
    let mut pending = false;
    for c in text.chars() {
        if c.is_whitespace() {
            pending = true;
            continue;
        }
        if pending && !out.is_empty() {
            out.push(' ');
        }
        pending = false;
        out.push(c);
    }
    out
}

/// What trace IDs resolve to (spec/06 G5).
#[derive(Debug, Clone, Default)]
pub struct IdIndex {
    /// IDs that exist and are active: requirements, assumptions (incl. A-INTAKE-In), ADRs, ACs.
    pub active: BTreeSet<String>,
    /// Superseded ID → the ID that replaced it ("" if unknown).
    pub superseded: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocIssue {
    pub line: u32,
    pub message: String,
    /// Set for a heading that is not in the template (G6). Errors leave this false.
    pub warning: bool,
}

pub fn is_warning(issue: &DocIssue) -> bool {
    issue.warning
}

/// Traceability problems of one Markdown document. `exempt` = headings whose statements need no tag
/// (story `Screens`, `Tasks`; task `Files touched`, `Definition of done`, `Context budget`).
/// `Open questions` and `Out of scope` are always checked.
pub fn g5(markdown: &str, ids: &IdIndex, exempt: &[&str]) -> Vec<DocIssue> {
    let blocks = parse(markdown);
    let texts: Vec<String> = blocks.iter().map(statement_text).collect();
    let pass: Vec<bool> = texts.iter().map(|text| statement_ok(text, ids)).collect();
    let mut issues = Vec::new();
    let mut heading = String::new();
    let mut seen_h2 = false;
    for (i, block) in blocks.iter().enumerate() {
        match block.kind {
            Kind::H2 => {
                seen_h2 = true;
                heading.clone_from(&block.source);
            }
            Kind::Code if seen_h2 && !heading_exempt(&heading, exempt) => {
                let ancestor_ok = block.ancestors.iter().any(|&n| pass.get(n) == Some(&true));
                let followed = blocks
                    .get(i + 1)
                    .is_some_and(|next| next.kind == Kind::Paragraph && pass[i + 1]);
                if !ancestor_ok && !followed {
                    issues.push(error(
                        block.line,
                        "code block without a traced paragraph after it",
                    ));
                }
            }
            Kind::Paragraph | Kind::Item | Kind::TableRow
                if seen_h2 && !heading_exempt(&heading, exempt) && !texts[i].is_empty() =>
            {
                if let Some(message) = problem(&texts[i], ids) {
                    issues.push(error(block.line, message));
                }
            }
            _ => {}
        }
    }
    issues.sort_by_key(|issue| issue.line);
    issues
}

fn statement_ok(text: &str, ids: &IdIndex) -> bool {
    !text.is_empty() && problem(text, ids).is_none()
}

fn problem(text: &str, ids: &IdIndex) -> Option<String> {
    let tags = trace_tags(text);
    let passes = |tag: &crate::formats::trace::TraceTag| {
        tag.ids
            .iter()
            .all(|id| ids.active.contains(id) && !ids.superseded.contains_key(id))
    };
    if tags.iter().any(passes) {
        return None;
    }
    for tag in &tags {
        for id in &tag.ids {
            if let Some(now) = ids.superseded.get(id) {
                let shown = snippet(text);
                return Some(if now.is_empty() {
                    format!("cites superseded {id}: \"{shown}\"")
                } else {
                    format!("cites superseded {id} (now {now}): \"{shown}\"")
                });
            }
        }
    }
    for tag in &tags {
        for id in &tag.ids {
            if !ids.active.contains(id) {
                return Some(format!("cites unknown {id}: \"{}\"", snippet(text)));
            }
        }
    }
    if tags.is_empty() {
        return Some(format!("untraced: \"{}\"", snippet(text)));
    }
    None
}

fn snippet(text: &str) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(60).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

fn heading_exempt(heading: &str, exempt: &[&str]) -> bool {
    if same_heading(heading, "Open questions") || same_heading(heading, "Out of scope") {
        return false;
    }
    exempt.iter().any(|name| same_heading(heading, name))
}

fn same_heading(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

fn error(line: u32, message: impl Into<String>) -> DocIssue {
    DocIssue {
        line,
        message: message.into(),
        warning: false,
    }
}

fn warning(line: u32, message: impl Into<String>) -> DocIssue {
    DocIssue {
        line,
        message: message.into(),
        warning: true,
    }
}

const VISION: &[&str] = &[
    "Purpose",
    "Actors",
    "Goals",
    "Non-goals",
    "Success measures",
    "Constraints",
    "Risks",
];
const ARCHITECTURE: &[&str] = &[
    "Containers",
    "Data stores",
    "Communication",
    "Deployment",
    "Trust boundaries",
    "Failure handling",
    "Observability",
    "Performance targets",
];
const ADR: &[&str] = &["Context", "Decision", "Alternatives", "Consequences"];
const GLOSSARY: &[&str] = &["Terms"];
const ENTITY: &[&str] = &["Fields", "Owner", "Invariants", "Lifecycle", "Errors"];
const MODULE: &[&str] = &["Signatures", "Errors", "Preconditions", "Postconditions"];
const STORY: &[&str] = &[
    "Acceptance criteria",
    "Screens",
    "Test list",
    "Out of scope",
    "Open questions",
    "Tasks",
];
const TASK: &[&str] = &[
    "Files touched",
    "Contract",
    "Behaviour",
    "Tests",
    "Edge cases",
    "Definition of done",
    "Context budget",
];
const NON_GOALS: &[&str] = &["Non-goals"];
const STORY_EMPTY: &[&str] = &["Screens", "Out of scope", "Open questions", "Non-goals"];
const TASK_EMPTY: &[&str] = &["Edge cases", "Non-goals"];

/// Required `##` headings of a document, and which of them may be empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Template {
    pub required: &'static [&'static str],
    pub may_be_empty: &'static [&'static str],
}

/// The template for a logical document: `vision`, `architecture`, `adr`, `glossary`,
/// `contract:<slug>` with form `entity` or `module`, `story`, `task`. `None` if unknown.
pub fn template(doc: &str, form: Option<&str>) -> Option<Template> {
    let required = match doc {
        "vision" => VISION,
        "architecture" => ARCHITECTURE,
        "adr" => ADR,
        "glossary" => GLOSSARY,
        "story" => STORY,
        "task" => TASK,
        name if name.starts_with("contract:") && name.len() > "contract:".len() => match form {
            Some("entity") => ENTITY,
            Some("module") => MODULE,
            _ => return None,
        },
        _ => return None,
    };
    let may_be_empty = match doc {
        "story" => STORY_EMPTY,
        "task" => TASK_EMPTY,
        _ => NON_GOALS,
    };
    Some(Template {
        required,
        may_be_empty,
    })
}

/// Template problems of one Markdown document.
pub fn g6(markdown: &str, template: &Template) -> Vec<DocIssue> {
    let blocks = parse(markdown);
    let h2s: Vec<usize> = blocks
        .iter()
        .enumerate()
        .filter(|(_, block)| block.kind == Kind::H2)
        .map(|(i, _)| i)
        .collect();
    let mut issues = Vec::new();
    let mut seen = Vec::new();
    let mut firsts: Vec<(usize, u32)> = Vec::new();
    for (n, &index) in h2s.iter().enumerate() {
        let heading = blocks[index].source.as_str();
        let line = blocks[index].line;
        let key = heading.to_ascii_lowercase();
        if seen.iter().any(|prev: &String| prev == &key) {
            issues.push(error(line, format!("heading \"{heading}\" appears twice")));
            continue;
        }
        seen.push(key);
        if let Some(pos) = template
            .required
            .iter()
            .position(|name| same_heading(name, heading))
        {
            firsts.push((pos, line));
            let end = h2s.get(n + 1).copied().unwrap_or(blocks.len());
            let filled = blocks[index + 1..end]
                .iter()
                .any(|block| block.kind.is_content());
            let may_empty = template
                .may_be_empty
                .iter()
                .any(|name| same_heading(name, heading));
            if !filled && !may_empty {
                let name = template.required[pos];
                issues.push(error(line, format!("\"{name}\" is empty")));
            }
        } else {
            issues.push(warning(
                line,
                format!("unexpected heading \"{heading}\" (warning)"),
            ));
        }
    }
    for (pos, line) in &firsts {
        if *pos == 0 {
            continue;
        }
        let Some(&(_, pred_line)) = firsts.iter().find(|(p, _)| *p + 1 == *pos) else {
            continue;
        };
        if pred_line > *line {
            let name = template.required[*pos];
            let pred = template.required[*pos - 1];
            issues.push(error(
                *line,
                format!("heading \"{name}\" is out of order (expected after \"{pred}\")"),
            ));
        }
    }
    for name in template.required {
        if !seen.iter().any(|got| same_heading(got, name)) {
            issues.push(error(1, format!("missing heading \"{name}\"")));
        }
    }
    issues.sort_by_key(|issue| issue.line);
    issues
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    H2,
    Paragraph,
    Item,
    Code,
    TableRow,
}

impl Kind {
    fn is_content(self) -> bool {
        matches!(
            self,
            Kind::Paragraph | Kind::Item | Kind::Code | Kind::TableRow
        )
    }
}

struct Blk {
    kind: Kind,
    line: u32,
    source: String,
    ancestors: Vec<usize>,
}

struct OpenItem {
    index: usize,
    range: Range<usize>,
    holes: Vec<Range<usize>>,
}

fn parse(markdown: &str) -> Vec<Blk> {
    let mut blocks = Vec::new();
    let mut open_items: Vec<OpenItem> = Vec::new();
    let mut heading: Option<(u8, u32, String)> = None;
    let mut in_table: u32 = 0;
    let mut in_head = false;
    let options = Options::ENABLE_TABLES;
    for (event, range) in Parser::new_ext(markdown, options).into_offset_iter() {
        if let Event::End(TagEnd::Heading(_)) = &event
            && let Some((level, line, text)) = heading.take()
        {
            if level == 2 {
                blocks.push(Blk {
                    kind: Kind::H2,
                    line,
                    source: text.trim().to_string(),
                    ancestors: Vec::new(),
                });
            }
            continue;
        }
        if let Some((_, _, text)) = heading.as_mut() {
            match &event {
                Event::Text(piece) | Event::Code(piece) => text.push_str(piece),
                Event::SoftBreak | Event::HardBreak => text.push(' '),
                _ => {}
            }
            continue;
        }
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                heading = Some((
                    heading_level(level),
                    line_at(markdown, range.start),
                    String::new(),
                ));
            }
            Event::Start(Tag::List(_)) => {
                if let Some(item) = open_items.last_mut() {
                    item.holes.push(range);
                }
            }
            Event::Start(Tag::Item) => {
                let index = blocks.len();
                blocks.push(Blk {
                    kind: Kind::Item,
                    line: line_at(markdown, range.start),
                    source: String::new(),
                    ancestors: Vec::new(),
                });
                open_items.push(OpenItem {
                    index,
                    range,
                    holes: Vec::new(),
                });
            }
            Event::End(TagEnd::Item) => {
                if let Some(item) = open_items.pop() {
                    blocks[item.index].source = subtract(markdown, &item.range, &item.holes);
                }
            }
            Event::Start(Tag::CodeBlock(_)) => {
                let ancestors = open_items.iter().map(|item| item.index).collect();
                if let Some(item) = open_items.last_mut() {
                    item.holes.push(range.clone());
                }
                blocks.push(Blk {
                    kind: Kind::Code,
                    line: line_at(markdown, range.start),
                    source: String::new(),
                    ancestors,
                });
            }
            Event::Start(Tag::Paragraph) => {
                if open_items.is_empty() && in_table == 0 {
                    blocks.push(Blk {
                        kind: Kind::Paragraph,
                        line: line_at(markdown, range.start),
                        source: markdown[range].to_string(),
                        ancestors: Vec::new(),
                    });
                }
            }
            Event::Start(Tag::Table(_)) => {
                if let Some(item) = open_items.last_mut() {
                    item.holes.push(range);
                }
                in_table += 1;
            }
            Event::End(TagEnd::Table) => in_table = in_table.saturating_sub(1),
            Event::Start(Tag::TableHead) => in_head = true,
            Event::End(TagEnd::TableHead) => in_head = false,
            Event::Start(Tag::TableRow) if in_table > 0 && !in_head => {
                blocks.push(Blk {
                    kind: Kind::TableRow,
                    line: line_at(markdown, range.start),
                    source: markdown[range].to_string(),
                    ancestors: Vec::new(),
                });
            }
            _ => {}
        }
    }
    blocks
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn subtract(markdown: &str, range: &Range<usize>, holes: &[Range<usize>]) -> String {
    let mut holes: Vec<Range<usize>> = holes
        .iter()
        .filter(|hole| hole.end > range.start && hole.start < range.end && hole.start < hole.end)
        .map(|hole| hole.start.max(range.start)..hole.end.min(range.end))
        .collect();
    holes.sort_by_key(|hole| hole.start);
    let mut merged: Vec<Range<usize>> = Vec::new();
    for hole in holes {
        if let Some(last) = merged.last_mut()
            && hole.start <= last.end
        {
            last.end = last.end.max(hole.end);
        } else {
            merged.push(hole);
        }
    }
    let mut out = String::new();
    let mut at = range.start;
    for hole in &merged {
        if at < hole.start {
            out.push_str(&markdown[at..hole.start]);
        }
        at = hole.end;
    }
    if at < range.end {
        out.push_str(&markdown[at..range.end]);
    }
    out
}

fn statement_text(block: &Blk) -> String {
    match block.kind {
        Kind::Paragraph | Kind::TableRow => collapse(&block.source),
        Kind::Item => strip_marker(&collapse(&block.source)).to_string(),
        Kind::H2 | Kind::Code => String::new(),
    }
}

fn strip_marker(text: &str) -> &str {
    if let Some(rest) = text
        .strip_prefix("- ")
        .or_else(|| text.strip_prefix("* "))
        .or_else(|| text.strip_prefix("+ "))
    {
        return rest.trim();
    }
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i > 0
        && let Some(mark) = bytes.get(i)
        && (*mark == b'.' || *mark == b')')
    {
        let rest = &text[i + 1..];
        if rest.is_empty() || rest.starts_with(char::is_whitespace) {
            return rest.trim();
        }
    }
    text
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn index(active: &[&str], superseded: &[(&str, &str)]) -> IdIndex {
        IdIndex {
            active: active.iter().map(|id| (*id).to_string()).collect(),
            superseded: superseded
                .iter()
                .map(|(id, now)| ((*id).to_string(), (*now).to_string()))
                .collect(),
        }
    }

    fn err(line: u32, message: &str) -> DocIssue {
        DocIssue {
            line,
            message: message.into(),
            warning: false,
        }
    }

    fn block(kind: BlockKind, text: &str, traces: &[&str]) -> DraftBlock {
        DraftBlock {
            kind,
            language: None,
            text: text.into(),
            traces: traces.iter().map(|id| (*id).to_string()).collect(),
        }
    }

    fn section(heading: &str, blocks: Vec<DraftBlock>) -> DraftSection {
        DraftSection {
            heading: heading.into(),
            blocks,
        }
    }

    fn doc(name: &str, title: &str, sections: Vec<DraftSection>, form: Option<&str>) -> DraftDoc {
        DraftDoc {
            doc: name.into(),
            adr_key: None,
            title: title.into(),
            sections,
            form: form.map(str::to_string),
        }
    }

    #[test]
    fn render_vision_exact() {
        let mut code = block(BlockKind::Code, "fn submit() {}\n", &["R-VIS-001"]);
        code.language = Some("rust".into());
        let draft = doc(
            "vision",
            "Vision - doc-approvals",
            vec![
                section(
                    "Purpose",
                    vec![
                        block(
                            BlockKind::Text,
                            "Authors submit  documents\nfor review.",
                            &["R-VIS-001", "R-VIS-001", "?tmp:1"],
                        ),
                        block(BlockKind::Bullet, "Author writes", &["R-VIS-002"]),
                        block(BlockKind::Bullet, "Reviewer decides", &["A-VIS-004"]),
                        code,
                    ],
                ),
                section(
                    "Actors",
                    vec![
                        block(
                            BlockKind::Bullet,
                            "Already tagged [R-VIS-003]",
                            &["R-VIS-003"],
                        ),
                        block(BlockKind::Text, "Still open", &["?Q-VIS-003"]),
                    ],
                ),
            ],
            None,
        );
        let expected = "\
<!-- qboot:doc layer=vision version=1 -->
# Vision - doc-approvals

## Purpose
Authors submit documents for review. [R-VIS-001] [?tmp:1]

- Author writes [R-VIS-002]
- Reviewer decides [A-VIS-004]

```rust
fn submit() {}
```
Traces: [R-VIS-001]

## Actors
- Already tagged [R-VIS-003]

Still open [?Q-VIS-003]
";
        assert_eq!(render("vision", &draft, 1), expected);
        assert!(expected.ends_with('\n') && !expected.ends_with("\n\n"));
    }

    #[test]
    fn render_contract_marker_carries_form() {
        let draft = doc(
            "contract:doc-api",
            "Doc API",
            vec![section(
                "Fields",
                vec![block(BlockKind::Text, "id is a string.", &["R-CON-001"])],
            )],
            Some("entity"),
        );
        let md = render("contracts", &draft, 2);
        assert!(
            md.starts_with("<!-- qboot:doc layer=contracts version=2 form=entity -->\n# Doc API\n")
        );
        let mut vision = draft.clone();
        vision.doc = "vision".into();
        vision.form = Some("entity".into());
        assert!(
            render("vision", &vision, 1).starts_with("<!-- qboot:doc layer=vision version=1 -->\n")
        );
    }

    #[test]
    fn render_code_without_language() {
        let draft = doc(
            "vision",
            "V",
            vec![section(
                "Purpose",
                vec![block(BlockKind::Code, "x = 1\n", &["R-VIS-001"])],
            )],
            None,
        );
        let md = render("vision", &draft, 1);
        assert!(md.contains("```\nx = 1\n```\nTraces: [R-VIS-001]\n"));
    }

    #[test]
    fn spec_draft_deserialises_schema_defaults() {
        let raw = r#"{
            "documents": [{
                "doc": "adr",
                "adr_key": "tmp:1",
                "title": "Use a queue",
                "sections": [{
                    "heading": "Decision",
                    "blocks": [{
                        "type": "bullet",
                        "text": "Use one queue.",
                        "traces": ["ADR-0002"]
                    }]
                }]
            }],
            "new_questions": [{
                "key": "tmp:1",
                "category": "top risks",
                "question": "Who retries?",
                "why": "The queue can fail.",
                "proposed_default": "The worker retries."
            }]
        }"#;
        let draft: SpecDraft = serde_json::from_str(raw).expect("draft");
        assert_eq!(draft.documents[0].adr_key.as_deref(), Some("tmp:1"));
        assert_eq!(draft.documents[0].form, None);
        assert_eq!(
            draft.documents[0].sections[0].blocks[0].kind,
            BlockKind::Bullet
        );
        assert_eq!(draft.documents[0].sections[0].blocks[0].language, None);
        assert_eq!(draft.new_questions[0].key, "tmp:1");
        let value = serde_json::to_value(&draft).expect("json");
        assert_eq!(
            value["documents"][0]["sections"][0]["blocks"][0]["type"],
            "bullet"
        );

        let bare = r#"{"documents":[{"doc":"vision","title":"V","sections":[{"heading":"Purpose","blocks":[{"type":"text","text":"Hi","traces":["R-VIS-001"]}]}]}]}"#;
        let bare: SpecDraft = serde_json::from_str(bare).expect("defaults");
        assert!(bare.new_questions.is_empty());
        assert_eq!(bare.documents[0].adr_key, None);
        assert_eq!(bare.documents[0].form, None);
    }

    #[test]
    fn g5_untraced_paragraph() {
        let md = "## Purpose\nThis has no tag.\n";
        assert_eq!(
            g5(md, &index(&["R-VIS-001"], &[]), &[]),
            vec![err(2, "untraced: \"This has no tag.\"")]
        );
    }

    #[test]
    fn g5_untraced_snippet_truncates_at_60() {
        let body = "x".repeat(70);
        let md = format!("## Purpose\n{body}\n");
        let shown = format!("{}…", "x".repeat(60));
        assert_eq!(
            g5(&md, &index(&[], &[]), &[]),
            vec![err(2, &format!("untraced: \"{shown}\""))]
        );
    }

    #[test]
    fn g5_untraced_list_item_and_nested_item() {
        let md = "\
## Goals
- parent bare
  - child bare
- other parent bare
  - child [R-VIS-001]
";
        assert_eq!(
            g5(md, &index(&["R-VIS-001"], &[]), &[]),
            vec![
                err(2, "untraced: \"parent bare\""),
                err(3, "untraced: \"child bare\""),
                err(4, "untraced: \"other parent bare\""),
            ]
        );
    }

    #[test]
    fn g5_superseded_id_with_replacement() {
        let md = "## Purpose\nOld rule [R-VIS-003].\n";
        let ids = index(&["R-VIS-001"], &[("R-VIS-003", "R-VIS-007")]);
        assert_eq!(
            g5(md, &ids, &[]),
            vec![err(
                2,
                "cites superseded R-VIS-003 (now R-VIS-007): \"Old rule [R-VIS-003].\""
            )]
        );
    }

    #[test]
    fn g5_superseded_id_without_replacement() {
        let md = "## Purpose\nOld rule [R-VIS-003].\n";
        let ids = index(&["R-VIS-001"], &[("R-VIS-003", "")]);
        assert_eq!(
            g5(md, &ids, &[]),
            vec![err(
                2,
                "cites superseded R-VIS-003: \"Old rule [R-VIS-003].\""
            )]
        );
    }

    #[test]
    fn g5_superseded_beats_unknown_in_the_same_statement() {
        let md = "## Purpose\nMixed [R-VIS-099, R-VIS-003].\n";
        let ids = index(&["R-VIS-001"], &[("R-VIS-003", "R-VIS-007")]);
        let issues = g5(md, &ids, &[]);
        assert_eq!(issues.len(), 1);
        assert!(
            issues[0]
                .message
                .starts_with("cites superseded R-VIS-003 (now R-VIS-007):")
        );
    }

    #[test]
    fn g5_one_passing_tag_is_enough() {
        let md = "## Purpose\nBoth [R-VIS-003] [R-VIS-001].\n";
        let ids = index(&["R-VIS-001"], &[("R-VIS-003", "R-VIS-007")]);
        assert!(g5(md, &ids, &[]).is_empty());
    }

    #[test]
    fn g5_tag_needs_every_id_active() {
        let md = "## Purpose\nBoth [R-VIS-001, R-VIS-003].\n";
        let ids = index(&["R-VIS-001"], &[("R-VIS-003", "R-VIS-007")]);
        let issues = g5(md, &ids, &[]);
        assert_eq!(issues.len(), 1);
        assert!(issues[0].message.starts_with("cites superseded R-VIS-003"));
    }

    #[test]
    fn g5_unknown_id() {
        let md = "## Purpose\nNope [R-VIS-099].\n";
        assert_eq!(
            g5(md, &index(&["R-VIS-001"], &[]), &[]),
            vec![err(2, "cites unknown R-VIS-099: \"Nope [R-VIS-099].\"")]
        );
    }

    #[test]
    fn g5_incomplete_tag_reports_unknown() {
        let md = "## Purpose\nHalf [R-VIS-001, R-VIS-099].\n";
        let issues = g5(md, &index(&["R-VIS-001"], &[]), &[]);
        assert_eq!(issues.len(), 1);
        assert!(issues[0].message.starts_with("cites unknown R-VIS-099:"));
    }

    #[test]
    fn g5_table_body_rows() {
        let md = "\
## Purpose
| [R-VIS-099] | Note |
| --- | --- |
| kept | yes [R-VIS-001] |
| missing | no tag here |
";
        assert_eq!(
            g5(md, &index(&["R-VIS-001"], &[]), &[]),
            vec![err(5, "untraced: \"| missing | no tag here |\"")]
        );
    }

    #[test]
    fn g5_code_followed_by_traced_paragraph_passes() {
        let md = "\
## Behaviour
```rust
fn x() {}
```
Done [R-VIS-001].
";
        assert!(g5(md, &index(&["R-VIS-001"], &[]), &[]).is_empty());
    }

    #[test]
    fn g5_code_followed_by_untraced_paragraph_fails() {
        let md = "\
## Behaviour
```rust
fn x() {}
```
Done later.
";
        assert_eq!(
            g5(md, &index(&["R-VIS-001"], &[]), &[]),
            vec![
                err(2, "code block without a traced paragraph after it"),
                err(5, "untraced: \"Done later.\""),
            ]
        );
    }

    #[test]
    fn g5_code_inside_traced_list_item_passes() {
        let md = "\
## Behaviour
- Load the doc [R-VIS-001]
  ```
  code
  ```
";
        assert!(g5(md, &index(&["R-VIS-001"], &[]), &[]).is_empty());
    }

    #[test]
    fn g5_code_inside_untraced_list_item_fails() {
        let md = "\
## Behaviour
- Load the doc
  ```
  code
  ```
";
        let issues = g5(md, &index(&["R-VIS-001"], &[]), &[]);
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0], err(2, "untraced: \"Load the doc\""));
        assert_eq!(
            issues[1].message,
            "code block without a traced paragraph after it"
        );
    }

    #[test]
    fn g5_code_followed_by_traced_list_still_fails() {
        let md = "\
## Behaviour
```
fn x() {}
```
- traced item [R-VIS-001]
";
        let issues = g5(md, &index(&["R-VIS-001"], &[]), &[]);
        assert_eq!(
            issues,
            vec![err(2, "code block without a traced paragraph after it")]
        );
    }

    #[test]
    fn g5_indented_code_needs_a_traced_paragraph() {
        let md = "## Behaviour\n\n    fn bare() {}\n";
        let issues = g5(md, &index(&["R-VIS-001"], &[]), &[]);
        assert_eq!(issues.len(), 1);
        assert_eq!(
            issues[0].message,
            "code block without a traced paragraph after it"
        );
    }

    #[test]
    fn g5_text_before_first_heading_is_ignored() {
        let md = "\
No tag here at all.

```
fn x() {}
```

## Purpose
Fine [R-VIS-001].
";
        assert!(g5(md, &index(&["R-VIS-001"], &[]), &[]).is_empty());
    }

    #[test]
    fn g5_exempt_heading() {
        let md = "\
## Screens
- bare file

## Purpose
- also bare
";
        let issues = g5(md, &index(&["R-VIS-001"], &[]), &["SCREENS"]);
        assert_eq!(issues, vec![err(5, "untraced: \"also bare\"")]);
    }

    #[test]
    fn g5_open_questions_and_out_of_scope_are_not_exempt() {
        let empty = "## Open questions\n\n## Out of scope\nLeft out [R-VIS-001].\n";
        assert!(
            g5(
                empty,
                &index(&["R-VIS-001"], &[]),
                &["Open questions", "Out of scope"]
            )
            .is_empty()
        );
        let filled = "## Open questions\nWhy not.\n";
        let issues = g5(filled, &index(&["R-VIS-001"], &[]), &["Open questions"]);
        assert_eq!(issues, vec![err(2, "untraced: \"Why not.\"")]);
    }

    #[test]
    fn g5_rendered_vision_passes() {
        let draft = full_vision();
        let md = render("vision", &draft, 1);
        let ids = index(&["R-VIS-001", "R-VIS-002", "A-VIS-004"], &[]);
        assert!(g5(&md, &ids, &[]).is_empty(), "{md}");
        let tmpl = template("vision", None).expect("vision");
        assert!(g6(&md, &tmpl).is_empty(), "{md}");
    }

    fn full_vision() -> DraftDoc {
        let mut code = block(BlockKind::Code, "fn submit() {}\n", &["R-VIS-001"]);
        code.language = Some("rust".into());
        let purpose = section(
            "Purpose",
            vec![
                block(
                    BlockKind::Text,
                    "Authors submit documents for review.",
                    &["R-VIS-001", "R-VIS-001", "?tmp:1"],
                ),
                block(BlockKind::Bullet, "Author writes", &["R-VIS-002"]),
                block(BlockKind::Bullet, "Reviewer decides", &["A-VIS-004"]),
                code,
            ],
        );
        let rest = [
            "Actors",
            "Goals",
            "Non-goals",
            "Success measures",
            "Constraints",
            "Risks",
        ]
        .into_iter()
        .map(|heading| {
            section(
                heading,
                vec![block(BlockKind::Text, "Stated.", &["R-VIS-001"])],
            )
        })
        .collect::<Vec<_>>();
        let mut sections = vec![purpose];
        sections.extend(rest);
        doc("vision", "Vision - doc-approvals", sections, None)
    }

    fn filled(template: &Template, body: &str) -> String {
        let mut out = String::new();
        for heading in template.required {
            out.push_str(&format!("## {heading}\n{body}\n\n"));
        }
        out
    }

    #[test]
    fn g6_complete_vision_passes() {
        let tmpl = template("vision", None).expect("vision");
        assert!(g6(&filled(&tmpl, "Stated [R-VIS-001]."), &tmpl).is_empty());
    }

    #[test]
    fn g6_missing_heading() {
        let tmpl = template("vision", None).expect("vision");
        let md = tmpl
            .required
            .iter()
            .filter(|heading| **heading != "Risks")
            .map(|heading| format!("## {heading}\nStated [R-VIS-001].\n\n"))
            .collect::<String>();
        assert_eq!(g6(&md, &tmpl), vec![err(1, "missing heading \"Risks\"")]);
    }

    #[test]
    fn g6_heading_out_of_order() {
        let tmpl = template("vision", None).expect("vision");
        let order = [
            "Purpose",
            "Goals",
            "Actors",
            "Non-goals",
            "Success measures",
            "Constraints",
            "Risks",
        ];
        let md = order
            .iter()
            .map(|heading| format!("## {heading}\nStated [R-VIS-001].\n\n"))
            .collect::<String>();
        let line = line_of(&md, "## Goals");
        assert_eq!(
            g6(&md, &tmpl),
            vec![err(
                line,
                "heading \"Goals\" is out of order (expected after \"Actors\")"
            )]
        );
    }

    #[test]
    fn g6_empty_heading() {
        let tmpl = template("vision", None).expect("vision");
        let md = tmpl
            .required
            .iter()
            .map(|heading| {
                let body = if *heading == "Purpose" {
                    ""
                } else {
                    "Stated [R-VIS-001]."
                };
                format!("## {heading}\n{body}\n\n")
            })
            .collect::<String>();
        assert_eq!(g6(&md, &tmpl), vec![err(1, "\"Purpose\" is empty")]);
    }

    #[test]
    fn g6_empty_non_goals_passes() {
        let tmpl = template("vision", None).expect("vision");
        let md = tmpl
            .required
            .iter()
            .map(|heading| {
                let body = if *heading == "Non-goals" {
                    ""
                } else {
                    "Stated [R-VIS-001]."
                };
                format!("## {heading}\n{body}\n\n")
            })
            .collect::<String>();
        assert!(g6(&md, &tmpl).is_empty());
    }

    #[test]
    fn g6_code_block_counts_as_content() {
        let tmpl = template("vision", None).expect("vision");
        let md = tmpl
            .required
            .iter()
            .map(|heading| {
                let body = if *heading == "Purpose" {
                    "```\nx\n```"
                } else {
                    "Stated [R-VIS-001]."
                };
                format!("## {heading}\n{body}\n\n")
            })
            .collect::<String>();
        assert!(g6(&md, &tmpl).is_empty(), "{}", g6(&md, &tmpl).len());
    }

    #[test]
    fn g6_duplicate_heading() {
        let tmpl = template("vision", None).expect("vision");
        let mut md = filled(&tmpl, "Stated [R-VIS-001].");
        md.push_str("## Risks\nAgain [R-VIS-001].\n");
        let line = md
            .lines()
            .enumerate()
            .filter(|(_, line)| *line == "## Risks")
            .nth(1)
            .map(|(i, _)| u32::try_from(i + 1).unwrap_or(u32::MAX))
            .expect("second Risks");
        assert_eq!(
            g6(&md, &tmpl),
            vec![err(line, "heading \"Risks\" appears twice")]
        );
    }

    #[test]
    fn g6_unexpected_heading_is_a_warning() {
        let tmpl = template("vision", None).expect("vision");
        let mut md = filled(&tmpl, "Stated [R-VIS-001].");
        md.push_str("## Notes\nSomething.\n");
        let issues = g6(&md, &tmpl);
        assert_eq!(issues.len(), 1);
        assert!(is_warning(&issues[0]));
        assert_eq!(issues[0].message, "unexpected heading \"Notes\" (warning)");
    }

    #[test]
    fn g6_headings_match_case_insensitively() {
        let tmpl = template("vision", None).expect("vision");
        let md = tmpl
            .required
            .iter()
            .map(|heading| {
                format!(
                    "## {}\nStated [R-VIS-001].\n\n",
                    heading.to_ascii_lowercase()
                )
            })
            .collect::<String>();
        assert!(g6(&md, &tmpl).is_empty());
    }

    #[test]
    fn templates_for_each_document_kind() {
        let cases = [
            (
                "vision",
                None,
                &[
                    "Purpose",
                    "Actors",
                    "Goals",
                    "Non-goals",
                    "Success measures",
                    "Constraints",
                    "Risks",
                ][..],
            ),
            (
                "architecture",
                None,
                &[
                    "Containers",
                    "Data stores",
                    "Communication",
                    "Deployment",
                    "Trust boundaries",
                    "Failure handling",
                    "Observability",
                    "Performance targets",
                ][..],
            ),
            (
                "adr",
                None,
                &["Context", "Decision", "Alternatives", "Consequences"][..],
            ),
            ("glossary", None, &["Terms"][..]),
            (
                "story",
                None,
                &[
                    "Acceptance criteria",
                    "Screens",
                    "Test list",
                    "Out of scope",
                    "Open questions",
                    "Tasks",
                ][..],
            ),
            (
                "task",
                None,
                &[
                    "Files touched",
                    "Contract",
                    "Behaviour",
                    "Tests",
                    "Edge cases",
                    "Definition of done",
                    "Context budget",
                ][..],
            ),
            (
                "contract:doc-api",
                Some("entity"),
                &["Fields", "Owner", "Invariants", "Lifecycle", "Errors"][..],
            ),
            (
                "contract:doc-api",
                Some("module"),
                &["Signatures", "Errors", "Preconditions", "Postconditions"][..],
            ),
        ];
        for (name, form, required) in cases {
            let tmpl = template(name, form).unwrap_or_else(|| panic!("template {name}"));
            assert_eq!(tmpl.required, required, "{name}");
        }
        let story = template("story", None).expect("story");
        assert_eq!(
            story.may_be_empty,
            &["Screens", "Out of scope", "Open questions", "Non-goals"][..]
        );
        let task = template("task", None).expect("task");
        assert_eq!(task.may_be_empty, &["Edge cases", "Non-goals"][..]);
        assert!(
            template("vision", None)
                .expect("vision")
                .may_be_empty
                .contains(&"Non-goals")
        );
        assert!(template("contract:doc-api", None).is_none());
        assert!(template("contract:doc-api", Some("nope")).is_none());
        assert!(template("contract:", Some("entity")).is_none());
        assert!(template("unknown", None).is_none());
        assert!(template("Vision", None).is_none());
    }

    fn line_of(markdown: &str, needle: &str) -> u32 {
        let index = markdown
            .lines()
            .position(|line| line == needle)
            .expect(needle);
        u32::try_from(index + 1).unwrap_or(u32::MAX)
    }
}
