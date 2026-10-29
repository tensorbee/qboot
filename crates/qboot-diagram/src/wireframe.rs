//! Wireframe layout (spec/07 §4.5): a frame, a gutter, or a numbered list.

use crate::LayoutOpts;
use crate::geom::{GridPoint, GridRect, Item, Layout, Shape, StyleClass};
use crate::ir::Wireframe;
use crate::text::width;
use crate::widgets::parse_line;

const NOTE: &str = "annotations listed below: too wide for the gutter";

struct Ann {
    id: String,
    line: usize,
    label: String,
    tags: Vec<String>,
}

/// Lay out a wireframe (spec/07 §4.5). `name` is the diagram name, `title` its title.
pub fn layout(name: &str, title: &str, w: &Wireframe, opts: &LayoutOpts) -> Layout {
    let anns = in_range(w);
    let nlines = w.lines.len();
    let longest = w.lines.iter().map(|s| width(s)).max().unwrap_or(0);
    // One border and one space on each side of the longest line.
    let frame_w = longest.saturating_add(4);
    let rows = gutter_rows(&anns, nlines);
    let gutter_w = rows
        .iter()
        .map(|row| row_width(&anns, row))
        .max()
        .unwrap_or(0);
    let list_mode =
        gutter_w > 0 && u32::from(frame_w) + 1 + u32::from(gutter_w) > u32::from(opts.width);
    // List mode adds room inside the right border for the markers, one free
    // column between markers of the same line.
    let per_line = (0..nlines)
        .map(|l| anns.iter().filter(|a| a.line == l).count())
        .max()
        .unwrap_or(0);
    let frame_w = if list_mode {
        frame_w.saturating_add(dim(2 * per_line).max(2))
    } else {
        frame_w
    };
    let frame_h = dim(nlines).saturating_add(2);
    let numbers = numbers(&anns);

    let mut items = Vec::new();
    items.push(Item::Box {
        element: format!("screen:{name}"),
        rect: GridRect::new(0, 0, frame_w, frame_h),
        shape: Shape::Frame,
        title: w.screen.clone(),
        tags: Vec::new(),
    });
    for (line_idx, line) in w.lines.iter().enumerate() {
        let y = row_y(line_idx);
        let element = anns
            .iter()
            .find(|a| a.line == line_idx)
            .map(|a| ann_element(&a.id));
        for span in parse_line(line) {
            let class = match span.widget {
                Some(kind) => StyleClass::Widget(kind),
                None => StyleClass::Text,
            };
            items.push(text_item(
                element.clone(),
                2u16.saturating_add(span.start),
                y,
                span.text,
                class,
            ));
        }
        if list_mode {
            push_markers(&mut items, &anns, &numbers, line_idx, frame_w, y);
        }
    }
    if list_mode {
        push_list(&mut items, &anns, &numbers, frame_h);
    } else {
        push_gutter(&mut items, &anns, &rows, frame_w);
    }

    let (width, height) = measure(&items);
    let elements: Vec<(String, Vec<String>)> = anns
        .iter()
        .map(|a| (a.label.clone(), a.tags.clone()))
        .collect();
    Layout {
        title: title.to_string(),
        width,
        height,
        items,
        legend: crate::legend::build(&elements, opts.form, opts),
        form: opts.form,
        note: list_mode.then(|| NOTE.to_string()),
    }
}

fn in_range(w: &Wireframe) -> Vec<Ann> {
    w.annotations
        .iter()
        .filter_map(|a| {
            let line = usize::from(a.line);
            (line < w.lines.len()).then(|| Ann {
                id: a.id.clone(),
                line,
                label: a.label.clone(),
                tags: a.tags.clone(),
            })
        })
        .collect()
}

/// Index per annotation, numbered by line then declaration order.
fn numbers(anns: &[Ann]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..anns.len()).collect();
    order.sort_by_key(|&i| (anns[i].line, i));
    let mut number = vec![0; anns.len()];
    for (n, i) in order.into_iter().enumerate() {
        number[i] = n;
    }
    number
}

/// Extra annotations on a line use the next row when that row has none of its own.
fn gutter_rows(anns: &[Ann], nlines: usize) -> Vec<Vec<usize>> {
    let mut own = vec![false; nlines];
    for a in anns {
        if a.line < nlines {
            own[a.line] = true;
        }
    }
    let mut by_line: Vec<Vec<usize>> = vec![Vec::new(); nlines];
    for (i, a) in anns.iter().enumerate() {
        if a.line < nlines {
            by_line[a.line].push(i);
        }
    }
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); nlines];
    for line in 0..nlines {
        let group = &by_line[line];
        let Some((first, rest)) = group.split_first() else {
            continue;
        };
        rows[line].push(*first);
        let next = line + 1;
        let spill = next < nlines && !own[next];
        let dest = if spill { next } else { line };
        rows[dest].extend(rest);
    }
    rows
}

fn row_width(anns: &[Ann], idxs: &[usize]) -> u16 {
    let mut total = 0u16;
    for (n, i) in idxs.iter().enumerate() {
        if n > 0 {
            total = total.saturating_add(2);
        }
        let Some(ann) = anns.get(*i) else {
            continue;
        };
        total = total.saturating_add(width(&gutter_text(ann)));
    }
    total
}

fn push_gutter(items: &mut Vec<Item>, anns: &[Ann], rows: &[Vec<usize>], frame_w: u16) {
    for (line, idxs) in rows.iter().enumerate() {
        let mut x = frame_w.saturating_add(1);
        let y = row_y(line);
        for (n, i) in idxs.iter().enumerate() {
            if n > 0 {
                x = x.saturating_add(2);
            }
            let Some(ann) = anns.get(*i) else {
                continue;
            };
            let text = gutter_text(ann);
            let tw = width(&text);
            items.push(text_item(
                Some(ann_element(&ann.id)),
                x,
                y,
                text,
                StyleClass::Text,
            ));
            x = x.saturating_add(tw);
        }
    }
}

fn push_markers(
    items: &mut Vec<Item>,
    anns: &[Ann],
    numbers: &[usize],
    line: usize,
    frame_w: u16,
    y: u16,
) {
    let on_line: Vec<usize> = anns
        .iter()
        .enumerate()
        .filter(|(_, a)| a.line == line)
        .map(|(i, _)| i)
        .collect();
    let count = on_line.len();
    for (k, i) in on_line.into_iter().enumerate() {
        let Some(ann) = anns.get(i) else {
            continue;
        };
        let shift = dim(2 * (count - 1 - k));
        let x = frame_w.saturating_sub(2).saturating_sub(shift);
        let n = numbers.get(i).copied().unwrap_or(0);
        items.push(text_item(
            Some(ann_element(&ann.id)),
            x,
            y,
            marker(n),
            StyleClass::Text,
        ));
    }
}

fn push_list(items: &mut Vec<Item>, anns: &[Ann], numbers: &[usize], frame_h: u16) {
    let mut order: Vec<usize> = (0..anns.len()).collect();
    order.sort_by_key(|&i| (numbers.get(i).copied().unwrap_or(0), i));
    // One blank row under the frame, then one row per annotation.
    let mut y = frame_h.saturating_add(1);
    for i in order {
        let Some(ann) = anns.get(i) else {
            continue;
        };
        let n = numbers.get(i).copied().unwrap_or(0);
        items.push(text_item(
            Some(ann_element(&ann.id)),
            0,
            y,
            list_text(n, ann),
            StyleClass::Text,
        ));
        y = y.saturating_add(1);
    }
}

fn gutter_text(ann: &Ann) -> String {
    format!("◀ {}  [{}]", ann.label, ann.tags.join(", "))
}

fn list_text(n: usize, ann: &Ann) -> String {
    format!("{}  {}  [{}]", marker(n), ann.label, ann.tags.join(", "))
}

fn marker(index: usize) -> String {
    if index < 20
        && let Ok(i) = u32::try_from(index)
        && let Some(c) = char::from_u32(0x2460 + i)
    {
        return c.to_string();
    }
    format!("({})", index + 1)
}

fn ann_element(id: &str) -> String {
    format!("ann:{id}")
}

fn row_y(line: usize) -> u16 {
    dim(line).saturating_add(1)
}

fn dim(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

fn text_item(element: Option<String>, x: u16, y: u16, text: String, class: StyleClass) -> Item {
    Item::Text {
        element,
        at: GridPoint::new(x, y),
        text,
        class,
    }
}

fn measure(items: &[Item]) -> (u16, u16) {
    let mut w = 0u16;
    let mut h = 0u16;
    for item in items {
        let (right, bottom) = match item {
            Item::Box { rect, .. } | Item::Group { rect, .. } => (rect.right(), rect.bottom()),
            Item::Text { at, text, .. } => {
                (at.x.saturating_add(width(text)), at.y.saturating_add(1))
            }
            Item::Lifeline { x, y1, .. } => (x.saturating_add(1), y1.saturating_add(1)),
            Item::Edge { path, label, .. } => {
                let mut right = 0u16;
                let mut bottom = 0u16;
                for p in path {
                    right = right.max(p.x.saturating_add(1));
                    bottom = bottom.max(p.y.saturating_add(1));
                }
                if let Some(label) = label {
                    right = right.max(label.at.x.saturating_add(width(&label.text)));
                    bottom = bottom.max(label.at.y.saturating_add(1));
                }
                (right, bottom)
            }
        };
        w = w.max(right);
        h = h.max(bottom);
    }
    (w, h)
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::LayoutOpts;
    use crate::geom::{Form, Item, Shape, StyleClass, WidgetKind};
    use crate::ir::Annotation;
    use crate::text::{self, Charset, render_text};
    use std::collections::BTreeMap;

    fn ann(id: &str, line: u16, label: &str, tags: &[&str]) -> Annotation {
        Annotation {
            id: id.to_string(),
            line,
            label: label.to_string(),
            tags: tags.iter().map(|t| (*t).to_string()).collect(),
        }
    }

    fn screen(screen: &str, lines: &[&str], annotations: Vec<Annotation>) -> Wireframe {
        Wireframe {
            screen: screen.to_string(),
            lines: lines.iter().map(|s| (*s).to_string()).collect(),
            annotations,
        }
    }

    fn opts_with(width: u16, tags: &[(&str, &str)]) -> LayoutOpts {
        let mut tag_text = BTreeMap::new();
        for (k, v) in tags {
            tag_text.insert((*k).to_string(), (*v).to_string());
        }
        LayoutOpts {
            width,
            form: Form::Full,
            tag_text,
        }
    }

    fn frame(items: &[Item]) -> &GridRect {
        items
            .iter()
            .find_map(|item| match item {
                Item::Box { rect, .. } => Some(rect),
                _ => None,
            })
            .expect("frame")
    }

    fn assert_elements(l: &Layout, name: &str) {
        let mut saw_box = false;
        for item in &l.items {
            match item {
                Item::Box { element, shape, .. } => {
                    assert_eq!(*shape, Shape::Frame);
                    assert_eq!(element, &format!("screen:{name}"));
                    saw_box = true;
                }
                Item::Text { element, text, .. } => {
                    if let Some(id) = element {
                        assert!(id.starts_with("ann:"), "{id} on {text:?}");
                        assert!(id.len() > "ann:".len(), "{id}");
                    }
                }
                other => panic!("unexpected item {other:?}"),
            }
        }
        assert!(saw_box);
    }

    #[test]
    fn login_gutter_unicode_and_ascii() {
        let w = screen(
            "Login",
            &["Sign in", "Email", "[____________]", "[ Sign in ]"],
            vec![
                ann("email", 2, "Email", &["AC1"]),
                ann("submit", 3, "Sign in", &["AC2", "R-STY-001"]),
                ann("ghost", 9, "Missing", &["AC9"]),
            ],
        );
        let opts = opts_with(
            78,
            &[
                ("AC1", "The user signs in with email"),
                ("AC2", "Wrong password shows an error"),
                ("R-STY-001", "Primary button submits the form"),
            ],
        );
        let l = layout("login", "Sign in", &w, &opts);
        assert_eq!(l.title, "Sign in");
        assert_eq!(l.form, Form::Full);
        assert_eq!(l.note, None);
        assert_eq!(l.height, 6);
        let rect = frame(&l.items);
        assert_eq!((rect.x, rect.y, rect.w, rect.h), (0, 0, 18, 6));
        assert_elements(&l, "login");

        let text_at = |y: u16| -> Vec<_> {
            l.items
                .iter()
                .filter_map(|item| match item {
                    Item::Text {
                        at,
                        text,
                        class,
                        element,
                        ..
                    } if at.y == y && at.x < rect.right() => {
                        Some((at.x, text.clone(), *class, element.clone()))
                    }
                    _ => None,
                })
                .collect()
        };
        assert_eq!(
            text_at(1),
            vec![(2, "Sign in".to_string(), StyleClass::Text, None)]
        );
        assert_eq!(
            text_at(2),
            vec![(2, "Email".to_string(), StyleClass::Text, None)]
        );
        assert_eq!(
            text_at(3),
            vec![(
                2,
                "[____________]".to_string(),
                StyleClass::Widget(WidgetKind::Input),
                Some("ann:email".to_string()),
            )]
        );
        assert_eq!(
            text_at(4),
            vec![(
                2,
                "[ Sign in ]".to_string(),
                StyleClass::Widget(WidgetKind::Button),
                Some("ann:submit".to_string()),
            )]
        );

        let gutters: Vec<_> = l
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text {
                    at,
                    text,
                    class,
                    element,
                } if text.starts_with('◀') => {
                    Some((at.x, at.y, text.clone(), *class, element.clone()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            gutters,
            vec![
                (
                    19,
                    3,
                    "◀ Email  [AC1]".to_string(),
                    StyleClass::Text,
                    Some("ann:email".to_string()),
                ),
                (
                    19,
                    4,
                    "◀ Sign in  [AC2, R-STY-001]".to_string(),
                    StyleClass::Text,
                    Some("ann:submit".to_string()),
                ),
            ]
        );
        assert!(l.legend.iter().all(|line| line.tag != "AC9"));

        let unicode = render_text(&l, Charset::Unicode);
        assert_eq!(
            unicode.text,
            "\
Sign in
┌─ Login ────────┐
│ Sign in        │
│ Email          │
│ [____________] │ ◀ Email  [AC1]
│ [ Sign in ]    │ ◀ Sign in  [AC2, R-STY-001]
└────────────────┘

Legend
  AC1       The user signs in with email
  AC2       Wrong password shows an error
  R-STY-001 Primary button submits the form
"
        );
        let ascii = render_text(&l, Charset::Ascii);
        assert_eq!(
            ascii.text,
            "\
Sign in
+- Login --------+
| Sign in        |
| Email          |
| [____________] | < Email  [AC1]
| [ Sign in ]    | < Sign in  [AC2, R-STY-001]
+----------------+

Legend
  AC1       The user signs in with email
  AC2       Wrong password shows an error
  R-STY-001 Primary button submits the form
"
        );
    }

    #[test]
    fn wide_screen_lists_annotations() {
        let field: String = format!("[{}]", "_".repeat(68));
        assert_eq!(field.chars().count(), 70);
        let w = screen(
            "Reset",
            &[
                "Reset the password on this account",
                &field,
                "[ Send link ]",
            ],
            vec![
                ann("send", 2, "Send", &["AC2"]),
                ann("email", 1, "Email", &["AC1"]),
                ann("ghost", 20, "Missing", &["AC9"]),
            ],
        );
        let l = layout("reset", "Reset password", &w, &LayoutOpts::default());
        assert_eq!(l.form, Form::Full);
        assert_eq!(
            l.note.as_deref(),
            Some("annotations listed below: too wide for the gutter")
        );
        assert_eq!(l.title, "Reset password");
        let rect = frame(&l.items);
        assert_eq!(rect.w, 76);
        assert_eq!(l.height, 3 + 2 + 1 + 2);
        assert_elements(&l, "reset");

        let markers: Vec<_> = l
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text {
                    at, text, element, ..
                } if at.x >= rect.right().saturating_sub(2)
                    && at.y > 0
                    && at.y < rect.bottom() - 1 =>
                {
                    Some((at.x, at.y, text.clone(), element.clone()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            markers,
            vec![
                (74, 2, "①".to_string(), Some("ann:email".to_string())),
                (74, 3, "②".to_string(), Some("ann:send".to_string())),
            ]
        );
        assert!(l.items.iter().all(|item| match item {
            Item::Text { text, .. } => !text.contains('◀'),
            _ => true,
        }));
        assert!(l.legend.iter().all(|line| line.tag != "AC9"));
        let at = |x: u16, y: u16| -> (Option<String>, String) {
            l.items
                .iter()
                .find_map(|item| match item {
                    Item::Text {
                        at, text, element, ..
                    } if at.x == x && at.y == y => Some((element.clone(), text.clone())),
                    _ => None,
                })
                .expect("text")
        };
        assert_eq!(
            at(2, 1),
            (None, "Reset the password on this account".to_string())
        );
        assert_eq!(at(2, 2), (Some("ann:email".to_string()), field.clone()));
        assert_eq!(
            at(2, 3),
            (Some("ann:send".to_string()), "[ Send link ]".to_string())
        );
        assert_eq!(
            at(0, 6),
            (Some("ann:email".to_string()), "①  Email  [AC1]".to_string())
        );
        assert_eq!(
            at(0, 7),
            (Some("ann:send".to_string()), "②  Send  [AC2]".to_string())
        );

        let rendered = render_text(&l, Charset::Unicode);
        assert_eq!(
            rendered.text,
            "\
Reset password
(annotations listed below: too wide for the gutter)
┌─ Reset ──────────────────────────────────────────────────────────────────┐
│ Reset the password on this account                                       │
│ [____________________________________________________________________]  ①│
│ [ Send link ]                                                           ②│
└──────────────────────────────────────────────────────────────────────────┘

①  Email  [AC1]
②  Send  [AC2]

Legend
  AC2 (not found)
  AC1 (not found)
"
        );
    }

    #[test]
    fn several_annotations_spill_or_join() {
        let w = screen(
            "List",
            &["One", "Two", "Three"],
            vec![
                ann("a", 0, "First", &["AC1"]),
                ann("b", 0, "Second", &["AC2"]),
                ann("c", 2, "Third", &["AC3"]),
            ],
        );
        let l = layout("list", "List", &w, &LayoutOpts::default());
        assert_eq!(l.note, None);
        let gutters: Vec<_> = l
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text {
                    at, text, element, ..
                } if text.starts_with('◀') => Some((at.y, text.clone(), element.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(
            gutters,
            vec![
                (1, "◀ First  [AC1]".to_string(), Some("ann:a".to_string())),
                (2, "◀ Second  [AC2]".to_string(), Some("ann:b".to_string())),
                (3, "◀ Third  [AC3]".to_string(), Some("ann:c".to_string())),
            ]
        );
        let drawn = render_text(&l, Charset::Unicode).text;
        let row = |needle: &str| -> String {
            drawn
                .lines()
                .find(|line| line.contains(needle))
                .unwrap_or("")
                .to_string()
        };
        assert!(!row("│ One").contains("◀ Second"), "{drawn}");
        assert!(row("│ Two").contains("◀ Second  [AC2]"), "{drawn}");
        assert!(row("│ Three").contains("◀ Third  [AC3]"), "{drawn}");

        // The next row has its own annotation, so the extra one joins the row.
        let w = screen(
            "List",
            &["One", "Two", "Three"],
            vec![
                ann("a", 0, "First", &["AC1"]),
                ann("b", 0, "Second", &["AC2"]),
                ann("c", 1, "Third", &["AC3"]),
            ],
        );
        let l = layout("list", "List", &w, &LayoutOpts::default());
        let gutters: Vec<_> = l
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text { at, text, .. } if text.starts_with('◀') => {
                    Some((at.x, at.y, text.clone()))
                }
                _ => None,
            })
            .collect();
        let rect = frame(&l.items);
        assert_eq!(
            gutters,
            vec![
                (rect.right() + 1, 1, "◀ First  [AC1]".to_string()),
                (
                    rect.right() + 1 + text::width("◀ First  [AC1]") + 2,
                    1,
                    "◀ Second  [AC2]".to_string(),
                ),
                (rect.right() + 1, 2, "◀ Third  [AC3]".to_string()),
            ]
        );
        let drawn = render_text(&l, Charset::Unicode).text;
        assert!(drawn.contains("◀ First  [AC1]  ◀ Second  [AC2]"), "{drawn}");
    }

    #[test]
    fn annotated_spans_use_the_first_id_and_out_of_range_is_skipped() {
        let w = screen(
            "S",
            &["A [x] {n}", "plain", "tail"],
            vec![
                ann("late", 0, "Later", &["AC2"]),
                ann("box", 0, "Box", &["AC1"]),
                ann("nope", 5, "Gone", &["AC9"]),
            ],
        );
        let l = layout("s", "T", &w, &LayoutOpts::default());
        assert!(l.note.is_none());
        assert!(l.legend.iter().all(|line| line.tag != "AC9"));
        let spans: Vec<_> = l
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text {
                    at, element, class, ..
                } if at.y == 1 && at.x <= 8 => Some((at.x, element.clone(), *class)),
                _ => None,
            })
            .collect();
        assert_eq!(
            spans,
            vec![
                (2, Some("ann:late".to_string()), StyleClass::Text),
                (
                    4,
                    Some("ann:late".to_string()),
                    StyleClass::Widget(WidgetKind::Checkbox)
                ),
                (7, Some("ann:late".to_string()), StyleClass::Text),
                (
                    8,
                    Some("ann:late".to_string()),
                    StyleClass::Widget(WidgetKind::Value)
                ),
            ]
        );
        assert!(l.items.iter().any(|item| matches!(
            item,
            Item::Text { text, element, .. } if text == "plain" && element.is_none()
        )));
    }

    #[test]
    fn gutter_fits_exactly_and_lists_one_column_over() {
        let w = screen(
            "S",
            &["abcd", "efgh", "ijkl"],
            vec![ann("z", 0, "Z", &["AC1"])],
        );
        let gutter = "◀ Z  [AC1]";
        let frame_w = 8u16;
        let needed = frame_w + 1 + text::width(gutter);
        let fit = layout("s", "S", &w, &opts_with(needed, &[]));
        assert_eq!(fit.note, None);
        assert!(
            fit.items
                .iter()
                .any(|item| matches!(item, Item::Text { text, .. } if text.starts_with('◀')))
        );

        let over = layout("s", "S", &w, &opts_with(needed - 1, &[]));
        assert_eq!(
            over.note.as_deref(),
            Some("annotations listed below: too wide for the gutter")
        );
        assert_eq!(over.form, Form::Full);
        assert!(
            over.items
                .iter()
                .any(|item| matches!(item, Item::Text { text, .. } if text == "①"))
        );
    }
}
