//! Marker syntax in human-edited Markdown (spec/04 §2).
//!
//! ```text
//! <!-- qboot:<kind> key=value key="quoted value" -->
//! ...content...
//! <!-- /qboot:<kind> -->
//! ```
//!
//! A file is split into segments: verbatim text and marked blocks. Every segment
//! keeps its raw bytes, so writing an unchanged document reproduces the input
//! byte for byte; only blocks whose content is replaced change.

use crate::error::ParseError;

/// Known marker kinds and whether they enclose content (`paired`) or stand alone
/// as a header line.
const KINDS: &[(&str, bool)] = &[
    ("round", false),
    ("question", true),
    ("answer", true),
    ("doc", false),
    ("story", false),
    ("task", false),
];

fn paired(kind: &str) -> Option<bool> {
    KINDS.iter().find(|(k, _)| *k == kind).map(|(_, p)| *p)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub kind: String,
    pub attrs: Vec<(String, String)>,
    /// 1-based line of the opening marker.
    pub line: u32,
    /// The opening marker line, including its newline.
    open: String,
    /// Lines between the markers, verbatim (empty for header markers).
    raw: String,
    /// The closing marker line (empty for header markers).
    close: String,
}

impl Block {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Content between the markers minus the trailing newline (spec/04 §2).
    pub fn content(&self) -> &str {
        self.raw.strip_suffix('\n').unwrap_or(&self.raw)
    }

    /// 1-based line of the first content line.
    pub fn content_line(&self) -> u32 {
        self.line + 1
    }

    /// Replace the content; an empty string leaves no line between the markers.
    pub fn set_content(&mut self, content: &str) {
        let body = content.trim_end_matches('\n');
        self.raw = if body.is_empty() {
            String::new()
        } else {
            format!("{body}\n")
        };
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    Text(String),
    Block(Block),
}

/// A parsed human-edited Markdown file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marked {
    pub segments: Vec<Segment>,
}

impl Marked {
    pub fn parse(path: &str, text: &str) -> Result<Marked, ParseError> {
        let mut segments = Vec::new();
        let mut text_buf = String::new();
        let mut open: Option<Block> = None;
        for (i, line) in text.split_inclusive('\n').enumerate() {
            let n = u32::try_from(i + 1).unwrap_or(u32::MAX);
            let marker = parse_marker_line(path, n, line)?;
            match (marker, open.as_mut()) {
                (None, Some(block)) => block.raw.push_str(line),
                (None, None) => text_buf.push_str(line),
                (Some(Marker::Open { kind, attrs }), None) => {
                    if !text_buf.is_empty() {
                        segments.push(Segment::Text(std::mem::take(&mut text_buf)));
                    }
                    let block = Block {
                        kind: kind.clone(),
                        attrs,
                        line: n,
                        open: line.to_string(),
                        raw: String::new(),
                        close: String::new(),
                    };
                    if paired(&kind) == Some(true) {
                        open = Some(block);
                    } else {
                        segments.push(Segment::Block(block));
                    }
                }
                (Some(Marker::Open { kind, .. }), Some(outer)) => {
                    return Err(ParseError::new(
                        "store.parse.unbalanced_marker",
                        path,
                        n,
                        format!(
                            "`qboot:{kind}` starts inside `qboot:{}` (opened on line {}); close it first",
                            outer.kind, outer.line
                        ),
                    ));
                }
                (Some(Marker::Close { kind }), Some(block)) => {
                    if kind != block.kind {
                        return Err(ParseError::new(
                            "store.parse.unbalanced_marker",
                            path,
                            n,
                            format!(
                                "`/qboot:{kind}` closes `qboot:{}` opened on line {}",
                                block.kind, block.line
                            ),
                        ));
                    }
                    block.close = line.to_string();
                    if let Some(b) = open.take() {
                        segments.push(Segment::Block(b));
                    }
                }
                (Some(Marker::Close { kind }), None) => {
                    return Err(ParseError::new(
                        "store.parse.unbalanced_marker",
                        path,
                        n,
                        format!("`/qboot:{kind}` has no opening marker"),
                    ));
                }
            }
        }
        if let Some(block) = open {
            return Err(ParseError::new(
                "store.parse.unbalanced_marker",
                path,
                block.line,
                format!("`qboot:{}` is never closed", block.kind),
            ));
        }
        if !text_buf.is_empty() {
            segments.push(Segment::Text(text_buf));
        }
        Ok(Marked { segments })
    }

    /// The document as text: identical to the input unless a block was changed.
    pub fn write(&self) -> String {
        let mut out = String::new();
        for s in &self.segments {
            match s {
                Segment::Text(t) => out.push_str(t),
                Segment::Block(b) => {
                    out.push_str(&b.open);
                    out.push_str(&b.raw);
                    out.push_str(&b.close);
                }
            }
        }
        out
    }

    pub fn blocks(&self) -> impl Iterator<Item = &Block> {
        self.segments.iter().filter_map(|s| match s {
            Segment::Block(b) => Some(b),
            Segment::Text(_) => None,
        })
    }

    pub fn blocks_mut(&mut self) -> impl Iterator<Item = &mut Block> {
        self.segments.iter_mut().filter_map(|s| match s {
            Segment::Block(b) => Some(b),
            Segment::Text(_) => None,
        })
    }

    pub fn first(&self, kind: &str) -> Option<&Block> {
        self.blocks().find(|b| b.kind == kind)
    }
}

enum Marker {
    Open {
        kind: String,
        attrs: Vec<(String, String)>,
    },
    Close {
        kind: String,
    },
}

fn parse_marker_line(path: &str, n: u32, line: &str) -> Result<Option<Marker>, ParseError> {
    let trimmed = line.trim();
    let bad = |message: String| Err(ParseError::new("store.parse.marker", path, n, message));
    if !trimmed.starts_with("<!--") {
        if line.contains("<!-- qboot:") || line.contains("<!-- /qboot:") {
            return bad("a qboot marker must be on its own line".into());
        }
        return Ok(None);
    }
    let Some(inner) = trimmed
        .strip_prefix("<!--")
        .and_then(|s| s.strip_suffix("-->"))
        .map(str::trim)
    else {
        if trimmed.contains("qboot:") {
            return bad("a qboot marker must end with `-->` on the same line".into());
        }
        return Ok(None);
    };
    let (closing, rest) = match inner.strip_prefix("/qboot:") {
        Some(r) => (true, r),
        None => match inner.strip_prefix("qboot:") {
            Some(r) => (false, r),
            None => return Ok(None), // an ordinary HTML comment
        },
    };
    let (kind, attrs_text) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    if paired(kind).is_none() {
        return Err(ParseError::new(
            "store.parse.unknown_marker",
            path,
            n,
            format!(
                "unknown marker `qboot:{kind}`; known: {}",
                KINDS.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", ")
            ),
        ));
    }
    if closing {
        if !attrs_text.trim().is_empty() {
            return bad(format!("`/qboot:{kind}` takes no attributes"));
        }
        if paired(kind) == Some(false) {
            return bad(format!(
                "`qboot:{kind}` is a header marker and has no closing marker"
            ));
        }
        return Ok(Some(Marker::Close { kind: kind.into() }));
    }
    let attrs =
        parse_attrs(attrs_text).map_err(|m| ParseError::new("store.parse.marker", path, n, m))?;
    Ok(Some(Marker::Open {
        kind: kind.into(),
        attrs,
    }))
}

/// `key=value key="quoted value"`; keys are lowercase letters, digits and `_`.
fn parse_attrs(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut attrs = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let Some((key, after)) = rest.split_once('=') else {
            return Err(format!("expected key=value, found `{rest}`"));
        };
        if key.is_empty()
            || !key
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(format!("attribute names are lowercase: `{key}`"));
        }
        let (value, remaining) = if let Some(q) = after.strip_prefix('"') {
            let Some(end) = q.find('"') else {
                return Err(format!("unterminated quoted value for `{key}`"));
            };
            (&q[..end], &q[end + 1..])
        } else {
            let end = after.find(char::is_whitespace).unwrap_or(after.len());
            (&after[..end], &after[end..])
        };
        if attrs.iter().any(|(k, _): &(String, String)| k == key) {
            return Err(format!("attribute `{key}` appears twice"));
        }
        attrs.push((key.to_string(), value.to_string()));
        rest = remaining.trim_start();
    }
    Ok(attrs)
}

/// Format a marker line (used by writers that create new blocks).
pub fn open_marker(kind: &str, attrs: &[(&str, &str)]) -> String {
    let mut s = format!("<!-- qboot:{kind}");
    for (k, v) in attrs {
        if v.is_empty() || v.contains(char::is_whitespace) || v.contains('"') {
            s.push_str(&format!(" {k}=\"{}\"", v.replace('"', "'")));
        } else {
            s.push_str(&format!(" {k}={v}"));
        }
    }
    s.push_str(" -->");
    s
}

pub fn close_marker(kind: &str) -> String {
    format!("<!-- /qboot:{kind} -->")
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use proptest::prelude::*;

    const ROUND: &str = "# Vision · Round 02\n\n<!-- qboot:round layer=vision number=2 created=\"2026-10-26T09:20:00Z\" -->\n\n<!-- qboot:question id=Q-VIS-007 category=\"success measures\" priority=1 -->\n**How?**\n\nWhy: because.\n<!-- /qboot:question -->\n\n<!-- qboot:answer id=Q-VIS-007 -->\ndefault\n<!-- /qboot:answer -->\n\n<!-- qboot:answer id=Q-VIS-008 -->\n<!-- /qboot:answer -->\n";

    #[test]
    fn parses_blocks_and_attrs() {
        let m = Marked::parse("r.md", ROUND).expect("parse");
        let kinds: Vec<_> = m.blocks().map(|b| (b.kind.as_str(), b.line)).collect();
        assert_eq!(
            kinds,
            vec![
                ("round", 3),
                ("question", 5),
                ("answer", 11),
                ("answer", 15)
            ]
        );
        let q = m.first("question").expect("q");
        assert_eq!(q.attr("category"), Some("success measures"));
        assert_eq!(q.content(), "**How?**\n\nWhy: because.");
        assert_eq!(m.blocks().nth(2).map(Block::content), Some("default"));
        assert_eq!(m.blocks().nth(3).map(Block::content), Some(""));
    }

    #[test]
    fn writes_unchanged_input_byte_for_byte() {
        let m = Marked::parse("r.md", ROUND).expect("parse");
        assert_eq!(m.write(), ROUND);
    }

    #[test]
    fn set_content_changes_only_that_block() {
        let mut m = Marked::parse("r.md", ROUND).expect("parse");
        if let Some(b) = m.blocks_mut().nth(3) {
            b.set_content("option: task completion");
        }
        let out = m.write();
        assert_eq!(
            out,
            ROUND.replace(
                "<!-- qboot:answer id=Q-VIS-008 -->\n<!-- /qboot:answer -->",
                "<!-- qboot:answer id=Q-VIS-008 -->\noption: task completion\n<!-- /qboot:answer -->"
            )
        );
        let again = Marked::parse("r.md", &out).expect("reparse");
        assert_eq!(
            again.blocks().nth(3).map(Block::content),
            Some("option: task completion")
        );
    }

    #[test]
    fn errors_carry_file_and_line() {
        let cases = [
            (
                "a\n<!-- qboot:bogus x=1 -->\n",
                2,
                "store.parse.unknown_marker",
            ),
            (
                "<!-- qboot:answer id=Q -->\nx\n",
                1,
                "store.parse.unbalanced_marker",
            ),
            (
                "x\n\n<!-- /qboot:answer -->\n",
                3,
                "store.parse.unbalanced_marker",
            ),
            (
                "<!-- qboot:question id=Q -->\n<!-- /qboot:answer -->\n",
                2,
                "store.parse.unbalanced_marker",
            ),
            ("text <!-- qboot:answer id=Q -->\n", 1, "store.parse.marker"),
            (
                "<!-- qboot:answer ID=Q -->\n<!-- /qboot:answer -->\n",
                1,
                "store.parse.marker",
            ),
            ("<!-- qboot:answer id=\"Q -->\n", 1, "store.parse.marker"),
            ("<!-- /qboot:doc -->\n", 1, "store.parse.marker"),
        ];
        for (text, line, code) in cases {
            let e = Marked::parse("docs/x.md", text).expect_err(text);
            assert_eq!((e.line, e.code.as_str()), (line, code), "{text:?}: {e}");
            assert_eq!(e.path, "docs/x.md");
        }
    }

    #[test]
    fn plain_comments_and_crlf_free_text_are_untouched() {
        let text = "<!-- just a note -->\n# Title\n\nNo trailing newline";
        let m = Marked::parse("a.md", text).expect("parse");
        assert_eq!(m.blocks().count(), 0);
        assert_eq!(m.write(), text);
    }

    #[test]
    fn open_marker_quotes_when_needed() {
        assert_eq!(
            open_marker(
                "question",
                &[("id", "Q-VIS-001"), ("category", "top risks")]
            ),
            "<!-- qboot:question id=Q-VIS-001 category=\"top risks\" -->"
        );
    }

    proptest! {
        /// Any text without marker lines, interleaved with well-formed blocks,
        /// round-trips byte for byte.
        #[test]
        fn round_trips(parts in proptest::collection::vec(("[a-zA-Z #*\\-.,\n]{0,40}", "[a-z \n]{0,20}"), 0..6)) {
            let mut text = String::new();
            for (i, (free, answer)) in parts.iter().enumerate() {
                text.push_str(free);
                if !text.is_empty() && !text.ends_with('\n') { text.push('\n'); }
                text.push_str(&format!("<!-- qboot:answer id=Q-VIS-{i:03} -->\n{answer}"));
                if !answer.is_empty() && !answer.ends_with('\n') { text.push('\n'); }
                text.push_str("<!-- /qboot:answer -->\n");
            }
            let m = Marked::parse("p.md", &text).expect("parse");
            prop_assert_eq!(m.write(), text);
        }
    }
}
