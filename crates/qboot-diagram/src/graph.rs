//! The layered graph layout (spec/07 §4.1), shared by `graph`, `state` and `er`
//! diagrams. Simplified Sugiyama:
//! 1. break cycles (DFS in declaration order; back edges are laid out reversed),
//! 2. layers by longest path from the sources,
//! 3. long edges get one dummy slot per skipped layer,
//! 4. groups get their own band so members stay together and group frames
//!    never contain other boxes; slots are ordered by barycenter (4 sweeps),
//! 5. orthogonal routing in the channels between layers: every box side has
//!    its own port rows (two apart), every channel segment its own track, and
//!    labels sit in a zone reserved before the tracks.

use crate::geom::{Form, GridPoint, GridRect, Head, Item, Label, Layout, Shape, StyleClass, Tag};
use crate::text::{tag_badge, tag_lines, width};

/// Tag lines are wrapped to this many columns inside a box.
const TAG_WRAP: u16 = 22;

#[derive(Debug, Clone)]
pub struct GNode {
    pub element: String,
    pub title: String,
    pub shape: Shape,
    pub tags: Vec<Tag>,
    /// Extra rows printed under the title (ER fields): (text, element).
    pub rows: Vec<(String, String)>,
    pub group: Option<usize>,
    /// Printed just left of the box (`●` before an initial state).
    pub marker: Option<String>,
}

#[derive(Debug, Clone)]
pub struct GEdge {
    pub element: String,
    pub from: usize,
    pub to: usize,
    pub label: Option<String>,
    pub tags: Vec<Tag>,
    pub head: Head,
    pub dashed: bool,
}

#[derive(Debug, Clone)]
pub struct GGroup {
    pub element: String,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct GInput {
    pub title: String,
    /// Layers left→right (`true`) or top→bottom.
    pub lr: bool,
    pub form: Form,
    pub nodes: Vec<GNode>,
    pub edges: Vec<GEdge>,
    pub groups: Vec<GGroup>,
}

/// One position in a layer: a node or the dummy of a long edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Node(usize),
    Dummy { edge: usize, k: usize },
}

/// A segment of an edge between two adjacent layers.
#[derive(Debug, Clone, Copy)]
struct Seg {
    edge: usize,
    from: Slot,
    to: Slot,
    /// First segment of the edge (carries the label).
    first: bool,
}

fn node_size(n: &GNode, form: Form, min_ports: u16) -> (u16, u16) {
    if n.shape == Shape::Actor {
        let tag_w: u16 = match form {
            Form::Full => tag_lines(&n.tags, TAG_WRAP)
                .iter()
                .map(|t| width(t))
                .max()
                .unwrap_or(0),
            _ => tag_badge(&n.tags).map_or(0, |b| width(&b)),
        };
        let w = (width(&n.title) + 2).max(tag_w + 2);
        // Tags are drawn from column 2, so they wrap at `w - 2` (text.rs).
        let lines = match form {
            Form::Full => tag_lines(&n.tags, w - 2).len(),
            _ => usize::from(!n.tags.is_empty()),
        };
        let h = 2 + u16::try_from(lines).unwrap_or(u16::MAX);
        return (w, h.max(2 * min_ports + 1));
    }
    let tag_text: Vec<String> = match form {
        Form::Full => tag_lines(&n.tags, TAG_WRAP),
        _ => tag_badge(&n.tags).into_iter().collect(),
    };
    let rows_w = n.rows.iter().map(|(t, _)| width(t)).max().unwrap_or(0);
    let inner = width(&n.title)
        .max(tag_text.iter().map(|t| width(t)).max().unwrap_or(0))
        .max(rows_w);
    // Height from the tags as drawn: wrapped to the box's final inner width.
    let drawn = match form {
        Form::Full => tag_lines(&n.tags, inner).len(),
        _ => tag_text.len(),
    };
    let body = if n.rows.is_empty() {
        u16::try_from(drawn).unwrap_or(0)
    } else {
        // Separator row, then the fields; tags go to the legend.
        1 + u16::try_from(n.rows.len()).unwrap_or(0)
    };
    (inner + 4, (3 + body).max(2 * min_ports + 1))
}

/// DFS in declaration order; returns which edges are back edges.
fn back_edges(n: usize, edges: &[GEdge]) -> Vec<bool> {
    let mut back = vec![false; edges.len()];
    let mut state = vec![0u8; n]; // 0 new, 1 on stack, 2 done
    fn visit(v: usize, edges: &[GEdge], state: &mut [u8], back: &mut [bool]) {
        state[v] = 1;
        for (i, e) in edges.iter().enumerate() {
            if e.from != v || e.from == e.to {
                continue;
            }
            match state[e.to] {
                0 => visit(e.to, edges, state, back),
                1 => back[i] = true,
                _ => {}
            }
        }
        state[v] = 2;
    }
    for v in 0..n {
        if state[v] == 0 {
            visit(v, edges, &mut state, &mut back);
        }
    }
    back
}

/// Longest path from the sources over the acyclic orientation.
fn layers(n: usize, dag: &[(usize, usize)]) -> Vec<usize> {
    let mut layer = vec![0usize; n];
    // n passes suffice for an acyclic graph of n nodes.
    for _ in 0..n {
        let mut changed = false;
        for &(a, b) in dag {
            if layer[b] < layer[a] + 1 {
                layer[b] = layer[a] + 1;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    layer
}

pub fn layout(g: &GInput) -> Layout {
    let n = g.nodes.len();
    let back = back_edges(n, &g.edges);
    // Oriented endpoints (from the lower layer to the higher) per edge.
    let oriented: Vec<(usize, usize)> = g
        .edges
        .iter()
        .zip(&back)
        .map(|(e, &b)| if b { (e.to, e.from) } else { (e.from, e.to) })
        .collect();
    let dag: Vec<(usize, usize)> = oriented.iter().copied().filter(|(a, b)| a != b).collect();
    let layer = layers(n, &dag);
    let depth = layer.iter().copied().max().unwrap_or(0) + 1;

    // Slots per layer, with dummies for long edges; chains of segments per edge.
    let mut slots: Vec<Vec<Slot>> = vec![Vec::new(); depth];
    for (v, &l) in layer.iter().enumerate() {
        slots[l].push(Slot::Node(v));
    }
    let mut segs: Vec<Seg> = Vec::new();
    for (i, &(a, b)) in oriented.iter().enumerate() {
        if a == b {
            continue;
        }
        let (la, lb) = (layer[a], layer[b]);
        let mut prev = Slot::Node(a);
        for (k, l) in (la + 1..lb).enumerate() {
            let d = Slot::Dummy { edge: i, k };
            slots[l].push(d);
            segs.push(Seg {
                edge: i,
                from: prev,
                to: d,
                first: k == 0,
            });
            prev = d;
        }
        segs.push(Seg {
            edge: i,
            from: prev,
            to: Slot::Node(b),
            first: lb == la + 1,
        });
    }

    // Bands: ungrouped nodes and dummies first, then one per group.
    let band_of = |s: &Slot| -> usize {
        match s {
            Slot::Node(v) => g.nodes[*v].group.map_or(0, |gi| gi + 1),
            Slot::Dummy { .. } => 0,
        }
    };
    let decl = |s: &Slot| -> f64 {
        match s {
            Slot::Node(v) => *v as f64,
            Slot::Dummy { edge, k } => n as f64 + (*edge as f64) * 0.01 + (*k as f64) * 0.0001,
        }
    };
    for layer_slots in &mut slots {
        layer_slots.sort_by(|a, b| {
            band_of(a)
                .cmp(&band_of(b))
                .then(decl(a).total_cmp(&decl(b)))
        });
    }
    // Barycenter ordering, 4 sweeps (down, up, down, up), within each band.
    for sweep in 0..4 {
        let down = sweep % 2 == 0;
        let order: Vec<usize> = if down {
            (1..depth).collect()
        } else {
            (0..depth.saturating_sub(1)).rev().collect()
        };
        for l in order {
            let neighbour_layer = if down { l - 1 } else { l + 1 };
            let pos = |s: &Slot| slots[neighbour_layer].iter().position(|x| x == s);
            let mut keyed: Vec<(usize, f64, f64, Slot)> = slots[l]
                .iter()
                .map(|s| {
                    let mut sum = 0.0;
                    let mut count = 0.0;
                    for seg in &segs {
                        let other = if down && seg.to == *s {
                            Some(seg.from)
                        } else if !down && seg.from == *s {
                            Some(seg.to)
                        } else {
                            None
                        };
                        if let Some(p) = other.and_then(|o| pos(&o)) {
                            sum += p as f64;
                            count += 1.0;
                        }
                    }
                    let bary = if count > 0.0 { sum / count } else { f64::MAX };
                    (band_of(s), bary, decl(s), *s)
                })
                .collect();
            keyed.sort_by(|a, b| {
                a.0.cmp(&b.0)
                    .then(a.1.total_cmp(&b.1))
                    .then(a.2.total_cmp(&b.2))
            });
            slots[l] = keyed.into_iter().map(|k| k.3).collect();
        }
    }

    // Ports needed per node side: outgoing and incoming segments (LR: right
    // and left; TB: bottom and top). Back edges leave and enter the other way
    // round, but their segments are oriented, so counting segments is enough.
    let mut outs = vec![0u16; n];
    let mut ins = vec![0u16; n];
    for seg in &segs {
        if let Slot::Node(v) = seg.from {
            outs[v] += 1;
        }
        if let Slot::Node(v) = seg.to {
            ins[v] += 1;
        }
    }
    let ports: Vec<u16> = outs.iter().zip(&ins).map(|(a, b)| *a.max(b)).collect();
    let sizes: Vec<(u16, u16)> = g
        .nodes
        .iter()
        .zip(&ports)
        .map(|(node, &p)| {
            let (w, h) = node_size(node, g.form, 0);
            if g.lr {
                (w, h.max(LR_STEP * p))
            } else {
                (w.max(TB_STEP * p + 3), h)
            }
        })
        .collect();

    if g.lr {
        layout_lr(g, &slots, &segs, &sizes, &back, &oriented)
    } else {
        layout_tb(g, &slots, &segs, &sizes, &back, &oriented)
    }
}

fn label_of(g: &GInput, e: usize) -> (String, Vec<Tag>) {
    let edge = &g.edges[e];
    let tags = match g.form {
        Form::Full => edge.tags.clone(),
        _ => tag_badge(&edge.tags)
            .map(|b| {
                vec![Tag {
                    text: b,
                    open: edge.tags.iter().any(|t| t.open),
                }]
            })
            .unwrap_or_default(),
    };
    (edge.label.clone().unwrap_or_default(), tags)
}

/// Width of a label with its tags on the same row (TB, self-loops).
fn label_width(g: &GInput, e: usize) -> u16 {
    let (label, tags) = label_of(g, e);
    let tag_w: u16 = tags.iter().map(|t| width(&t.text) + 1).sum();
    let lw = width(&label);
    if lw == 0 && tag_w == 0 {
        0
    } else {
        lw + tag_w + 1
    }
}

/// Width of a label stacked over its tags (LR: label two rows above the line,
/// tags one row above, as in spec/07 §8).
fn stacked_width(g: &GInput, e: usize) -> u16 {
    let (label, tags) = label_of(g, e);
    let tag_w: u16 = tags
        .iter()
        .map(|t| width(&t.text) + 1)
        .sum::<u16>()
        .saturating_sub(1);
    width(&label).max(tag_w) + u16::from(!label.is_empty() || !tags.is_empty())
}

/// Where an edge's label text and its tags go.
#[derive(Debug, Clone)]
struct LabelPlan {
    at: GridPoint,
    text: String,
    tags_at: GridPoint,
    tags: Vec<Tag>,
}

impl LabelPlan {
    /// Label and tags on one row.
    fn inline(at: GridPoint, mut text: String, tags: Vec<Tag>) -> LabelPlan {
        // The space before the tags is part of the label, so no line shows through.
        if !text.is_empty() && !tags.is_empty() {
            text.push(' ');
        }
        let tags_at = GridPoint::new(at.x + width(&text), at.y);
        LabelPlan {
            at,
            text,
            tags_at,
            tags,
        }
    }
}

/// Distinct port offsets along a side of `len` cells, `step` apart, centred.
fn port_offsets(count: usize, len: u16, step: u16) -> Vec<u16> {
    let count16 = u16::try_from(count).unwrap_or(u16::MAX);
    let span = (step * count16).saturating_sub(step - 1);
    let start = 1 + (len.saturating_sub(2).saturating_sub(span)) / 2;
    (0..count16).map(|i| start + step * i).collect()
}

/// LR ports are three rows apart: the label and tag rows of each fit above it.
const LR_STEP: u16 = 3;
/// TB ports are two columns apart.
const TB_STEP: u16 = 2;

/// Entry ports of one channel: each target box's incoming lines get distinct
/// positions that avoid every exit position of the channel, so an incoming
/// line never runs along an outgoing one (they only cross). A box's only
/// incoming line enters level with its source when that position is free.
fn assign_entries(
    chan: &[usize],
    segs: &[Seg],
    exit: &[u16],
    entry: &mut [u16],
    interior: impl Fn(usize) -> (u16, u16),
) {
    let avoid: Vec<u16> = chan.iter().map(|&si| exit[si]).collect();
    let mut targets: Vec<usize> = chan
        .iter()
        .filter_map(|&si| match segs[si].to {
            Slot::Node(v) => Some(v),
            Slot::Dummy { .. } => None,
        })
        .collect();
    targets.sort_unstable();
    targets.dedup();
    for v in targets {
        let mut mine: Vec<usize> = chan
            .iter()
            .copied()
            .filter(|&si| segs[si].to == Slot::Node(v))
            .collect();
        let (lo, hi) = interior(v);
        let single = mine.len() == 1;
        let want: Vec<(usize, u16)> = mine
            .iter()
            .map(|&si| {
                let w = if single && exit[si] >= lo && exit[si] <= hi {
                    exit[si]
                } else {
                    entry[si]
                };
                (si, w)
            })
            .collect();
        mine.sort_by_key(|&si| {
            (
                want.iter().find(|(x, _)| *x == si).map_or(0, |(_, w)| *w),
                si,
            )
        });
        let mut last: Option<u16> = None;
        for si in mine {
            let want = want
                .iter()
                .find(|(x, _)| *x == si)
                .map_or(entry[si], |(_, w)| *w);
            let best = (lo..=hi)
                .filter(|&p| last.is_none_or(|l| p > l))
                .filter(|&p| p == exit[si] || !avoid.contains(&p))
                .min_by_key(|&p| (p.abs_diff(want), p));
            if let Some(p) = best {
                entry[si] = p;
                last = Some(p);
            }
        }
    }
}

struct Built {
    items: Vec<Item>,
    rects: Vec<GridRect>,
    width: u16,
    height: u16,
}

fn finish(
    g: &GInput,
    mut b: Built,
    paths: Vec<Vec<GridPoint>>,
    back: &[bool],
    labels: Vec<Option<LabelPlan>>,
) -> Layout {
    let mut items = Vec::new();
    // Groups: around their members, label in the top border.
    for (gi, group) in g.groups.iter().enumerate() {
        let members: Vec<&GridRect> = g
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, nd)| nd.group == Some(gi))
            .map(|(v, _)| &b.rects[v])
            .collect();
        if members.is_empty() {
            continue;
        }
        let x0 = members
            .iter()
            .map(|r| r.x)
            .min()
            .unwrap_or(0)
            .saturating_sub(2);
        let y0 = members
            .iter()
            .map(|r| r.y)
            .min()
            .unwrap_or(0)
            .saturating_sub(2);
        let x1 = members.iter().map(|r| r.right()).max().unwrap_or(0) + 2;
        let y1 = members.iter().map(|r| r.bottom()).max().unwrap_or(0) + 1;
        let w = (x1 - x0).max(width(&group.label) + 6);
        items.push(Item::Group {
            element: group.element.clone(),
            rect: GridRect::new(x0, y0, w, y1 - y0),
            label: group.label.clone(),
        });
        b.width = b.width.max(x0 + w);
        b.height = b.height.max(y1);
    }
    items.append(&mut b.items);
    for (i, path) in paths.into_iter().enumerate() {
        let e = &g.edges[i];
        let mut path = path;
        if back[i] {
            path.reverse();
        }
        let label = labels[i]
            .as_ref()
            .map(|p| Label {
                at: p.at,
                text: p.text.clone(),
            })
            .filter(|l| !l.text.is_empty());
        items.push(Item::Edge {
            element: e.element.clone(),
            path,
            head: e.head,
            dashed: e.dashed,
            label,
        });
        if let Some(plan) = &labels[i] {
            b.width = b.width.max(plan.at.x + width(&plan.text));
            let mut x = plan.tags_at.x;
            for t in &plan.tags {
                items.push(Item::Text {
                    element: Some(e.element.clone()),
                    at: GridPoint::new(x, plan.tags_at.y),
                    text: t.text.clone(),
                    class: if t.open {
                        StyleClass::TagOpen
                    } else {
                        StyleClass::Tag
                    },
                });
                x += width(&t.text) + 1;
            }
            b.width = b.width.max(x);
        }
    }
    let mut l = Layout {
        title: g.title.clone(),
        width: b.width,
        height: b.height,
        items,
        legend: Vec::new(),
        form: g.form,
        note: None,
    };
    trim(&mut l);
    l
}

/// Move everything up and left so the first row and column are used.
pub fn trim(l: &mut Layout) {
    let mut min_x = u16::MAX;
    let mut min_y = u16::MAX;
    for item in &l.items {
        let (x, y) = match item {
            Item::Box { rect, .. } | Item::Group { rect, .. } => (rect.x, rect.y),
            Item::Edge { path, label, .. } => {
                let px = path.iter().map(|p| p.x).min().unwrap_or(u16::MAX);
                let py = path.iter().map(|p| p.y).min().unwrap_or(u16::MAX);
                let (lx, ly) = label
                    .as_ref()
                    .map_or((u16::MAX, u16::MAX), |l| (l.at.x, l.at.y));
                (px.min(lx), py.min(ly))
            }
            Item::Lifeline { x, y0, .. } => (*x, *y0),
            Item::Text { at, .. } => (at.x, at.y),
        };
        min_x = min_x.min(x);
        min_y = min_y.min(y);
    }
    if min_x == u16::MAX || (min_x == 0 && min_y == 0) {
        return;
    }
    let (dx, dy) = (min_x, min_y);
    let mv = |p: &mut GridPoint| {
        p.x -= dx;
        p.y -= dy;
    };
    for item in &mut l.items {
        match item {
            Item::Box { rect, .. } | Item::Group { rect, .. } => {
                rect.x -= dx;
                rect.y -= dy;
            }
            Item::Edge { path, label, .. } => {
                path.iter_mut().for_each(mv);
                if let Some(label) = label {
                    mv(&mut label.at);
                }
            }
            Item::Lifeline { x, y0, y1, .. } => {
                *x -= dx;
                *y0 -= dy;
                *y1 -= dy;
            }
            Item::Text { at, .. } => mv(at),
        }
    }
    l.width = l.width.saturating_sub(dx);
    l.height = l.height.saturating_sub(dy);
}

/// The box items of the nodes (and their markers and rows).
fn boxes(g: &GInput, rects: &[GridRect]) -> Vec<Item> {
    let mut items = Vec::new();
    for (v, node) in g.nodes.iter().enumerate() {
        let r = rects[v];
        items.push(Item::Box {
            element: node.element.clone(),
            rect: r,
            shape: node.shape,
            title: node.title.clone(),
            tags: if node.rows.is_empty() {
                node.tags.clone()
            } else {
                Vec::new()
            },
        });
        if let Some(m) = &node.marker {
            items.push(Item::Text {
                element: Some(node.element.clone()),
                at: GridPoint::new(r.x.saturating_sub(width(m) + 1), r.y + 1),
                text: m.clone(),
                class: StyleClass::Text,
            });
        }
        for (i, (text, element)) in node.rows.iter().enumerate() {
            items.push(Item::Text {
                element: Some(element.clone()),
                at: GridPoint::new(r.x + 2, r.y + 3 + u16::try_from(i).unwrap_or(0)),
                text: text.clone(),
                class: StyleClass::Text,
            });
        }
    }
    items
}

#[allow(clippy::too_many_lines)]
fn layout_lr(
    g: &GInput,
    slots: &[Vec<Slot>],
    segs: &[Seg],
    sizes: &[(u16, u16)],
    back: &[bool],
    _oriented: &[(usize, usize)],
) -> Layout {
    let depth = slots.len();
    let bands = g.groups.len() + 1;
    // Band heights: the tallest stack of a band over all layers.
    let slot_h = |s: &Slot| match s {
        Slot::Node(v) => sizes[*v].1,
        Slot::Dummy { .. } => 1,
    };
    let band_of = |s: &Slot| match s {
        Slot::Node(v) => g.nodes[*v].group.map_or(0, |gi| gi + 1),
        Slot::Dummy { .. } => 0,
    };
    let top = 2u16;
    // Column widths and channel widths.
    let col_w: Vec<u16> = slots
        .iter()
        .map(|layer| {
            layer
                .iter()
                .map(|s| match s {
                    Slot::Node(v) => sizes[*v].0,
                    Slot::Dummy { .. } => 1,
                })
                .max()
                .unwrap_or(1)
        })
        .collect();
    let channel_segs: Vec<Vec<usize>> = (0..depth.saturating_sub(1))
        .map(|l| {
            segs.iter()
                .enumerate()
                .filter(|(_, s)| slots[l].contains(&s.from))
                .map(|(i, _)| i)
                .collect()
        })
        .collect();
    let has_marker = g.nodes.iter().any(|n| n.marker.is_some());
    let mut col_x = vec![0u16; depth];
    let mut x = if has_marker { 2 } else { 0 };
    let mut zone_x = vec![0u16; depth];
    let mut track_x0 = vec![0u16; depth];
    for l in 0..depth {
        col_x[l] = x;
        x += col_w[l];
        if l + 1 < depth {
            let label_w = channel_segs[l]
                .iter()
                .filter(|&&si| segs[si].first)
                .map(|&si| stacked_width(g, segs[si].edge))
                .max()
                .unwrap_or(0);
            zone_x[l] = x;
            track_x0[l] = x + 2 + label_w;
            let tracks = u16::try_from(channel_segs[l].len()).unwrap_or(0);
            // Next column starts after the tracks, a gap for the arrow head,
            // and room for the next layer's markers.
            x = track_x0[l] + tracks + 2 + if has_marker { 2 } else { 0 };
        }
    }
    let mut width = x + 1;

    // Slot rectangles, band by band: each slot as close as it can get to the
    // average height of its predecessors, so most lines run straight.
    let mut rects = vec![GridRect::new(0, 0, 0, 0); g.nodes.len()];
    let mut dummy_y: Vec<(Slot, u16)> = Vec::new();
    let mut y = top;
    for b in 0..bands {
        let grouped = b > 0;
        if grouped {
            y += 2;
        }
        let band_top = y;
        let mut band_bottom = band_top;
        for (l, layer) in slots.iter().enumerate() {
            let mut next_free = band_top;
            for s in layer.iter().filter(|s| band_of(s) == b) {
                let h = slot_h(s);
                let preds: Vec<u16> = segs
                    .iter()
                    .filter(|seg| seg.to == *s)
                    .map(|seg| other_y(seg.from, &rects, &dummy_y))
                    .collect();
                let want = if l > 0 && !preds.is_empty() {
                    let avg = preds.iter().map(|&p| u32::from(p)).sum::<u32>() / preds.len() as u32;
                    u16::try_from(avg).unwrap_or(0).saturating_sub(h / 2)
                } else {
                    band_top
                };
                let y = want.max(next_free);
                match s {
                    Slot::Node(v) => rects[*v] = GridRect::new(col_x[l], y, sizes[*v].0, h),
                    Slot::Dummy { .. } => dummy_y.push((*s, y)),
                }
                next_free = y + h + 2;
            }
            band_bottom = band_bottom.max(next_free);
        }
        y = band_bottom;
        if grouped {
            y += 1;
        }
    }
    let mut height = y;

    // Ports: outgoing on the right border, incoming on the left.
    let mut out_ports: Vec<Vec<usize>> = vec![Vec::new(); g.nodes.len()];
    let mut in_ports: Vec<Vec<usize>> = vec![Vec::new(); g.nodes.len()];
    for (i, s) in segs.iter().enumerate() {
        if let Slot::Node(v) = s.from {
            out_ports[v].push(i);
        }
        if let Slot::Node(v) = s.to {
            in_ports[v].push(i);
        }
    }
    let port_row = |slot: Slot, i: usize, out: bool| -> u16 {
        match slot {
            Slot::Node(v) => {
                let list = if out { &out_ports[v] } else { &in_ports[v] };
                // Order ports by the other end's position to avoid crossings.
                let mut sorted = list.clone();
                sorted.sort_by_key(|&si| {
                    let other = if out { segs[si].to } else { segs[si].from };
                    other_y(other, &rects, &dummy_y)
                });
                let k = sorted.iter().position(|&x| x == i).unwrap_or(0);
                rects[v].y + port_offsets(sorted.len(), rects[v].h, LR_STEP)[k]
            }
            Slot::Dummy { .. } => dummy_y
                .iter()
                .find(|(d, _)| *d == slot)
                .map_or(0, |(_, y)| *y),
        }
    };
    let exit_row: Vec<u16> = (0..segs.len())
        .map(|i| port_row(segs[i].from, i, true))
        .collect();
    let mut entry_row: Vec<u16> = (0..segs.len())
        .map(|i| port_row(segs[i].to, i, false))
        .collect();
    for chan in &channel_segs {
        assign_entries(chan, segs, &exit_row, &mut entry_row, |v| {
            (rects[v].y + 1, rects[v].bottom().saturating_sub(2))
        });
    }
    let row_of =
        |_: Slot, i: usize, out: bool| -> u16 { if out { exit_row[i] } else { entry_row[i] } };
    let mut paths: Vec<Vec<GridPoint>> = vec![Vec::new(); g.edges.len()];
    let mut labels: Vec<Option<LabelPlan>> = vec![None; g.edges.len()];
    for (l, chan) in channel_segs.iter().enumerate() {
        // Tracks: sorted by the exit row so crossings stay few.
        let mut order = chan.clone();
        order.sort_by_key(|&si| {
            (
                row_of(segs[si].from, si, true),
                row_of(segs[si].to, si, false),
            )
        });
        for (t, &si) in order.iter().enumerate() {
            let seg = segs[si];
            let ey = row_of(seg.from, si, true);
            let ty = row_of(seg.to, si, false);
            let sx = match seg.from {
                Slot::Node(v) => rects[v].right(),
                Slot::Dummy { .. } => col_x[l],
            };
            let tx = match seg.to {
                Slot::Node(v) => rects[v].x - 1,
                Slot::Dummy { .. } => col_x[l + 1],
            };
            let track = track_x0[l] + u16::try_from(t).unwrap_or(0);
            let p = &mut paths[seg.edge];
            let mut add = |pt: GridPoint| {
                if p.last() != Some(&pt) {
                    p.push(pt);
                }
            };
            add(GridPoint::new(sx, ey));
            if ey != ty {
                add(GridPoint::new(track, ey));
                add(GridPoint::new(track, ty));
            }
            add(GridPoint::new(tx, ty));
            if seg.first {
                let (text, tags) = label_of(g, seg.edge);
                if !text.is_empty() || !tags.is_empty() {
                    let at = GridPoint::new(
                        sx + 1,
                        ey.saturating_sub(if tags.is_empty() { 1 } else { 2 }),
                    );
                    let tags_at = GridPoint::new(sx + 1, ey.saturating_sub(1));
                    labels[seg.edge] = Some(LabelPlan {
                        at,
                        text,
                        tags_at,
                        tags,
                    });
                }
            }
        }
        let _ = zone_x[l];
    }
    // Back edges are routed oriented and reversed in `finish`; their label row
    // stays above their exit row.
    // Self-loops: out of the right border, round below the box, up into it.
    for (i, e) in g.edges.iter().enumerate() {
        if e.from != e.to {
            continue;
        }
        let r = rects[e.from];
        let ey = r.y + 1;
        let cx = r.x + r.w / 2;
        paths[i] = vec![
            GridPoint::new(r.right(), ey),
            GridPoint::new(r.right() + 1, ey),
            GridPoint::new(r.right() + 1, r.bottom() + 1),
            GridPoint::new(cx, r.bottom() + 1),
            GridPoint::new(cx, r.bottom()),
        ];
        let (text, tags) = label_of(g, i);
        if !text.is_empty() || !tags.is_empty() {
            labels[i] = Some(LabelPlan::inline(
                GridPoint::new(r.right() + 3, r.bottom()),
                text,
                tags,
            ));
        }
        height = height.max(r.bottom() + 2);
        width = width.max(r.right() + 4 + label_width(g, i));
    }
    // Merge consecutive points that continue straight on.
    for p in &mut paths {
        simplify(p);
    }
    let mut items = boxes(g, &rects);
    items.retain(|_| true);
    let built = Built {
        items,
        rects,
        width,
        height: height.max(1),
    };
    finish(g, built, paths, back, labels)
}

fn other_y(s: Slot, rects: &[GridRect], dummy_y: &[(Slot, u16)]) -> u16 {
    match s {
        Slot::Node(v) => rects[v].y + rects[v].h / 2,
        Slot::Dummy { .. } => dummy_y.iter().find(|(d, _)| *d == s).map_or(0, |(_, y)| *y),
    }
}

fn simplify(p: &mut Vec<GridPoint>) {
    let mut out: Vec<GridPoint> = Vec::with_capacity(p.len());
    for &pt in p.iter() {
        if out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            if (a.x == b.x && b.x == pt.x) || (a.y == b.y && b.y == pt.y) {
                out.pop();
            }
        }
        if out.last() != Some(&pt) {
            out.push(pt);
        }
    }
    *p = out;
}

#[allow(clippy::too_many_lines)]
fn layout_tb(
    g: &GInput,
    slots: &[Vec<Slot>],
    segs: &[Seg],
    sizes: &[(u16, u16)],
    back: &[bool],
    _oriented: &[(usize, usize)],
) -> Layout {
    let depth = slots.len();
    let bands = g.groups.len() + 1;
    let band_of = |s: &Slot| match s {
        Slot::Node(v) => g.nodes[*v].group.map_or(0, |gi| gi + 1),
        Slot::Dummy { .. } => 0,
    };
    let slot_w = |s: &Slot| match s {
        Slot::Node(v) => sizes[*v].0,
        Slot::Dummy { .. } => 1,
    };
    let mut band_w = vec![0u16; bands];
    for layer in slots {
        for (b, w) in band_w.iter_mut().enumerate() {
            let row: u16 = layer
                .iter()
                .filter(|s| band_of(s) == b)
                .map(|s| slot_w(s) + 3)
                .sum();
            *w = (*w).max(row);
        }
    }
    let mut band_x = vec![0u16; bands];
    let has_marker = g.nodes.iter().any(|n| n.marker.is_some());
    let mut x = if has_marker { 2 } else { 0 };
    for b in 0..bands {
        if band_w[b] == 0 {
            band_x[b] = x;
            continue;
        }
        if b > 0 {
            x += 2;
        }
        band_x[b] = x;
        x += band_w[b];
        if b > 0 {
            x += 3;
        }
    }
    let mut width = x + 1;

    let row_h: Vec<u16> = slots
        .iter()
        .map(|layer| {
            layer
                .iter()
                .map(|s| match s {
                    Slot::Node(v) => sizes[*v].1,
                    Slot::Dummy { .. } => 1,
                })
                .max()
                .unwrap_or(1)
        })
        .collect();
    let channel_segs: Vec<Vec<usize>> = (0..depth.saturating_sub(1))
        .map(|l| {
            segs.iter()
                .enumerate()
                .filter(|(_, s)| slots[l].contains(&s.from))
                .map(|(i, _)| i)
                .collect()
        })
        .collect();
    let mut row_y = vec![0u16; depth];
    let mut track_y0 = vec![0u16; depth];
    let mut y = 2u16 + if g.groups.is_empty() { 0 } else { 2 };
    for l in 0..depth {
        row_y[l] = y;
        y += row_h[l];
        if l + 1 < depth {
            // One label row and one track row per segment, then a gap.
            let k = u16::try_from(channel_segs[l].len()).unwrap_or(0);
            track_y0[l] = y + 1;
            y = track_y0[l] + 2 * k + 1;
        }
    }
    let mut height = y + if g.groups.is_empty() { 0 } else { 1 };

    let mut rects = vec![GridRect::new(0, 0, 0, 0); g.nodes.len()];
    let mut dummy_x: Vec<(Slot, u16)> = Vec::new();
    for (l, layer) in slots.iter().enumerate() {
        let mut next_x = band_x.clone();
        for s in layer {
            let b = band_of(s);
            let x = next_x[b];
            match s {
                Slot::Node(v) => {
                    let (w, h) = sizes[*v];
                    rects[*v] = GridRect::new(x, row_y[l], w, h);
                }
                Slot::Dummy { .. } => dummy_x.push((*s, x)),
            }
            next_x[b] = x + slot_w(s) + 3;
        }
    }
    let mut out_ports: Vec<Vec<usize>> = vec![Vec::new(); g.nodes.len()];
    let mut in_ports: Vec<Vec<usize>> = vec![Vec::new(); g.nodes.len()];
    for (i, s) in segs.iter().enumerate() {
        if let Slot::Node(v) = s.from {
            out_ports[v].push(i);
        }
        if let Slot::Node(v) = s.to {
            in_ports[v].push(i);
        }
    }
    let other_x = |s: Slot| match s {
        Slot::Node(v) => rects[v].x + rects[v].w / 2,
        Slot::Dummy { .. } => dummy_x.iter().find(|(d, _)| *d == s).map_or(0, |(_, x)| *x),
    };
    let port_col = |slot: Slot, i: usize, out: bool| -> u16 {
        match slot {
            Slot::Node(v) => {
                let mut sorted = if out {
                    out_ports[v].clone()
                } else {
                    in_ports[v].clone()
                };
                sorted.sort_by_key(|&si| other_x(if out { segs[si].to } else { segs[si].from }));
                let k = sorted.iter().position(|&x| x == i).unwrap_or(0);
                rects[v].x + port_offsets(sorted.len(), rects[v].w, TB_STEP)[k]
            }
            Slot::Dummy { .. } => dummy_x
                .iter()
                .find(|(d, _)| *d == slot)
                .map_or(0, |(_, x)| *x),
        }
    };
    let exit_col: Vec<u16> = (0..segs.len())
        .map(|i| port_col(segs[i].from, i, true))
        .collect();
    let mut entry_col: Vec<u16> = (0..segs.len())
        .map(|i| port_col(segs[i].to, i, false))
        .collect();
    for chan in &channel_segs {
        assign_entries(chan, segs, &exit_col, &mut entry_col, |v| {
            (rects[v].x + 1, rects[v].right().saturating_sub(2))
        });
    }
    let col_of =
        |_: Slot, i: usize, out: bool| -> u16 { if out { exit_col[i] } else { entry_col[i] } };
    let mut paths: Vec<Vec<GridPoint>> = vec![Vec::new(); g.edges.len()];
    let mut labels: Vec<Option<LabelPlan>> = vec![None; g.edges.len()];
    let mut pending: Vec<(usize, u16, u16)> = Vec::new();
    for (l, chan) in channel_segs.iter().enumerate() {
        let mut order = chan.clone();
        order.sort_by_key(|&si| {
            (
                col_of(segs[si].from, si, true),
                col_of(segs[si].to, si, false),
            )
        });
        for (t, &si) in order.iter().enumerate() {
            let seg = segs[si];
            let ex = col_of(seg.from, si, true);
            let tx = col_of(seg.to, si, false);
            let sy = match seg.from {
                Slot::Node(v) => rects[v].bottom(),
                Slot::Dummy { .. } => row_y[l],
            };
            let ty = match seg.to {
                Slot::Node(v) => rects[v].y - 1,
                Slot::Dummy { .. } => row_y[l + 1],
            };
            let track = track_y0[l] + 1 + 2 * u16::try_from(t).unwrap_or(0);
            let p = &mut paths[seg.edge];
            let mut add = |pt: GridPoint| {
                if p.last() != Some(&pt) {
                    p.push(pt);
                }
            };
            add(GridPoint::new(ex, sy));
            if ex != tx {
                add(GridPoint::new(ex, track));
                add(GridPoint::new(tx, track));
            }
            add(GridPoint::new(tx, ty));
            if seg.first {
                pending.push((seg.edge, ex.min(tx) + 2, track - 1));
            }
        }
    }
    // Labels go on the row above their track, by their own edge (spec/07 §4.1:
    // on the horizontal segment; they may cross another edge's line). A label
    // slides right only past labels already placed on its row.
    let mut placed: Vec<(u16, u16, u16)> = Vec::new();
    for (e, x0, row) in pending {
        let (text, tags) = label_of(g, e);
        let w = label_width(g, e);
        if w == 0 {
            continue;
        }
        let blocked = |x: u16| {
            placed
                .iter()
                .any(|&(y, a, b)| y == row && (a..=b).contains(&x))
        };
        let mut x = x0;
        while (x.saturating_sub(1)..x + w).any(&blocked) {
            x += 1;
        }
        placed.push((row, x, x + w - 1));
        width = width.max(x + w + 1);
        labels[e] = Some(LabelPlan::inline(GridPoint::new(x, row), text, tags));
    }
    for (i, e) in g.edges.iter().enumerate() {
        if e.from != e.to {
            continue;
        }
        let r = rects[e.from];
        let ey = r.y + 1;
        let cx = r.x + r.w / 2;
        paths[i] = vec![
            GridPoint::new(r.right(), ey),
            GridPoint::new(r.right() + 1, ey),
            GridPoint::new(r.right() + 1, r.bottom() + 1),
            GridPoint::new(cx, r.bottom() + 1),
            GridPoint::new(cx, r.bottom()),
        ];
        let (text, tags) = label_of(g, i);
        if !text.is_empty() || !tags.is_empty() {
            labels[i] = Some(LabelPlan::inline(
                GridPoint::new(r.right() + 3, r.bottom()),
                text,
                tags,
            ));
        }
        height = height.max(r.bottom() + 2);
        width = width.max(r.right() + 4 + label_width(g, i));
    }
    for p in &mut paths {
        simplify(p);
    }
    let built = Built {
        items: boxes(g, &rects),
        rects,
        width,
        height,
    };
    finish(g, built, paths, back, labels)
}
