//! Properties of the layout (spec/12 M6): random valid IRs never panic, never
//! produce overlapping boxes, every edge touches its endpoints' borders, and
//! the layout is deterministic.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use proptest::prelude::*;
use qboot_diagram::ir::{
    Annotation, Cardinality, Diagram, Direction, Edge, EdgeStyle, Entity, Er, Field, Graph, Group,
    KeyKind, Kind, Message, MessageKind, Node, NodeKind, Participant, Relation, Sequence, State,
    StateNode, Transition, Wireframe,
};
use qboot_diagram::{Form, GridPoint, GridRect, Item, Layout, LayoutOpts, layout};

fn label(max: usize) -> impl Strategy<Value = String> {
    proptest::string::string_regex(&format!(
        "[A-Za-z][A-Za-z0-9 ]{{0,{}}}",
        max.saturating_sub(1)
    ))
    .expect("regex")
    .prop_map(|s| s.trim_end().to_string())
    .prop_filter("non-empty", |s| !s.is_empty())
}

fn tags() -> impl Strategy<Value = Vec<String>> {
    prop::collection::vec(
        prop_oneof![
            (1u16..999).prop_map(|n| format!("R-ARC-{n:03}")),
            (1u16..999).prop_map(|n| format!("?Q-ARC-{n:03}")),
            (1u16..99).prop_map(|n| format!("A-ARC-{n:03}")),
        ],
        1..=4,
    )
}

fn diagram(kind: Kind) -> Diagram {
    Diagram {
        name: "p".into(),
        kind,
        title: "Property".into(),
        graph: None,
        sequence: None,
        state: None,
        er: None,
        wireframe: None,
    }
}

prop_compose! {
    fn graph()(
        n in 1usize..=12,
        lr in any::<bool>(),
        groups in 0usize..=4,
        labels in prop::collection::vec(label(40), 12),
        node_tags in prop::collection::vec(tags(), 12),
        kinds in prop::collection::vec(0u8..8, 12),
        membership in prop::collection::vec(0usize..6, 12),
        raw_edges in prop::collection::vec((0usize..12, 0usize..12, prop::option::of(label(30)), 0u8..3, tags()), 0..=20),
    ) -> Diagram {
        let kinds_all = [NodeKind::Actor, NodeKind::System, NodeKind::External, NodeKind::Container,
            NodeKind::Store, NodeKind::Queue, NodeKind::Screen, NodeKind::Component];
        let nodes: Vec<Node> = (0..n).map(|i| Node {
            id: format!("n{i}"),
            label: labels[i].clone(),
            kind: kinds_all[usize::from(kinds[i])],
            group: (membership[i] < groups).then(|| format!("g{}", membership[i])),
            tags: node_tags[i].clone(),
        }).collect();
        let edges: Vec<Edge> = raw_edges.iter().enumerate().map(|(i, (a, b, l, st, t))| Edge {
            id: format!("e{i}"),
            from: format!("n{}", a % n),
            to: format!("n{}", b % n),
            label: l.clone(),
            style: Some([EdgeStyle::Sync, EdgeStyle::Async, EdgeStyle::Data][usize::from(*st)]),
            tags: t.clone(),
        }).collect();
        let mut d = diagram(Kind::Graph);
        d.graph = Some(Graph {
            direction: if lr { Direction::LR } else { Direction::TB },
            groups: (0..groups).map(|g| Group { id: format!("g{g}"), label: format!("Group {g}"), tags: vec!["R-ARC-001".into()] }).collect(),
            nodes,
            edges,
        });
        d
    }
}

prop_compose! {
    fn state()(
        n in 2usize..=10,
        labels in prop::collection::vec(label(40), 10),
        flags in prop::collection::vec((any::<bool>(), any::<bool>()), 10),
        raw in prop::collection::vec((0usize..10, 0usize..10, label(24), prop::option::of(label(30)), tags()), 1..=20),
        state_tags in prop::collection::vec(tags(), 10),
    ) -> Diagram {
        let mut d = diagram(Kind::State);
        d.state = Some(State {
            entity: "Thing".into(),
            states: (0..n).map(|i| StateNode {
                id: format!("s{i}"), label: labels[i].clone(), initial: flags[i].0, terminal: flags[i].1, tags: state_tags[i].clone(),
            }).collect(),
            transitions: raw.iter().enumerate().map(|(i, (a, b, e, g, t))| Transition {
                id: format!("t{i}"), from: format!("s{}", a % n), to: format!("s{}", b % n), event: e.clone(), guard: g.clone(), tags: t.clone(),
            }).collect(),
        });
        d
    }
}

prop_compose! {
    fn er()(
        n in 1usize..=8,
        fields in prop::collection::vec(1usize..=14, 8),
        raw in prop::collection::vec((0usize..8, 0usize..8, 0u8..4, prop::option::of(label(24)), tags()), 0..=14),
        entity_tags in prop::collection::vec(tags(), 8),
    ) -> Diagram {
        let cards = [Cardinality::OneOne, Cardinality::OneMany, Cardinality::ManyOne, Cardinality::ManyMany];
        let mut d = diagram(Kind::Er);
        d.er = Some(Er {
            entities: (0..n).map(|i| Entity {
                id: format!("e{i}"), label: format!("Entity{i}"), tags: entity_tags[i].clone(),
                fields: (0..fields[i]).map(|j| Field {
                    name: format!("field_{j}"), ty: "text".into(),
                    key: Some(if j == 0 { KeyKind::Pk } else { KeyKind::None }), tags: vec![],
                }).collect(),
            }).collect(),
            relations: raw.iter().enumerate().map(|(i, (a, b, c, l, t))| Relation {
                id: format!("r{i}"), from: format!("e{}", a % n), to: format!("e{}", b % n),
                cardinality: cards[usize::from(*c)], label: l.clone(), tags: t.clone(),
            }).collect(),
        });
        d
    }
}

prop_compose! {
    fn sequence()(
        n in 2usize..=6,
        labels in prop::collection::vec(label(14), 6),
        raw in prop::collection::vec((0usize..6, 0usize..6, label(28), 0u8..3, tags()), 1..=16),
    ) -> Diagram {
        let kinds = [MessageKind::Call, MessageKind::Return, MessageKind::Async];
        let mut d = diagram(Kind::Sequence);
        d.sequence = Some(Sequence {
            participants: (0..n).map(|i| Participant { id: format!("p{i}"), label: labels[i].clone(), tags: vec!["R-ARC-001".into()] }).collect(),
            messages: raw.iter().enumerate().map(|(i, (a, b, l, k, t))| Message {
                id: format!("m{i}"), from: format!("p{}", a % n), to: format!("p{}", b % n), label: l.clone(),
                kind: kinds[usize::from(*k)], tags: t.clone(),
            }).collect(),
        });
        d
    }
}

prop_compose! {
    fn wireframe()(
        lines in prop::collection::vec(label(74), 3..=30),
        raw in prop::collection::vec((0u16..30, label(30), tags()), 1..=20),
    ) -> Diagram {
        let count = u16::try_from(lines.len()).unwrap_or(3);
        let mut d = diagram(Kind::Wireframe);
        d.wireframe = Some(Wireframe {
            screen: "Screen".into(),
            annotations: raw.iter().enumerate().map(|(i, (line, l, t))| Annotation {
                id: format!("a{i}"), line: line % count, label: l.clone(), tags: t.clone(),
            }).collect(),
            lines,
        });
        d
    }
}

fn rects(l: &Layout) -> Vec<(String, GridRect)> {
    l.items
        .iter()
        .filter_map(|i| match i {
            Item::Box { element, rect, .. } => Some((element.clone(), *rect)),
            _ => None,
        })
        .collect()
}

/// Outside `r`, next to one of its border cells.
fn touches(p: GridPoint, r: &GridRect) -> bool {
    let inside = |x: i32, y: i32| {
        x >= i32::from(r.x)
            && x < i32::from(r.right())
            && y >= i32::from(r.y)
            && y < i32::from(r.bottom())
    };
    let (x, y) = (i32::from(p.x), i32::from(p.y));
    !inside(x, y)
        && [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .any(|(dx, dy)| inside(x + dx, y + dy))
}

/// (edge element, endpoint elements) for the graph-like kinds.
fn endpoints(d: &Diagram) -> Vec<(String, String, String)> {
    if let Some(g) = &d.graph {
        return g
            .edges
            .iter()
            .map(|e| {
                (
                    format!("edge:{}", e.id),
                    format!("node:{}", e.from),
                    format!("node:{}", e.to),
                )
            })
            .collect();
    }
    if let Some(s) = &d.state {
        return s
            .transitions
            .iter()
            .map(|e| {
                (
                    format!("tr:{}", e.id),
                    format!("state:{}", e.from),
                    format!("state:{}", e.to),
                )
            })
            .collect();
    }
    if let Some(er) = &d.er {
        return er
            .relations
            .iter()
            .map(|e| {
                (
                    format!("rel:{}", e.id),
                    format!("entity:{}", e.from),
                    format!("entity:{}", e.to),
                )
            })
            .collect();
    }
    Vec::new()
}

fn check(d: &Diagram, form: Form, lr: bool) -> Result<(), TestCaseError> {
    let opts = LayoutOpts {
        form,
        ..LayoutOpts::default()
    };
    let l = qboot_diagram::layout::layout_as(d, lr, &opts).expect("layout");
    let again = qboot_diagram::layout::layout_as(d, lr, &opts).expect("layout");
    prop_assert_eq!(&l, &again, "not deterministic");
    let boxes = rects(&l);
    for (i, (a, ra)) in boxes.iter().enumerate() {
        for (b, rb) in &boxes[..i] {
            prop_assert!(!ra.overlaps(rb), "{} {:?} overlaps {} {:?}", a, ra, b, rb);
        }
    }
    let rect_of = |id: &str| boxes.iter().find(|(e, _)| e == id).map(|(_, r)| *r);
    for (edge, from, to) in endpoints(d) {
        let path = l.items.iter().find_map(|i| match i {
            Item::Edge { element, path, .. } if *element == edge => Some(path.clone()),
            _ => None,
        });
        let path = path.expect("every edge is drawn");
        prop_assert!(path.len() >= 2, "{} has {} points", edge, path.len());
        for w in path.windows(2) {
            prop_assert!(
                w[0].x == w[1].x || w[0].y == w[1].y,
                "{} is not orthogonal",
                edge
            );
        }
        let (rf, rt) = (rect_of(&from).expect("from"), rect_of(&to).expect("to"));
        let (first, last) = (path[0], path[path.len() - 1]);
        prop_assert!(
            (touches(first, &rf) && touches(last, &rt)),
            "{} does not connect {:?} → {:?}: {:?}",
            edge,
            rf,
            rt,
            path
        );
    }
    // The fallbacks never panic either.
    let _ = layout(d, &LayoutOpts::default()).expect("layout with fallbacks");
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn graphs(d in graph(), compact in any::<bool>(), lr in any::<bool>()) {
        check(&d, if compact { Form::Compact } else { Form::Full }, lr)?;
    }

    #[test]
    fn states(d in state(), lr in any::<bool>()) {
        check(&d, Form::Full, lr)?;
    }

    #[test]
    fn ers(d in er()) {
        check(&d, Form::Full, true)?;
    }

    #[test]
    fn sequences(d in sequence()) {
        check(&d, Form::Full, true)?;
    }

    #[test]
    fn wireframes(d in wireframe()) {
        check(&d, Form::Full, true)?;
    }
}
