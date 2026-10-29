//! Sequence layout (spec/07 §4.2): participant boxes on a top row, lifelines
//! running down, and one message on a label row plus an arrow row.

use crate::LayoutOpts;
use crate::geom::{Form, GridPoint, GridRect, Head, Item, Label, Layout, Shape, StyleClass, Tag};
use crate::ir::{MessageKind, Sequence};
use crate::text::{tag_badge, tag_lines, width};

/// Columns a label needs between lifelines: the text, a blank cell on each
/// side, and the extra column because the arrow already starts and ends one
/// cell off the lifelines (`src ± 1` … `dst ∓ 1`).
const LABEL_SPAN: u16 = 3;

/// A self-message loop reaches this far right of its lifeline.
const LOOP_REACH: u16 = 4;

/// Lay out a sequence diagram (spec/07 §4.2).
pub fn layout(title: &str, s: &Sequence, opts: &LayoutOpts) -> Layout {
    let sizes: Vec<(u16, u16, Vec<Tag>)> = s
        .participants
        .iter()
        .map(|p| {
            let tags: Vec<Tag> = p.tags.iter().map(|t| Tag::new(t)).collect();
            let (w, h) = box_size(&p.label, &tags, opts.form);
            (w, h, tags)
        })
        .collect();

    let resolved = resolve(s);
    let centres = centres_of(&sizes, &resolved, s);
    let columns = place(&sizes, &centres);

    let mut y = columns.iter().map(|c| c.h).max().unwrap_or(0);
    let mut drawn: Vec<Drawn> = Vec::new();
    let mut loop_right = 0u16;
    for r in &resolved {
        let self_msg = r.from == r.to;
        let label_y = y;
        let arrow_y = y.saturating_add(1);
        if self_msg {
            loop_right = loop_right.max(columns[r.from].centre.saturating_add(LOOP_REACH));
        }
        drawn.push(Drawn {
            index: r.index,
            from: r.from,
            to: r.to,
            label_y,
            arrow_y,
        });
        // Self-messages take the loop's two rows plus one spacer row.
        y = arrow_y.saturating_add(if self_msg { 2 } else { 1 });
    }

    let lifeline_y1 = drawn
        .last()
        .map_or(y, |d| d.arrow_y.saturating_add(1))
        .max(columns.iter().map(|c| c.h).max().unwrap_or(0));

    let mut items: Vec<Item> = Vec::new();
    for (p, col) in s.participants.iter().zip(&columns) {
        items.push(Item::Box {
            element: format!("part:{}", p.id),
            rect: GridRect::new(col.x, 0, col.w, col.h),
            shape: Shape::Participant,
            title: p.label.clone(),
            tags: col.tags.clone(),
        });
    }
    for (p, col) in s.participants.iter().zip(&columns) {
        items.push(Item::Lifeline {
            element: format!("part:{}", p.id),
            x: col.centre,
            y0: col.h,
            y1: lifeline_y1,
        });
    }

    let rightmost = columns.iter().map(|c| c.centre).max().unwrap_or(0);
    // Two columns past the rightmost ink that tags must clear (the lifeline,
    // or a self-message loop that sticks out past it).
    let tag_x = rightmost
        .saturating_add(2)
        .max(loop_right.saturating_add(2));

    let mut elements: Vec<(String, Vec<String>)> = s
        .participants
        .iter()
        .map(|p| (p.label.clone(), p.tags.clone()))
        .collect();

    for d in &drawn {
        let msg = &s.messages[d.index];
        let src = columns[d.from].centre;
        let dst = columns[d.to].centre;
        let (head, dashed) = if src == dst {
            // The loop always comes back with a solid head; a return stays dashed.
            (Head::Solid, msg.kind == MessageKind::Return)
        } else {
            arrow_style(msg.kind)
        };
        let (path, at) = message_path(src, dst, d.label_y, d.arrow_y);
        items.push(Item::Edge {
            element: format!("msg:{}", msg.id),
            path,
            head,
            dashed,
            label: Some(Label {
                at,
                text: msg.label.clone(),
            }),
        });
        if let Some(text) = message_tag_text(&msg.tags, opts.form) {
            items.push(Item::Text {
                element: Some(format!("msg:{}", msg.id)),
                at: GridPoint::new(tag_x, d.arrow_y),
                text,
                class: tag_class(&msg.tags),
            });
        }
        elements.push((msg.label.clone(), msg.tags.clone()));
    }

    let (width, height) = measure(&items);
    Layout {
        title: title.to_string(),
        width,
        height,
        items,
        legend: crate::legend::build(&elements, opts.form, opts),
        form: opts.form,
        note: None,
    }
}

struct Column {
    x: u16,
    centre: u16,
    w: u16,
    h: u16,
    tags: Vec<Tag>,
}

struct Hit {
    index: usize,
    from: usize,
    to: usize,
}

struct Drawn {
    index: usize,
    from: usize,
    to: usize,
    label_y: u16,
    arrow_y: u16,
}

/// Messages whose `from` and `to` are both participants, in IR order.
fn resolve(s: &Sequence) -> Vec<Hit> {
    let mut out = Vec::new();
    for (index, msg) in s.messages.iter().enumerate() {
        let Some(from) = find(s, &msg.from) else {
            continue;
        };
        let Some(to) = find(s, &msg.to) else {
            continue;
        };
        out.push(Hit { index, from, to });
    }
    out
}

fn find(s: &Sequence, id: &str) -> Option<usize> {
    s.participants.iter().position(|p| p.id == id)
}

fn box_size(label: &str, tags: &[Tag], form: Form) -> (u16, u16) {
    let label_w = width(label);
    if form != Form::Full {
        let badge_w = tag_badge(tags).map(|b| width(&b)).unwrap_or(0);
        return (label_w.max(badge_w).saturating_add(4), 3);
    }
    let longest = tags.iter().map(|t| width(&t.text)).max().unwrap_or(0);
    let inner = label_w.max(longest);
    let lines = tag_lines(tags, inner);
    let line_w = lines.iter().map(|line| width(line)).max().unwrap_or(0);
    let w = label_w.max(line_w).saturating_add(4);
    let h = 3u16.saturating_add(u16::try_from(lines.len()).unwrap_or(u16::MAX));
    (w, h)
}

/// Centre column of each participant. Neighbour distance is the max of the
/// two half-widths plus two cells, and of each message label shared across
/// the gaps it spans.
fn centres_of(sizes: &[(u16, u16, Vec<Tag>)], hits: &[Hit], s: &Sequence) -> Vec<u16> {
    let n = sizes.len();
    if n == 0 {
        return Vec::new();
    }
    let mut gaps = vec![0u16; n - 1];
    for i in 0..n - 1 {
        gaps[i] = half(sizes[i].0)
            .saturating_add(half(sizes[i + 1].0))
            .saturating_add(2);
    }
    for hit in hits {
        if hit.from == hit.to {
            // The label sits just right of the loop and must finish before the
            // next lifeline, otherwise it is drawn on top of that line.
            if hit.from < gaps.len() {
                let need = width(&s.messages[hit.index].label).saturating_add(LOOP_REACH + 3);
                gaps[hit.from] = gaps[hit.from].max(need);
            }
            continue;
        }
        let (lo, hi) = if hit.from < hit.to {
            (hit.from, hit.to)
        } else {
            (hit.to, hit.from)
        };
        let span = u16::try_from(hi - lo).unwrap_or(u16::MAX).max(1);
        let need = width(&s.messages[hit.index].label).saturating_add(LABEL_SPAN);
        let share = need.div_ceil(span);
        for gap in &mut gaps[lo..hi] {
            *gap = (*gap).max(share);
        }
    }
    let mut centres = Vec::with_capacity(n);
    centres.push(half(sizes[0].0));
    for (i, gap) in gaps.iter().enumerate() {
        let prev = centres[i];
        centres.push(prev.saturating_add(*gap));
    }
    centres
}

fn half(w: u16) -> u16 {
    w / 2
}

fn place(sizes: &[(u16, u16, Vec<Tag>)], centres: &[u16]) -> Vec<Column> {
    sizes
        .iter()
        .zip(centres)
        .map(|((w, h, tags), centre)| Column {
            x: centre.saturating_sub(half(*w)),
            centre: *centre,
            w: *w,
            h: *h,
            tags: tags.clone(),
        })
        .collect()
}

fn arrow_style(kind: MessageKind) -> (Head, bool) {
    match kind {
        MessageKind::Call => (Head::Solid, false),
        MessageKind::Return => (Head::Solid, true),
        MessageKind::Async => (Head::Open, false),
    }
}

/// `(path, label origin)`. The label starts one cell right of the arrow's
/// left end; a self-message label sits one cell right of its loop.
fn message_path(src: u16, dst: u16, label_y: u16, arrow_y: u16) -> (Vec<GridPoint>, GridPoint) {
    if src == dst {
        let path = vec![
            GridPoint::new(src.saturating_add(1), label_y),
            GridPoint::new(src.saturating_add(LOOP_REACH), label_y),
            GridPoint::new(src.saturating_add(LOOP_REACH), arrow_y),
            GridPoint::new(src.saturating_add(1), arrow_y),
        ];
        let at = GridPoint::new(src.saturating_add(LOOP_REACH + 2), label_y);
        return (path, at);
    }
    let (start, end) = if src < dst {
        (src.saturating_add(1), dst.saturating_sub(1))
    } else {
        (src.saturating_sub(1), dst.saturating_add(1))
    };
    let left = start.min(end);
    let path = vec![GridPoint::new(start, arrow_y), GridPoint::new(end, arrow_y)];
    let at = GridPoint::new(left.saturating_add(1), label_y);
    (path, at)
}

fn message_tag_text(tags: &[String], form: Form) -> Option<String> {
    if tags.is_empty() {
        return None;
    }
    if form == Form::Compact {
        let as_tags: Vec<Tag> = tags.iter().map(|t| Tag::new(t)).collect();
        tag_badge(&as_tags)
    } else {
        Some(tags.join(", "))
    }
}

fn tag_class(tags: &[String]) -> StyleClass {
    if tags.iter().any(|t| crate::ir::is_open_tag(t)) {
        StyleClass::TagOpen
    } else {
        StyleClass::Tag
    }
}

fn measure(items: &[Item]) -> (u16, u16) {
    let mut w = 0u16;
    let mut h = 0u16;
    for item in items {
        match item {
            Item::Box { rect, .. } | Item::Group { rect, .. } => cover_rect(&mut w, &mut h, rect),
            Item::Edge { path, label, .. } => {
                for p in path {
                    cover(&mut w, &mut h, p.x, p.y);
                }
                if let Some(label) = label {
                    cover_text(&mut w, &mut h, label.at.x, label.at.y, &label.text);
                }
            }
            Item::Lifeline { x, y0, y1, .. } => {
                cover(&mut w, &mut h, *x, *y0);
                cover(&mut w, &mut h, *x, *y1);
            }
            Item::Text { at, text, .. } => cover_text(&mut w, &mut h, at.x, at.y, text),
        }
    }
    (w, h)
}

fn cover(w: &mut u16, h: &mut u16, x: u16, y: u16) {
    *w = (*w).max(x.saturating_add(1));
    *h = (*h).max(y.saturating_add(1));
}

fn cover_rect(w: &mut u16, h: &mut u16, rect: &GridRect) {
    if rect.w == 0 || rect.h == 0 {
        return;
    }
    cover(
        w,
        h,
        rect.x.saturating_add(rect.w).saturating_sub(1),
        rect.y.saturating_add(rect.h).saturating_sub(1),
    );
}

fn cover_text(w: &mut u16, h: &mut u16, x: u16, y: u16, text: &str) {
    let n = width(text);
    if n == 0 {
        return;
    }
    cover(w, h, x.saturating_add(n).saturating_sub(1), y);
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::geom::{Head, Item, Shape};
    use crate::ir::{Message, MessageKind, Participant};
    use crate::text::{Charset, render_text};
    use crate::{Form, LayoutOpts};

    fn part(id: &str, label: &str, tags: &[&str]) -> Participant {
        Participant {
            id: id.into(),
            label: label.into(),
            tags: tags.iter().map(|t| (*t).to_string()).collect(),
        }
    }

    fn msg(
        id: &str,
        from: &str,
        to: &str,
        label: &str,
        kind: MessageKind,
        tags: &[&str],
    ) -> Message {
        Message {
            id: id.into(),
            from: from.into(),
            to: to.into(),
            label: label.into(),
            kind,
            tags: tags.iter().map(|t| (*t).to_string()).collect(),
        }
    }

    fn login() -> Sequence {
        Sequence {
            participants: vec![
                part("user", "User", &["R-ARC-001"]),
                part("app", "App", &["R-ARC-002"]),
                part("auth", "Auth", &["R-ARC-003"]),
            ],
            messages: vec![
                msg(
                    "m1",
                    "user",
                    "app",
                    "sign in",
                    MessageKind::Call,
                    &["R-ARC-004"],
                ),
                msg(
                    "m2",
                    "app",
                    "app",
                    "nonce",
                    MessageKind::Call,
                    &["R-ARC-005"],
                ),
                msg(
                    "m3",
                    "app",
                    "auth",
                    "verify",
                    MessageKind::Call,
                    &["R-ARC-006"],
                ),
                msg(
                    "m4",
                    "auth",
                    "app",
                    "token",
                    MessageKind::Return,
                    &["R-ARC-007", "?Q-ARC-001"],
                ),
                msg(
                    "m5",
                    "app",
                    "user",
                    "welcome",
                    MessageKind::Async,
                    &["R-ARC-008"],
                ),
                msg(
                    "skip",
                    "nope",
                    "app",
                    "ghost",
                    MessageKind::Call,
                    &["R-ARC-009"],
                ),
            ],
        }
    }

    fn login_opts() -> LayoutOpts {
        let mut opts = LayoutOpts::default();
        let texts = [
            ("R-ARC-001", "The person signing in"),
            ("R-ARC-002", "The application"),
            ("R-ARC-003", "The auth service"),
            ("R-ARC-004", "Submit credentials"),
            ("R-ARC-005", "App mints a nonce"),
            ("R-ARC-006", "Check the credentials"),
            ("R-ARC-007", "Auth returns a token"),
            ("Q-ARC-001", "Is token expiry enforced?"),
            ("R-ARC-008", "Confirm the session"),
        ];
        for (tag, text) in texts {
            opts.tag_text.insert(tag.into(), text.into());
        }
        opts
    }

    #[test]
    fn login_flow_renders() {
        let laid = layout("Login", &login(), &login_opts());
        let edges = laid
            .items
            .iter()
            .filter(|item| matches!(item, Item::Edge { .. }))
            .count();
        // The message whose endpoints are not participants is dropped.
        assert_eq!(edges, 5);
        assert!(laid.items.iter().any(|item| {
            matches!(
                item,
                Item::Text {
                    class: StyleClass::TagOpen,
                    element,
                    ..
                } if element.as_deref() == Some("msg:m4")
            )
        }));
        let rendered = render_text(&laid, Charset::Unicode);
        assert_eq!(rendered.text, EXPECTED_LOGIN);
    }

    const EXPECTED_LOGIN: &str = "\
Login
┌───────────┐ ┌───────────┐ ┌───────────┐
│   User    │ │    App    │ │   Auth    │
│ R-ARC-001 │ │ R-ARC-002 │ │ R-ARC-003 │
└───────────┘ └───────────┘ └───────────┘
      │ sign in     │             │
      │────────────▶│             │ R-ARC-004
      │             │───┐ nonce   │
      │             │◀──┘         │ R-ARC-005
      │             │             │
      │             │ verify      │
      │             │────────────▶│ R-ARC-006
      │             │ token       │
      │             │◀┄┄┄┄┄┄┄┄┄┄┄┄│ R-ARC-007, ?Q-ARC-001
      │ welcome     │             │
      │◁────────────│             │ R-ARC-008
      │             │             │

Legend
  R-ARC-001  The person signing in
  R-ARC-002  The application
  R-ARC-003  The auth service
  R-ARC-004  Submit credentials
  R-ARC-005  App mints a nonce
  R-ARC-006  Check the credentials
  R-ARC-007  Auth returns a token
  ?Q-ARC-001 Is token expiry enforced?  ◀ open
  R-ARC-008  Confirm the session
";

    #[test]
    fn max_sequence_fits_and_is_stable() {
        let seq = max_sequence();
        let opts = LayoutOpts::default();
        let once = layout("Max", &seq, &opts);
        let twice = layout("Max", &seq, &opts);
        assert_eq!(once, twice);
        assert_eq!(once.form, Form::Full);
        assert_eq!(once.note, None);
        assert_eq!(once.width, 180);
        assert_eq!(once.height, 43);
        assert_boxes_clear(&once);
        assert_paths_meet_lifelines(&once, &seq);
    }

    #[test]
    fn compact_form_collapses_tags() {
        let mut opts = login_opts();
        opts.form = Form::Compact;
        let full = layout("Login", &login(), &login_opts());
        let compact = layout("Login", &login(), &opts);
        assert_eq!(compact.form, Form::Compact);
        assert_eq!(compact.note, None);
        assert!(compact.width < full.width);
        assert!(compact.height < full.height);
        for item in &compact.items {
            if let Item::Box {
                rect, shape, tags, ..
            } = item
            {
                assert_eq!(*shape, Shape::Participant);
                assert_eq!(rect.h, 3);
                assert_eq!(rect.y, 0);
                assert!(!tags.is_empty());
            }
        }
        let badges: Vec<_> = compact
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text {
                    text,
                    class,
                    element,
                    ..
                } => Some((text.as_str(), *class, element.clone())),
                _ => None,
            })
            .collect();
        assert!(
            badges
                .iter()
                .any(|(t, c, _)| *t == "+1" && *c == StyleClass::Tag)
        );
        assert!(badges.iter().any(|(t, c, e)| {
            *t == "+2" && *c == StyleClass::TagOpen && e.as_deref() == Some("msg:m4")
        }));
        assert_eq!(layout("Login", &login(), &opts), compact);
        let rendered = render_text(&compact, Charset::Unicode);
        assert!(rendered.text.contains("+2"));
        assert!(!rendered.text.contains("ghost"));
    }

    fn max_sequence() -> Sequence {
        let participants = (0..6)
            .map(|i| {
                part(
                    &format!("p{i}"),
                    &format!("part-{i:02}-xxxxxx"),
                    &["R-ARC-001", "R-ARC-002", "R-ARC-003", "R-ARC-004"],
                )
            })
            .collect();
        let label28 = "abcdefghijklmnopqrstuvwxyzAB";
        assert_eq!(label28.chars().count(), 28);
        let messages = (0..16)
            .map(|i| {
                let from = i % 6;
                let to = if i % 5 == 0 {
                    from
                } else {
                    (i + 1 + i % 3) % 6
                };
                let kind = match i % 3 {
                    0 => MessageKind::Call,
                    1 => MessageKind::Return,
                    _ => MessageKind::Async,
                };
                let tags: &[&str] = if i == 4 {
                    &["R-ARC-001", "R-ARC-002", "?Q-ARC-001", "R-ARC-004"]
                } else {
                    &["R-ARC-001"]
                };
                let label = if from == to { "self-check" } else { label28 };
                msg(
                    &format!("m{i}"),
                    &format!("p{from}"),
                    &format!("p{to}"),
                    label,
                    kind,
                    tags,
                )
            })
            .collect();
        Sequence {
            participants,
            messages,
        }
    }

    fn assert_boxes_clear(l: &Layout) {
        let boxes: Vec<_> = l
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Box { rect, shape, .. } => {
                    assert_eq!(*shape, Shape::Participant);
                    assert_eq!(rect.y, 0);
                    Some(*rect)
                }
                _ => None,
            })
            .collect();
        assert_eq!(boxes.len(), 6);
        for (i, a) in boxes.iter().enumerate() {
            for b in boxes.iter().skip(i + 1) {
                assert!(!a.overlaps(b), "{a:?} overlaps {b:?}");
            }
        }
    }

    fn assert_paths_meet_lifelines(l: &Layout, seq: &Sequence) {
        let life: Vec<(String, u16)> = l
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Lifeline { element, x, .. } => Some((element.clone(), *x)),
                _ => None,
            })
            .collect();
        let mut edges = 0u16;
        for item in &l.items {
            let Item::Edge {
                element,
                path,
                head,
                dashed,
                label,
                ..
            } = item
            else {
                continue;
            };
            edges += 1;
            let id = element.strip_prefix("msg:").unwrap();
            let msg = seq.messages.iter().find(|m| m.id == id).unwrap();
            let from_x = life
                .iter()
                .find(|(e, _)| e == &format!("part:{}", msg.from))
                .unwrap()
                .1;
            let to_x = life
                .iter()
                .find(|(e, _)| e == &format!("part:{}", msg.to))
                .unwrap()
                .1;
            assert!(beside(from_x, path.first().unwrap().x), "{element} start");
            assert!(beside(to_x, path.last().unwrap().x), "{element} end");
            let (want_head, want_dash) = arrow_style(msg.kind);
            let label = label.as_ref().unwrap();
            if from_x == to_x {
                assert_eq!(*head, Head::Solid);
                assert_eq!(*dashed, msg.kind == MessageKind::Return);
                assert_eq!(path.len(), 4);
                assert_eq!(path[0], GridPoint::new(from_x + 1, label.at.y));
                assert_eq!(path[3], GridPoint::new(from_x + 1, label.at.y + 1));
                assert!(label.at.x > from_x + LOOP_REACH);
            } else {
                assert_eq!(*head, want_head);
                assert_eq!(*dashed, want_dash);
                assert_eq!(path.len(), 2);
                assert_eq!(path[0].y, path[1].y);
                assert_eq!(label.at.y + 1, path[0].y);
                let left = path[0].x.min(path[1].x);
                let right = path[0].x.max(path[1].x);
                assert_eq!(label.at.x, left + 1);
                let end = label.at.x + width(&label.text);
                assert!(end <= right, "label `{}` spills past the arrow", label.text);
            }
            if *head == Head::Open {
                assert_eq!(msg.kind, MessageKind::Async);
            }
        }
        assert_eq!(edges, 16);
    }

    fn beside(life: u16, x: u16) -> bool {
        x == life.saturating_add(1) || x.saturating_add(1) == life
    }
}
