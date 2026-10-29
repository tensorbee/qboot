//! Markdown block model for the document viewer (spec/01 §1, §6): documents are
//! rendered from these blocks, never as raw HTML. Trace tags become chips and
//! qboot markers become labelled lines.

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};

use crate::error::line_at;
use crate::formats::trace::trace_tags;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Inline {
    Text { text: String },
    Strong { text: String },
    Emphasis { text: String },
    Code { text: String },
    Link { text: String, url: String },
    Trace { ids: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum DocBlock {
    Heading {
        level: u8,
        inlines: Vec<Inline>,
        line: u32,
    },
    Paragraph {
        inlines: Vec<Inline>,
        line: u32,
    },
    /// One list item; nested lists increase `depth`.
    ListItem {
        ordered: bool,
        depth: u8,
        inlines: Vec<Inline>,
        line: u32,
    },
    Code {
        lang: String,
        text: String,
        line: u32,
    },
    Quote {
        inlines: Vec<Inline>,
        line: u32,
    },
    Rule {
        line: u32,
    },
    /// A table, as rows of plain cells (first row = header).
    Table {
        rows: Vec<Vec<String>>,
        line: u32,
    },
    /// `<!-- qboot:… -->` or other HTML: shown as a labelled line, never rendered.
    Marker {
        text: String,
        line: u32,
    },
}

/// Inline runs: plain text split around trace tags.
fn push_text(out: &mut Vec<Inline>, text: &str) {
    let mut from = 0;
    for tag in trace_tags(text) {
        if tag.start > from {
            merge_text(out, &text[from..tag.start]);
        }
        out.push(Inline::Trace { ids: tag.ids });
        from = tag.end;
    }
    if from < text.len() {
        merge_text(out, &text[from..]);
    }
}

fn merge_text(out: &mut Vec<Inline>, text: &str) {
    if let Some(Inline::Text { text: last }) = out.last_mut() {
        last.push_str(text);
    } else {
        out.push(Inline::Text { text: text.into() });
    }
}

enum Container {
    Heading(u8),
    Paragraph,
    Item { ordered: bool, depth: u8 },
    Quote,
}

pub fn parse(markdown: &str) -> Vec<DocBlock> {
    let mut blocks = Vec::new();
    let mut inlines: Vec<Inline> = Vec::new();
    let mut container: Option<(Container, u32)> = None;
    let mut lists: Vec<bool> = Vec::new();
    let mut style: Option<&'static str> = None;
    let mut styled = String::new();
    let mut link: Option<(String, String)> = None;
    let mut code: Option<(String, String, u32)> = None;
    let mut table: Option<(Vec<Vec<String>>, u32)> = None;
    let mut cell = String::new();
    // Trace tags are split by the parser into several text events (`[`, `R-…`,
    // `]`), so text is buffered and split into inlines when a run ends.
    let mut pending = String::new();

    let flush_pending = |pending: &mut String, inlines: &mut Vec<Inline>| {
        if !pending.is_empty() {
            push_text(inlines, pending);
            pending.clear();
        }
    };
    let finish = |container: &mut Option<(Container, u32)>,
                  inlines: &mut Vec<Inline>,
                  blocks: &mut Vec<DocBlock>| {
        if let Some((c, line)) = container.take() {
            let mut inlines = std::mem::take(inlines);
            if let Some(Inline::Text { text }) = inlines.last_mut() {
                let trimmed = text.trim_end().len();
                text.truncate(trimmed);
                if text.is_empty() {
                    inlines.pop();
                }
            }
            if inlines.is_empty() {
                return;
            }
            blocks.push(match c {
                Container::Heading(level) => DocBlock::Heading {
                    level,
                    inlines,
                    line,
                },
                Container::Paragraph => DocBlock::Paragraph { inlines, line },
                Container::Item { ordered, depth } => DocBlock::ListItem {
                    ordered,
                    depth,
                    inlines,
                    line,
                },
                Container::Quote => DocBlock::Quote { inlines, line },
            });
        }
    };

    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    for (event, range) in Parser::new_ext(markdown, options).into_offset_iter() {
        let line = line_at(markdown, range.start);
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                flush_pending(&mut pending, &mut inlines);
                finish(&mut container, &mut inlines, &mut blocks);
                let n = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    HeadingLevel::H4 => 4,
                    HeadingLevel::H5 => 5,
                    HeadingLevel::H6 => 6,
                };
                container = Some((Container::Heading(n), line));
            }
            Event::Start(Tag::Paragraph) => {
                if container.is_none() {
                    container = Some((Container::Paragraph, line));
                }
            }
            Event::Start(Tag::BlockQuote(_)) => {
                flush_pending(&mut pending, &mut inlines);
                finish(&mut container, &mut inlines, &mut blocks);
                container = Some((Container::Quote, line));
            }
            Event::Start(Tag::List(start)) => {
                flush_pending(&mut pending, &mut inlines);
                finish(&mut container, &mut inlines, &mut blocks);
                lists.push(start.is_some());
            }
            Event::Start(Tag::Item) => {
                flush_pending(&mut pending, &mut inlines);
                finish(&mut container, &mut inlines, &mut blocks);
                let depth = u8::try_from(lists.len().saturating_sub(1)).unwrap_or(u8::MAX);
                container = Some((
                    Container::Item {
                        ordered: lists.last().copied().unwrap_or(false),
                        depth,
                    },
                    line,
                ));
            }
            Event::End(TagEnd::List(_)) => {
                flush_pending(&mut pending, &mut inlines);
                finish(&mut container, &mut inlines, &mut blocks);
                lists.pop();
            }
            Event::End(TagEnd::Heading(_) | TagEnd::Item | TagEnd::BlockQuote(_)) => {
                flush_pending(&mut pending, &mut inlines);
                finish(&mut container, &mut inlines, &mut blocks);
            }
            Event::End(TagEnd::Paragraph) => {
                flush_pending(&mut pending, &mut inlines);
                if matches!(container, Some((Container::Paragraph, _))) {
                    finish(&mut container, &mut inlines, &mut blocks);
                } else if !inlines.is_empty() {
                    // Paragraph breaks inside an item or quote become spaces.
                    merge_text(&mut inlines, " ");
                }
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                flush_pending(&mut pending, &mut inlines);
                finish(&mut container, &mut inlines, &mut blocks);
                let lang = match kind {
                    CodeBlockKind::Fenced(l) => {
                        l.split_whitespace().next().unwrap_or("").to_string()
                    }
                    CodeBlockKind::Indented => String::new(),
                };
                code = Some((lang, String::new(), line));
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some((lang, text, line)) = code.take() {
                    blocks.push(DocBlock::Code {
                        lang,
                        text: text.trim_end_matches('\n').to_string(),
                        line,
                    });
                }
            }
            Event::Start(Tag::Table(_)) => {
                flush_pending(&mut pending, &mut inlines);
                finish(&mut container, &mut inlines, &mut blocks);
                table = Some((Vec::new(), line));
            }
            Event::Start(Tag::TableHead | Tag::TableRow) => {
                if let Some((rows, _)) = table.as_mut() {
                    rows.push(Vec::new());
                }
            }
            Event::End(TagEnd::TableCell) => {
                if let Some(row) = table.as_mut().and_then(|(rows, _)| rows.last_mut()) {
                    row.push(std::mem::take(&mut cell).trim().to_string());
                }
            }
            Event::End(TagEnd::Table) => {
                if let Some((rows, line)) = table.take() {
                    blocks.push(DocBlock::Table { rows, line });
                }
            }
            Event::Start(Tag::Strong) => {
                flush_pending(&mut pending, &mut inlines);
                style = Some("strong");
            }
            Event::Start(Tag::Emphasis | Tag::Strikethrough) => {
                flush_pending(&mut pending, &mut inlines);
                style = Some("em");
            }
            Event::End(TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough) => {
                let text = std::mem::take(&mut styled);
                if !text.is_empty() {
                    inlines.push(if style == Some("strong") {
                        Inline::Strong { text }
                    } else {
                        Inline::Emphasis { text }
                    });
                }
                style = None;
            }
            Event::Start(Tag::Link { dest_url, .. }) => {
                flush_pending(&mut pending, &mut inlines);
                link = Some((String::new(), dest_url.to_string()));
            }
            Event::End(TagEnd::Link) => {
                if let Some((text, url)) = link.take() {
                    inlines.push(Inline::Link { text, url });
                }
            }
            Event::Text(t) => {
                if let Some((_, text, _)) = code.as_mut() {
                    text.push_str(&t);
                } else if table.is_some() {
                    cell.push_str(&t);
                } else if let Some((text, _)) = link.as_mut() {
                    text.push_str(&t);
                } else if style.is_some() {
                    styled.push_str(&t);
                } else {
                    if container.is_none() {
                        container = Some((Container::Paragraph, line));
                    }
                    pending.push_str(&t);
                }
            }
            Event::Code(t) => {
                if table.is_some() {
                    cell.push_str(&t);
                } else {
                    flush_pending(&mut pending, &mut inlines);
                    inlines.push(Inline::Code {
                        text: t.to_string(),
                    });
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if table.is_none() {
                    pending.push(' ');
                }
            }
            Event::Html(h) | Event::InlineHtml(h) => {
                let text = h.trim().to_string();
                if !text.is_empty() {
                    flush_pending(&mut pending, &mut inlines);
                    finish(&mut container, &mut inlines, &mut blocks);
                    for (i, l) in text.lines().enumerate() {
                        blocks.push(DocBlock::Marker {
                            text: l.trim().to_string(),
                            line: line + u32::try_from(i).unwrap_or(0),
                        });
                    }
                }
            }
            Event::Rule => {
                flush_pending(&mut pending, &mut inlines);
                finish(&mut container, &mut inlines, &mut blocks);
                blocks.push(DocBlock::Rule { line });
            }
            _ => {}
        }
    }
    flush_pending(&mut pending, &mut inlines);
    finish(&mut container, &mut inlines, &mut blocks);
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_blocks_snapshot() {
        let md = "<!-- qboot:doc layer=vision version=1 -->\n# Vision — doc-approvals\n\n## Purpose\nRoute **clinical** documents through review [R-VIS-001, A-VIS-004].\nSee `audit` and [the ADR](docs/adr/ADR-0001-x.md).\n\n- Author writes [R-VIS-002]\n  - nested *detail*\n1. first\n\n```rust\nfn main() {}\n```\n\n> quoted [ADR-0002]\n\n| a | b |\n| --- | --- |\n| 1 | `2` |\n\n---\n<script>alert(1)</script>\n";
        insta::assert_json_snapshot!(parse(md));
    }

    #[test]
    fn lines_point_at_source() {
        let blocks = parse("# T\n\n## Goals\ntext\n");
        let lines: Vec<u32> = blocks
            .iter()
            .map(|b| match b {
                DocBlock::Heading { line, .. } | DocBlock::Paragraph { line, .. } => *line,
                _ => 0,
            })
            .collect();
        assert_eq!(lines, vec![1, 3, 4]);
    }
}
