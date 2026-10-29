//! The legend below every diagram (spec/07 §7): each tag once, in the order it
//! first appears, with its text from the stores, truncated to the width.

use crate::LayoutOpts;
use crate::geom::{Form, LegendLine};
use crate::text::width;

/// Columns before a tag's text: two spaces, the widest tag, one space.
fn text_room(opts: &LayoutOpts, tag_w: u16) -> usize {
    usize::from(opts.width.saturating_sub(3 + tag_w + 8).max(12))
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// `elements` are `(label, tags)` in drawing order. In the compact form each
/// element's full tag list is listed first, since its box shows only a count.
pub fn build(elements: &[(String, Vec<String>)], form: Form, opts: &LayoutOpts) -> Vec<LegendLine> {
    let mut seen: Vec<&str> = Vec::new();
    for (_, tags) in elements {
        for t in tags {
            if !seen.contains(&t.as_str()) {
                seen.push(t);
            }
        }
    }
    let mut out = Vec::new();
    if form == Form::Compact {
        let label_w = elements
            .iter()
            .filter(|(_, t)| !t.is_empty())
            .map(|(l, _)| width(l))
            .max()
            .unwrap_or(0);
        let room = text_room(opts, label_w);
        for (label, tags) in elements.iter().filter(|(_, t)| !t.is_empty()) {
            out.push(LegendLine {
                tag: label.clone(),
                text: truncate(&tags.join(", "), room),
                open: false,
            });
        }
    }
    let tag_w = seen.iter().map(|t| width(t)).max().unwrap_or(0);
    let room = text_room(opts, tag_w);
    for tag in seen {
        let text = opts
            .tag_text
            .get(tag.trim_start_matches('?'))
            .or_else(|| opts.tag_text.get(tag))
            .map_or_else(|| "(not found)".to_string(), |t| truncate(t, room));
        out.push(LegendLine {
            tag: tag.to_string(),
            text,
            open: crate::ir::is_open_tag(tag),
        });
    }
    out
}
