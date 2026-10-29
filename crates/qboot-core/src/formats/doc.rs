//! Layer documents, stories and task cards (spec/04 §9): a header marker
//! (`qboot:doc`, `qboot:story`, `qboot:task`) followed by fixed `##` headings.

use crate::error::ParseError;
use crate::formats::markers::Marked;

/// Which header a document carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocKind {
    Layer,
    Story,
    Task,
}

impl DocKind {
    fn marker(self) -> &'static str {
        match self {
            DocKind::Layer => "doc",
            DocKind::Story => "story",
            DocKind::Task => "task",
        }
    }

    fn required(self) -> &'static [&'static str] {
        match self {
            DocKind::Layer => &["layer"],
            DocKind::Story | DocKind::Task => &["id"],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub heading: String,
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocFile {
    pub kind: DocKind,
    pub attrs: Vec<(String, String)>,
    pub title: Option<String>,
    pub sections: Vec<Section>,
    doc: Marked,
}

impl DocFile {
    pub fn parse(path: &str, text: &str, kind: DocKind) -> Result<DocFile, ParseError> {
        let doc = Marked::parse(path, text)?;
        let marker = kind.marker();
        let err = |line: u32, m: String| ParseError::new("store.parse.document", path, line, m);
        let header = doc
            .first(marker)
            .ok_or_else(|| err(1, format!("missing the `qboot:{marker}` header marker")))?;
        for key in kind.required() {
            if header.attr(key).is_none() {
                return Err(err(header.line, format!("`qboot:{marker}` needs `{key}=`")));
            }
        }
        for b in doc.blocks() {
            if b.line != header.line {
                return Err(err(
                    b.line,
                    format!("`qboot:{}` does not belong in this document", b.kind),
                ));
            }
        }
        let attrs = header.attrs.clone();
        let mut title = None;
        let mut sections = Vec::new();
        let mut in_fence = false;
        for (i, line) in text.lines().enumerate() {
            let n = u32::try_from(i + 1).unwrap_or(u32::MAX);
            if line.trim_start().starts_with("```") {
                in_fence = !in_fence;
                continue;
            }
            if in_fence {
                continue;
            }
            if let Some(h) = line.strip_prefix("## ") {
                sections.push(Section {
                    heading: h.trim().to_string(),
                    line: n,
                });
            } else if let Some(h) = line.strip_prefix("# ")
                && title.is_none()
            {
                title = Some(h.trim().to_string());
            }
        }
        Ok(DocFile {
            kind,
            attrs,
            title,
            sections,
            doc,
        })
    }

    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn write(&self) -> String {
        self.doc.write()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VISION: &str = "<!-- qboot:doc layer=vision version=1 -->\n# Vision — doc-approvals\n\n## Purpose\nRoute documents [R-VIS-001].\n```text\n## not a heading\n```\n## Actors\n";

    #[test]
    fn parses_header_title_and_sections() {
        let d = DocFile::parse("docs/vision.md", VISION, DocKind::Layer).expect("parse");
        assert_eq!(d.attr("layer"), Some("vision"));
        assert_eq!(d.title.as_deref(), Some("Vision — doc-approvals"));
        assert_eq!(
            d.sections
                .iter()
                .map(|s| (s.heading.as_str(), s.line))
                .collect::<Vec<_>>(),
            vec![("Purpose", 4), ("Actors", 9)]
        );
        assert_eq!(d.write(), VISION);
    }

    #[test]
    fn story_needs_an_id() {
        let e = DocFile::parse(
            "s.md",
            "<!-- qboot:story epic=E-001 -->\n# S\n",
            DocKind::Story,
        )
        .expect_err("id");
        assert_eq!((e.line, e.code.as_str()), (1, "store.parse.document"));
        let e = DocFile::parse("s.md", "# S\n", DocKind::Task).expect_err("header");
        assert!(e.message.contains("qboot:task"));
    }
}
