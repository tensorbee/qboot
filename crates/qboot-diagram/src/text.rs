//! Text rendering (spec/07 §3): the `.txt` files the model reads and G7 checks.
//!
//! Drawing conventions every layout follows:
//! - A box's `rect` includes its border. The title is centred on row `y + 1`;
//!   tag lines (see [`tag_lines`]) follow on rows `y + 2 …`. Actors have no box:
//!   `◉ title` on row `y + 1`, tags below.
//! - Frames and groups print their label in the top border at column `x + 2`.
//! - An edge path starts and ends on cells just outside a box, next to a border
//!   cell; the head is drawn on the last point.

use crate::geom::{GridPoint, GridRect, Head, Item, Layout, Shape, Tag};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Charset {
    #[default]
    Unicode,
    Ascii,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextRender {
    pub text: String,
    /// The widest line, in characters (G7 compares it with `file_width`).
    pub width: u16,
    pub lines: u16,
}

/// Display width: one cell per character (box drawing and the symbols used
/// here are single-width in monospace fonts).
pub fn width(s: &str) -> u16 {
    u16::try_from(s.chars().count()).unwrap_or(u16::MAX)
}

/// Tags printed inside a box: comma-separated, wrapped to `inner` columns.
pub fn tag_lines(tags: &[Tag], inner: u16) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for t in tags {
        match lines.last_mut() {
            Some(line) if width(line) + 2 + width(&t.text) <= inner => {
                line.push_str(", ");
                line.push_str(&t.text);
            }
            _ => lines.push(t.text.clone()),
        }
    }
    lines
}

/// The compact form's count badge: `+3`.
pub fn tag_badge(tags: &[Tag]) -> Option<String> {
    (!tags.is_empty()).then(|| format!("+{}", tags.len()))
}

struct Glyphs {
    h: char,
    v: char,
    dh: char,
    dv: char,
    corner: [char; 4],
    round: [char; 4],
    double: [char; 6],
    store_top: [char; 3],
    actor: &'static str,
    head: [char; 4],
    open_head: [char; 4],
}

const UNICODE: Glyphs = Glyphs {
    h: '─',
    v: '│',
    dh: '┄',
    dv: '┆',
    corner: ['┌', '┐', '└', '┘'],
    round: ['╭', '╮', '╰', '╯'],
    double: ['╔', '╗', '╚', '╝', '═', '║'],
    store_top: ['╒', '═', '╕'],
    actor: "◉",
    head: ['▶', '◀', '▼', '▲'],
    open_head: ['▷', '◁', '▽', '△'],
};

const ASCII: Glyphs = Glyphs {
    h: '-',
    v: '|',
    dh: '-',
    dv: ':',
    corner: ['+', '+', '+', '+'],
    round: ['+', '+', '+', '+'],
    double: ['+', '+', '+', '+', '=', '|'],
    store_top: ['+', '=', '+'],
    actor: "(o)",
    head: ['>', '<', 'v', '^'],
    open_head: ['>', '<', 'v', '^'],
};

struct Canvas {
    cells: Vec<Vec<char>>,
}

impl Canvas {
    fn new(w: u16, h: u16) -> Canvas {
        Canvas {
            cells: vec![vec![' '; usize::from(w)]; usize::from(h)],
        }
    }

    fn put(&mut self, x: u16, y: u16, c: char) {
        let y = usize::from(y);
        let x = usize::from(x);
        if y >= self.cells.len() {
            self.cells.resize(y + 1, Vec::new());
        }
        let row = &mut self.cells[y];
        if x >= row.len() {
            row.resize(x + 1, ' ');
        }
        row[x] = c;
    }

    fn text(&mut self, x: u16, y: u16, s: &str) {
        for (i, c) in s.chars().enumerate() {
            self.put(x + u16::try_from(i).unwrap_or(u16::MAX), y, c);
        }
    }

    fn finish(self) -> Vec<String> {
        let mut lines: Vec<String> = self
            .cells
            .into_iter()
            .map(|r| r.into_iter().collect::<String>().trim_end().to_string())
            .collect();
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        lines
    }
}

fn frame(c: &mut Canvas, r: &GridRect, corners: [char; 4], h: char, v: char, top: char) {
    if r.w < 2 || r.h < 2 {
        return;
    }
    let (x1, y1) = (r.right() - 1, r.bottom() - 1);
    for x in r.x + 1..x1 {
        c.put(x, r.y, top);
        c.put(x, y1, h);
    }
    for y in r.y + 1..y1 {
        c.put(r.x, y, v);
        c.put(x1, y, v);
    }
    c.put(r.x, r.y, corners[0]);
    c.put(x1, r.y, corners[1]);
    c.put(r.x, y1, corners[2]);
    c.put(x1, y1, corners[3]);
}

fn centred(c: &mut Canvas, r: &GridRect, y: u16, s: &str) {
    let inner = r.w.saturating_sub(2);
    let pad = inner.saturating_sub(width(s)) / 2;
    c.text(r.x + 1 + pad, y, s);
}

fn draw_box(
    c: &mut Canvas,
    g: &Glyphs,
    rect: &GridRect,
    shape: Shape,
    title: &str,
    tags: &[String],
) {
    match shape {
        Shape::Actor => {
            c.text(rect.x, rect.y + 1, &format!("{} {title}", g.actor));
            for (i, line) in tags.iter().enumerate() {
                c.text(rect.x + 2, rect.y + 2 + u16::try_from(i).unwrap_or(0), line);
            }
            return;
        }
        Shape::Rounded | Shape::Queue => frame(c, rect, g.round, g.h, g.v, g.h),
        Shape::Store => {
            frame(c, rect, g.round, g.h, g.v, g.store_top[1]);
            c.put(rect.x, rect.y, g.store_top[0]);
            c.put(rect.right() - 1, rect.y, g.store_top[2]);
        }
        Shape::Double => {
            let [a, b, cc, d, h, v] = g.double;
            frame(c, rect, [a, b, cc, d], h, v, h);
        }
        Shape::External | Shape::Participant | Shape::Entity | Shape::Frame => {
            frame(c, rect, g.corner, g.h, g.v, g.h)
        }
    }
    if shape == Shape::Queue {
        for x in rect.x + 1..rect.right().saturating_sub(1) {
            c.put(x, rect.bottom() - 1, g.double[4]);
        }
    }
    if shape == Shape::Frame {
        c.text(rect.x + 2, rect.y, &format!(" {title} "));
        return;
    }
    centred(c, rect, rect.y + 1, title);
    if shape == Shape::Entity && rect.h > 3 {
        // The title row is separated from the fields.
        let y = rect.y + 2;
        for x in rect.x + 1..rect.right() - 1 {
            c.put(x, y, g.h);
        }
        let (l, r) = if g.h == '─' {
            ('├', '┤')
        } else {
            ('+', '+')
        };
        c.put(rect.x, y, l);
        c.put(rect.right() - 1, y, r);
        return;
    }
    for (i, line) in tags.iter().enumerate() {
        centred(c, rect, rect.y + 2 + u16::try_from(i).unwrap_or(0), line);
    }
}

const L: u8 = 1;
const R: u8 = 2;
const U: u8 = 4;
const D: u8 = 8;

/// Line directions per cell, merged over every edge and lifeline, so shared
/// cells become junctions instead of one line erasing another.
#[derive(Default)]
struct Lines {
    cells: std::collections::BTreeMap<(u16, u16), (u8, bool)>,
}

impl Lines {
    fn add(&mut self, x: u16, y: u16, dirs: u8, dashed: bool) {
        let e = self.cells.entry((y, x)).or_insert((0, true));
        e.0 |= dirs;
        e.1 &= dashed;
    }

    fn path(&mut self, path: &[GridPoint], dashed: bool) {
        if path.len() == 1 {
            self.add(path[0].x, path[0].y, L | R, dashed);
        }
        for w in path.windows(2) {
            let (a, b) = (w[0], w[1]);
            if a.y == b.y {
                let (lo, hi) = (a.x.min(b.x), a.x.max(b.x));
                for x in lo..=hi {
                    let mut d = 0;
                    if x > lo {
                        d |= L;
                    }
                    if x < hi {
                        d |= R;
                    }
                    self.add(x, a.y, if lo == hi { L | R } else { d }, dashed);
                }
            } else {
                let (lo, hi) = (a.y.min(b.y), a.y.max(b.y));
                for y in lo..=hi {
                    let mut d = 0;
                    if y > lo {
                        d |= U;
                    }
                    if y < hi {
                        d |= D;
                    }
                    self.add(a.x, y, if lo == hi { U | D } else { d }, dashed);
                }
            }
        }
    }

    fn draw(&self, c: &mut Canvas, g: &Glyphs) {
        for (&(y, x), &(d, dashed)) in &self.cells {
            let glyph = if g.h == '-' {
                // ASCII: straight runs keep their character, anything else is `+`.
                match d {
                    _ if d & (U | D) == 0 => g_line(g, true, dashed),
                    _ if d & (L | R) == 0 => g_line(g, false, dashed),
                    _ => '+',
                }
            } else {
                match d {
                    _ if d & (U | D) == 0 => g_line(g, true, dashed),
                    _ if d & (L | R) == 0 => g_line(g, false, dashed),
                    x if x == R | D => '┌',
                    x if x == L | D => '┐',
                    x if x == R | U => '└',
                    x if x == L | U => '┘',
                    x if x == L | R | D => '┬',
                    x if x == L | R | U => '┴',
                    x if x == U | D | R => '├',
                    x if x == U | D | L => '┤',
                    _ => '┼',
                }
            };
            c.put(x, y, glyph);
        }
    }
}

fn g_line(g: &Glyphs, horizontal: bool, dashed: bool) -> char {
    match (horizontal, dashed) {
        (true, false) => g.h,
        (true, true) => g.dh,
        (false, false) => g.v,
        (false, true) => g.dv,
    }
}

fn draw_head(c: &mut Canvas, g: &Glyphs, path: &[GridPoint], head: Head) {
    if head == Head::None || path.len() < 2 {
        return;
    }
    let (a, b) = (path[path.len() - 2], path[path.len() - 1]);
    let heads = if head == Head::Open {
        g.open_head
    } else {
        g.head
    };
    let glyph = if b.x > a.x {
        heads[0]
    } else if b.x < a.x {
        heads[1]
    } else if b.y > a.y {
        heads[2]
    } else {
        heads[3]
    };
    c.put(b.x, b.y, glyph);
}

/// Draw the layout and its legend as plain text.
pub fn render_text(l: &Layout, charset: Charset) -> TextRender {
    let g = match charset {
        Charset::Unicode => &UNICODE,
        Charset::Ascii => &ASCII,
    };
    let mut c = Canvas::new(l.width, l.height);
    // Groups first, then boxes, lifelines, edges, and free text on top.
    for item in &l.items {
        if let Item::Group { rect, label, .. } = item {
            frame(&mut c, rect, g.corner, g.dh, g.dv, g.dh);
            c.text(rect.x + 2, rect.y, &format!(" {label} "));
        }
    }
    for item in &l.items {
        if let Item::Box {
            rect,
            shape,
            title,
            tags,
            ..
        } = item
        {
            // Actors have no border: tags start at column 2 (see `node_size`).
            let inner = if *shape == Shape::Actor {
                rect.w.saturating_sub(2)
            } else {
                rect.w.saturating_sub(4)
            };
            let lines = match l.form {
                crate::geom::Form::Full => tag_lines(tags, inner),
                _ => tag_badge(tags).into_iter().collect(),
            };
            draw_box(&mut c, g, rect, *shape, title, &lines);
        }
    }
    let mut lines = Lines::default();
    for item in &l.items {
        match item {
            Item::Lifeline { x, y0, y1, .. } => {
                lines.path(&[GridPoint::new(*x, *y0), GridPoint::new(*x, *y1)], false);
            }
            Item::Edge { path, dashed, .. } => lines.path(path, *dashed),
            _ => {}
        }
    }
    lines.draw(&mut c, g);
    for item in &l.items {
        if let Item::Edge { path, head, .. } = item {
            draw_head(&mut c, g, path, *head);
        }
    }
    // Labels after every line, so a later edge never cuts through one.
    for item in &l.items {
        if let Item::Edge {
            label: Some(label), ..
        } = item
        {
            c.text(label.at.x, label.at.y, &label.text);
        }
    }
    for item in &l.items {
        if let Item::Text { at, text, .. } = item {
            let text = if charset == Charset::Ascii {
                ascii(text)
            } else {
                text.clone()
            };
            c.text(at.x, at.y, &text);
        }
    }
    let mut lines = Vec::new();
    lines.push(l.title.clone());
    if let Some(note) = &l.note {
        lines.push(format!("({note})"));
    }
    lines.extend(c.finish());
    if !l.legend.is_empty() {
        lines.push(String::new());
        lines.push("Legend".into());
        let tag_w = l.legend.iter().map(|x| width(&x.tag)).max().unwrap_or(0);
        for x in &l.legend {
            let mut line = format!("  {:<w$} {}", x.tag, x.text, w = usize::from(tag_w));
            if x.open {
                line.push_str(if charset == Charset::Ascii {
                    "  < open"
                } else {
                    "  ◀ open"
                });
            }
            lines.push(line);
        }
    }
    if charset == Charset::Ascii {
        for line in &mut lines {
            *line = ascii(line);
        }
    }
    let text_width = lines.iter().map(|s| width(s)).max().unwrap_or(0);
    TextRender {
        width: text_width,
        lines: u16::try_from(lines.len()).unwrap_or(u16::MAX),
        text: lines.join("\n") + "\n",
    }
}

/// Replace the Unicode symbols free text may carry (wireframe gutters, markers).
fn ascii(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '◀' => '<',
            '▶' | '▷' => '>',
            '▼' => 'v',
            '▲' => '^',
            '●' => '*',
            '◉' => 'o',
            '─' | '═' | '┄' => '-',
            '│' | '║' | '┆' => '|',
            '①'..='⑳' => '#',
            c if c.is_ascii() => c,
            _ => '?',
        })
        .collect()
}
