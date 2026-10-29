//! IR → layout for every kind, and the overflow fallbacks (spec/07 §4, §6).

use crate::geom::{Form, GridPoint, Head, Item, Layout, Shape, StyleClass, Tag};
use crate::graph::{self, GEdge, GGroup, GInput, GNode};
use crate::ir::{
    Body, Diagram, Direction, EdgeStyle, Er, Graph, KeyKind, MessageKind, NodeKind, State,
};
use crate::text::{Charset, render_text, width};
use crate::{LayoutError, LayoutOpts, legend};

fn tags(t: &[String]) -> Vec<Tag> {
    t.iter().map(|s| Tag::new(s)).collect()
}

fn index(ids: &[&str], id: &str) -> Option<usize> {
    ids.iter().position(|x| *x == id)
}

fn graph_input(title: &str, g: &Graph, lr: bool, form: Form) -> GInput {
    let group_ids: Vec<&str> = g.groups.iter().map(|x| x.id.as_str()).collect();
    let node_ids: Vec<&str> = g.nodes.iter().map(|x| x.id.as_str()).collect();
    GInput {
        title: title.to_string(),
        lr,
        form,
        groups: g
            .groups
            .iter()
            .map(|x| GGroup {
                element: format!("group:{}", x.id),
                label: x.label.clone(),
            })
            .collect(),
        nodes: g
            .nodes
            .iter()
            .map(|n| GNode {
                element: format!("node:{}", n.id),
                title: n.label.clone(),
                shape: match n.kind {
                    NodeKind::Actor => Shape::Actor,
                    NodeKind::Store => Shape::Store,
                    NodeKind::Queue => Shape::Queue,
                    NodeKind::External => Shape::External,
                    NodeKind::System
                    | NodeKind::Container
                    | NodeKind::Screen
                    | NodeKind::Component => Shape::Rounded,
                },
                tags: tags(&n.tags),
                rows: Vec::new(),
                group: n.group.as_deref().and_then(|gid| index(&group_ids, gid)),
                marker: None,
            })
            .collect(),
        edges: g
            .edges
            .iter()
            .filter_map(|e| {
                let style = e.style.unwrap_or_default();
                Some(GEdge {
                    element: format!("edge:{}", e.id),
                    from: index(&node_ids, &e.from)?,
                    to: index(&node_ids, &e.to)?,
                    label: e.label.clone().filter(|l| !l.is_empty()),
                    tags: tags(&e.tags),
                    head: if style == EdgeStyle::Async {
                        Head::Open
                    } else {
                        Head::Solid
                    },
                    dashed: style == EdgeStyle::Data,
                })
            })
            .collect(),
    }
}

fn state_input(title: &str, s: &State, lr: bool, form: Form) -> GInput {
    let ids: Vec<&str> = s.states.iter().map(|x| x.id.as_str()).collect();
    GInput {
        title: title.to_string(),
        lr,
        form,
        groups: Vec::new(),
        nodes: s
            .states
            .iter()
            .map(|st| GNode {
                element: format!("state:{}", st.id),
                title: st.label.clone(),
                shape: if st.terminal {
                    Shape::Double
                } else {
                    Shape::Rounded
                },
                tags: tags(&st.tags),
                rows: Vec::new(),
                group: None,
                marker: st.initial.then(|| "●".to_string()),
            })
            .collect(),
        edges: s
            .transitions
            .iter()
            .filter_map(|t| {
                Some(GEdge {
                    element: format!("tr:{}", t.id),
                    from: index(&ids, &t.from)?,
                    to: index(&ids, &t.to)?,
                    label: Some(match &t.guard {
                        Some(g) if !g.is_empty() => format!("{} [{g}]", t.event),
                        _ => t.event.clone(),
                    }),
                    tags: tags(&t.tags),
                    head: Head::Solid,
                    dashed: false,
                })
            })
            .collect(),
    }
}

fn field_text(f: &crate::ir::Field) -> String {
    let key = match f.key.unwrap_or_default() {
        KeyKind::Pk => "PK ",
        KeyKind::Fk => "FK ",
        KeyKind::None => "",
    };
    format!("{key}{} : {}", f.name, f.ty)
}

fn er_input(title: &str, er: &Er, form: Form) -> GInput {
    let ids: Vec<&str> = er.entities.iter().map(|x| x.id.as_str()).collect();
    GInput {
        title: title.to_string(),
        lr: true,
        form,
        groups: Vec::new(),
        nodes: er
            .entities
            .iter()
            .map(|en| GNode {
                element: format!("entity:{}", en.id),
                title: en.label.clone(),
                shape: Shape::Entity,
                tags: tags(&en.tags),
                rows: en
                    .fields
                    .iter()
                    .map(|f| (field_text(f), format!("field:{}.{}", en.id, f.name)))
                    .collect(),
                group: None,
                marker: None,
            })
            .collect(),
        edges: er
            .relations
            .iter()
            .filter_map(|r| {
                let (a, b) = r.cardinality.ends();
                let card = format!("{a}──{b}");
                Some(GEdge {
                    element: format!("rel:{}", r.id),
                    from: index(&ids, &r.from)?,
                    to: index(&ids, &r.to)?,
                    label: Some(match &r.label {
                        Some(l) if !l.is_empty() => format!("{card} {l}"),
                        _ => card,
                    }),
                    tags: tags(&r.tags),
                    head: Head::None,
                    dashed: false,
                })
            })
            .collect(),
    }
}

/// Tags of every element, in drawing order, for the legend.
fn legend_elements(d: &Diagram) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    match d.body() {
        Some(Body::Graph(g)) => {
            out.extend(g.groups.iter().map(|x| (x.label.clone(), x.tags.clone())));
            out.extend(g.nodes.iter().map(|x| (x.label.clone(), x.tags.clone())));
            out.extend(g.edges.iter().map(|x| {
                (
                    x.label
                        .clone()
                        .unwrap_or_else(|| format!("{} → {}", x.from, x.to)),
                    x.tags.clone(),
                )
            }));
        }
        Some(Body::State(s)) => {
            out.extend(s.states.iter().map(|x| (x.label.clone(), x.tags.clone())));
            out.extend(
                s.transitions
                    .iter()
                    .map(|x| (x.event.clone(), x.tags.clone())),
            );
        }
        Some(Body::Er(er)) => {
            for e in &er.entities {
                out.push((e.label.clone(), e.tags.clone()));
                out.extend(
                    e.fields
                        .iter()
                        .map(|f| (format!("{}.{}", e.label, f.name), f.tags.clone())),
                );
            }
            out.extend(er.relations.iter().map(|x| {
                (
                    x.label
                        .clone()
                        .unwrap_or_else(|| format!("{} → {}", x.from, x.to)),
                    x.tags.clone(),
                )
            }));
        }
        Some(Body::Sequence(s)) => {
            out.extend(
                s.participants
                    .iter()
                    .map(|x| (x.label.clone(), x.tags.clone())),
            );
            out.extend(s.messages.iter().map(|x| (x.label.clone(), x.tags.clone())));
        }
        Some(Body::Wireframe(w)) => {
            out.extend(
                w.annotations
                    .iter()
                    .map(|x| (x.label.clone(), x.tags.clone())),
            );
        }
        None => {}
    }
    out
}

/// Lay out in one given form and direction, without fallbacks.
pub fn layout_as(d: &Diagram, lr: bool, opts: &LayoutOpts) -> Result<Layout, LayoutError> {
    let body = d.body().ok_or(LayoutError::MissingBody {
        name: d.name.clone(),
        kind: d.kind.as_str(),
    })?;
    if opts.form == Form::List {
        return Ok(list(d, opts));
    }
    let mut l = match body {
        Body::Graph(g) => graph::layout(&graph_input(&d.title, g, lr, opts.form)),
        Body::State(s) => graph::layout(&state_input(&d.title, s, lr, opts.form)),
        Body::Er(er) => graph::layout(&er_input(&d.title, er, opts.form)),
        Body::Sequence(s) => crate::sequence::layout(&d.title, s, opts),
        Body::Wireframe(w) => return Ok(crate::wireframe::layout(&d.name, &d.title, w, opts)),
    };
    l.legend = legend::build(&legend_elements(d), opts.form, opts);
    Ok(l)
}

fn fits(l: &Layout, opts: &LayoutOpts) -> bool {
    render_text(l, Charset::Unicode).width <= opts.width
}

/// Lay out a diagram, falling back when the text is wider than `opts.width`
/// (spec/07 §6): swap LR → TB, then the compact form, then the list form.
pub fn layout(d: &Diagram, opts: &LayoutOpts) -> Result<Layout, LayoutError> {
    let lr = match d.body() {
        Some(Body::Graph(g)) => g.direction == Direction::LR,
        _ => true,
    };
    let full = layout_as(d, lr, opts)?;
    if fits(&full, opts) || matches!(d.body(), Some(Body::Wireframe(_))) {
        return Ok(full);
    }
    let directional = matches!(d.body(), Some(Body::Graph(_) | Body::State(_)));
    if directional && lr {
        let tb = layout_as(d, false, opts)?;
        if fits(&tb, opts) {
            return Ok(tb);
        }
    }
    let compact_opts = LayoutOpts {
        form: Form::Compact,
        ..opts.clone()
    };
    for dir in if directional {
        vec![lr, false]
    } else {
        vec![lr]
    } {
        let compact = layout_as(d, dir, &compact_opts)?;
        if fits(&compact, opts) {
            return Ok(compact);
        }
    }
    Ok(list(d, opts))
}

/// The list form (spec/07 §6.3): an indented outline.
fn list(d: &Diagram, opts: &LayoutOpts) -> Layout {
    let tagged = |t: &[String]| {
        if t.is_empty() {
            String::new()
        } else {
            format!("  [{}]", t.join(", "))
        }
    };
    let mut rows: Vec<(String, String, StyleClass)> = Vec::new();
    let mut push =
        |element: String, text: String, class: StyleClass| rows.push((element, text, class));
    match d.body() {
        Some(Body::Graph(g)) => {
            for n in &g.nodes {
                push(
                    format!("node:{}", n.id),
                    format!("{}{}", n.label, tagged(&n.tags)),
                    StyleClass::Text,
                );
                for e in g.edges.iter().filter(|e| e.from == n.id) {
                    let to = g
                        .nodes
                        .iter()
                        .find(|x| x.id == e.to)
                        .map_or(e.to.as_str(), |x| x.label.as_str());
                    let label = e
                        .label
                        .as_deref()
                        .map(|l| format!(" : {l}"))
                        .unwrap_or_default();
                    push(
                        format!("edge:{}", e.id),
                        format!("  → {to}{label}{}", tagged(&e.tags)),
                        StyleClass::TextDim,
                    );
                }
            }
        }
        Some(Body::State(s)) => {
            for st in &s.states {
                let mark = if st.initial {
                    "● "
                } else if st.terminal {
                    "◎ "
                } else {
                    ""
                };
                push(
                    format!("state:{}", st.id),
                    format!("{mark}{}{}", st.label, tagged(&st.tags)),
                    StyleClass::Text,
                );
                for t in s.transitions.iter().filter(|t| t.from == st.id) {
                    let to = s
                        .states
                        .iter()
                        .find(|x| x.id == t.to)
                        .map_or(t.to.as_str(), |x| x.label.as_str());
                    push(
                        format!("tr:{}", t.id),
                        format!("  → {to} : {}{}", t.event, tagged(&t.tags)),
                        StyleClass::TextDim,
                    );
                }
            }
        }
        Some(Body::Er(er)) => {
            for en in &er.entities {
                push(
                    format!("entity:{}", en.id),
                    format!("{}{}", en.label, tagged(&en.tags)),
                    StyleClass::Text,
                );
                for f in &en.fields {
                    push(
                        format!("field:{}.{}", en.id, f.name),
                        format!("    {}", field_text(f)),
                        StyleClass::TextDim,
                    );
                }
            }
            let name = |id: &str| {
                er.entities
                    .iter()
                    .find(|e| e.id == id)
                    .map_or_else(|| id.to_string(), |e| e.label.clone())
            };
            for r in &er.relations {
                let (a, b) = r.cardinality.ends();
                let label = r
                    .label
                    .as_deref()
                    .map(|l| format!(" : {l}"))
                    .unwrap_or_default();
                push(
                    format!("rel:{}", r.id),
                    format!(
                        "{} {a}──{b} {}{label}{}",
                        name(&r.from),
                        name(&r.to),
                        tagged(&r.tags)
                    ),
                    StyleClass::TextDim,
                );
            }
        }
        Some(Body::Sequence(s)) => {
            let name = |id: &str| {
                s.participants
                    .iter()
                    .find(|p| p.id == id)
                    .map_or_else(|| id.to_string(), |p| p.label.clone())
            };
            for (i, m) in s.messages.iter().enumerate() {
                // Every arrow points from sender to receiver.
                let arrow = match m.kind {
                    MessageKind::Call => "→",
                    MessageKind::Return => "⇢",
                    MessageKind::Async => "▷",
                };
                push(
                    format!("msg:{}", m.id),
                    format!(
                        "{:>2}. {} {arrow} {} : {}{}",
                        i + 1,
                        name(&m.from),
                        name(&m.to),
                        m.label,
                        tagged(&m.tags)
                    ),
                    StyleClass::Text,
                );
            }
        }
        Some(Body::Wireframe(w)) => {
            for line in &w.lines {
                push(format!("screen:{}", d.name), line.clone(), StyleClass::Text);
            }
        }
        None => {}
    }
    // Rows too wide for the file move their tags to an indented second row.
    let rows: Vec<(String, String, StyleClass)> = rows
        .into_iter()
        .flat_map(|(element, text, class)| match text.split_once("  [") {
            Some((head, tags)) if width(&text) > opts.width => {
                let indent = " ".repeat(usize::from(width(head) - width(head.trim_start())) + 4);
                vec![
                    (element.clone(), head.to_string(), class),
                    (element, format!("{indent}[{tags}"), StyleClass::TextDim),
                ]
            }
            _ => vec![(element, text, class)],
        })
        .collect();
    let items: Vec<Item> = rows
        .iter()
        .enumerate()
        .map(|(i, (element, text, class))| Item::Text {
            element: Some(element.clone()),
            at: GridPoint::new(0, u16::try_from(i).unwrap_or(u16::MAX)),
            text: text.clone(),
            class: *class,
        })
        .collect();
    Layout {
        title: d.title.clone(),
        width: rows.iter().map(|(_, t, _)| width(t)).max().unwrap_or(0),
        height: u16::try_from(rows.len()).unwrap_or(u16::MAX),
        items,
        legend: legend::build(&legend_elements(d), Form::Full, opts),
        form: Form::List,
        note: Some("shown as list: too wide to draw".into()),
    }
}
