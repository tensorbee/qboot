//! Element diff between two versions of a diagram (spec/07 §9, spec/09 §5.7).
//!
//! Element ids match the layout: `group:`, `node:`, `edge:`, `part:`, `msg:`,
//! `state:`, `tr:`, `entity:`, `field:<entity>.<name>`, `rel:`, `ann:`, plus
//! `screen:<diagram name>` when a wireframe's lines change. Diagram title, graph
//! direction and the state machine's entity name are not elements.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::ir::{
    Body, Cardinality, Diagram, EdgeStyle, Er, Graph, KeyKind, Kind, MessageKind, NodeKind,
    Sequence, State, Wireframe,
};

/// Added, removed, or edited since the previous version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Change {
    Added,
    Removed,
    Changed,
}

/// One element that differs between two versions.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ElementChange {
    pub element: String,
    pub change: Change,
    /// One line for the legend, e.g. "edge:submit: label submits → sends".
    ///
    /// Added and removed read `added node Mailer` / `removed node Mailer`. A
    /// change lists the first two differing fields, joined by `"; "`:
    /// `label submits → sends; tags +R-VIS-004`.
    pub summary: String,
}

/// Shown where an optional string is absent or empty.
const ABSENT: &str = "—";

/// Changes from `prev` to `cur`, by namespaced element id (spec/07 §9:
/// group:, node:, edge:, part:, msg:, state:, tr:, entity:, field:<entity>.<name>, rel:, ann:).
/// Ordered by drawing order: `cur`'s elements first (in IR order), then removed
/// ones in `prev`'s order. Unchanged elements are not listed.
pub fn diff(prev: &Diagram, cur: &Diagram) -> Vec<ElementChange> {
    let prev_els = elements(prev);
    let cur_els = elements(cur);
    if prev.kind != cur.kind {
        let mut out = Vec::new();
        out.extend(cur_els.iter().map(added));
        out.extend(prev_els.iter().map(removed));
        return out;
    }
    let mut out = Vec::new();
    if cur.kind == Kind::Wireframe
        && let Some(change) = screen_change(prev, cur)
    {
        out.push(change);
    }
    let prev_by = index_by_id(&prev_els);
    let mut seen = HashSet::new();
    for el in &cur_els {
        seen.insert(el.id.as_str());
        match prev_by.get(el.id.as_str()) {
            None => out.push(added(el)),
            Some(old) => {
                if let Some(summary) = summarize(old, el) {
                    out.push(ElementChange {
                        element: el.id.clone(),
                        change: Change::Changed,
                        summary,
                    });
                }
            }
        }
    }
    for el in &prev_els {
        if !seen.contains(el.id.as_str()) {
            out.push(removed(el));
        }
    }
    out
}

/// `cur` plus every element removed since `prev`, so a diff view can draw
/// removed elements faded (spec/09 §5.7). Removed edges/messages/transitions/
/// relations are only added back when both their endpoints exist in the merged
/// diagram; removed fields are appended to their entity; a removed wireframe
/// annotation is added back only when its line still exists. Element ids never
/// collide (ids are unique per diagram in both versions; a removed id is by
/// definition absent from `cur`). If the kinds differ, return `cur` unchanged.
pub fn merged(prev: &Diagram, cur: &Diagram) -> Diagram {
    if prev.kind != cur.kind {
        return cur.clone();
    }
    let mut out = cur.clone();
    match prev.body() {
        Some(Body::Graph(prev_body)) => {
            if let Some(body) = out.graph.as_mut() {
                merge_graph(body, prev_body);
            }
        }
        Some(Body::Sequence(prev_body)) => {
            if let Some(body) = out.sequence.as_mut() {
                merge_sequence(body, prev_body);
            }
        }
        Some(Body::State(prev_body)) => {
            if let Some(body) = out.state.as_mut() {
                merge_state(body, prev_body);
            }
        }
        Some(Body::Er(prev_body)) => {
            if let Some(body) = out.er.as_mut() {
                merge_er(body, prev_body);
            }
        }
        Some(Body::Wireframe(prev_body)) => {
            if let Some(body) = out.wireframe.as_mut() {
                merge_wireframe(body, prev_body);
            }
        }
        None => {}
    }
    out
}

/// One comparable element, in IR order.
struct Elem {
    id: String,
    /// `node Mailer`: the noun and the visible name, for added/removed lines.
    what: String,
    /// Content fields in IR declaration order. Tags are a set, not a list.
    slots: Vec<Slot>,
}

enum Slot {
    Text { name: &'static str, value: String },
    Tags(Vec<String>),
}

fn added(el: &Elem) -> ElementChange {
    ElementChange {
        element: el.id.clone(),
        change: Change::Added,
        summary: format!("added {}", el.what),
    }
}

fn removed(el: &Elem) -> ElementChange {
    ElementChange {
        element: el.id.clone(),
        change: Change::Removed,
        summary: format!("removed {}", el.what),
    }
}

fn index_by_id(els: &[Elem]) -> HashMap<&str, &Elem> {
    let mut map = HashMap::new();
    for el in els {
        map.entry(el.id.as_str()).or_insert(el);
    }
    map
}

/// The first two differing fields. Tags render as a delta (`+R-VIS-004`), not
/// as `old → new`.
fn summarize(prev: &Elem, cur: &Elem) -> Option<String> {
    let mut parts = Vec::new();
    for (prev_slot, cur_slot) in prev.slots.iter().zip(cur.slots.iter()) {
        if let Some(part) = slot_change(prev_slot, cur_slot) {
            parts.push(part);
            if parts.len() == 2 {
                break;
            }
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("; "))
    }
}

fn slot_change(prev: &Slot, cur: &Slot) -> Option<String> {
    match (prev, cur) {
        (Slot::Tags(prev), Slot::Tags(cur)) => tag_change(prev, cur),
        (Slot::Text { name, value: prev }, Slot::Text { value: cur, .. }) => {
            (prev != cur).then(|| format!("{name} {prev} → {cur}"))
        }
        (Slot::Tags(_), Slot::Text { .. }) | (Slot::Text { .. }, Slot::Tags(_)) => None,
    }
}

fn tag_set(tags: &[String]) -> BTreeSet<&str> {
    tags.iter().map(String::as_str).collect()
}

fn tag_change(prev: &[String], cur: &[String]) -> Option<String> {
    let prev_set = tag_set(prev);
    let cur_set = tag_set(cur);
    if prev_set == cur_set {
        return None;
    }
    let mut parts = Vec::new();
    let mut seen = BTreeSet::new();
    for tag in cur {
        if !prev_set.contains(tag.as_str()) && seen.insert(tag.as_str()) {
            parts.push(format!("+{tag}"));
        }
    }
    seen.clear();
    for tag in prev {
        if !cur_set.contains(tag.as_str()) && seen.insert(tag.as_str()) {
            parts.push(format!("-{tag}"));
        }
    }
    Some(format!("tags {}", parts.join(" ")))
}

/// `screen:<name>` is the wireframe frame (spec/07 §9). Line text is not an
/// element of its own: any difference in `lines` is this one change. The screen
/// label is the frame title, reported only when the lines themselves match.
fn screen_change(prev: &Diagram, cur: &Diagram) -> Option<ElementChange> {
    let prev_w = prev.wireframe.as_ref();
    let cur_w = cur.wireframe.as_ref();
    let prev_lines = prev_w.map(|w| w.lines.as_slice()).unwrap_or(&[]);
    let cur_lines = cur_w.map(|w| w.lines.as_slice()).unwrap_or(&[]);
    let prev_screen = prev_w.map_or("", |w| w.screen.as_str());
    let cur_screen = cur_w.map_or("", |w| w.screen.as_str());
    let summary = if prev_lines != cur_lines {
        "lines changed".to_string()
    } else if prev_screen != cur_screen {
        format!("screen {prev_screen} → {cur_screen}")
    } else {
        return None;
    };
    Some(ElementChange {
        element: format!("screen:{}", cur.name),
        change: Change::Changed,
        summary,
    })
}

fn elements(d: &Diagram) -> Vec<Elem> {
    match d.body() {
        Some(Body::Graph(g)) => graph_elements(g),
        Some(Body::Sequence(s)) => sequence_elements(s),
        Some(Body::State(s)) => state_elements(s),
        Some(Body::Er(er)) => er_elements(er),
        Some(Body::Wireframe(w)) => wireframe_elements(w),
        None => Vec::new(),
    }
}

fn graph_elements(g: &Graph) -> Vec<Elem> {
    let mut out = Vec::new();
    for group in &g.groups {
        out.push(Elem {
            id: format!("group:{}", group.id),
            what: titled("group", &group.label, &group.id),
            slots: vec![text("label", &group.label), tags(&group.tags)],
        });
    }
    for node in &g.nodes {
        out.push(Elem {
            id: format!("node:{}", node.id),
            what: titled("node", &node.label, &node.id),
            slots: vec![
                text("label", &node.label),
                text("kind", node_kind(node.kind)),
                opt("group", &node.group),
                tags(&node.tags),
            ],
        });
    }
    for edge in &g.edges {
        out.push(Elem {
            id: format!("edge:{}", edge.id),
            what: titled("edge", edge.label.as_deref().unwrap_or(""), &edge.id),
            slots: vec![
                text("from", &edge.from),
                text("to", &edge.to),
                opt("label", &edge.label),
                text("style", edge_style(edge.style)),
                tags(&edge.tags),
            ],
        });
    }
    out
}

fn sequence_elements(s: &Sequence) -> Vec<Elem> {
    let mut out = Vec::new();
    for part in &s.participants {
        out.push(Elem {
            id: format!("part:{}", part.id),
            what: titled("participant", &part.label, &part.id),
            slots: vec![text("label", &part.label), tags(&part.tags)],
        });
    }
    for msg in &s.messages {
        out.push(Elem {
            id: format!("msg:{}", msg.id),
            what: titled("message", &msg.label, &msg.id),
            slots: vec![
                text("from", &msg.from),
                text("to", &msg.to),
                text("label", &msg.label),
                text("kind", message_kind(msg.kind)),
                tags(&msg.tags),
            ],
        });
    }
    out
}

fn state_elements(s: &State) -> Vec<Elem> {
    let mut out = Vec::new();
    for state in &s.states {
        out.push(Elem {
            id: format!("state:{}", state.id),
            what: titled("state", &state.label, &state.id),
            slots: vec![
                text("label", &state.label),
                flag("initial", state.initial),
                flag("terminal", state.terminal),
                tags(&state.tags),
            ],
        });
    }
    for tr in &s.transitions {
        out.push(Elem {
            id: format!("tr:{}", tr.id),
            what: titled("transition", &tr.event, &tr.id),
            slots: vec![
                text("from", &tr.from),
                text("to", &tr.to),
                text("event", &tr.event),
                opt("guard", &tr.guard),
                tags(&tr.tags),
            ],
        });
    }
    out
}

fn er_elements(er: &Er) -> Vec<Elem> {
    let mut out = Vec::new();
    for entity in &er.entities {
        out.push(Elem {
            id: format!("entity:{}", entity.id),
            what: titled("entity", &entity.label, &entity.id),
            slots: vec![text("label", &entity.label), tags(&entity.tags)],
        });
        for field in &entity.fields {
            out.push(Elem {
                id: format!("field:{}.{}", entity.id, field.name),
                what: titled("field", &field.name, &field.name),
                slots: vec![
                    text("type", &field.ty),
                    text("key", key_kind(field.key)),
                    tags(&field.tags),
                ],
            });
        }
    }
    for rel in &er.relations {
        out.push(Elem {
            id: format!("rel:{}", rel.id),
            what: titled("relation", rel.label.as_deref().unwrap_or(""), &rel.id),
            slots: vec![
                text("from", &rel.from),
                text("to", &rel.to),
                text("cardinality", cardinality(rel.cardinality)),
                opt("label", &rel.label),
                tags(&rel.tags),
            ],
        });
    }
    out
}

fn wireframe_elements(w: &Wireframe) -> Vec<Elem> {
    w.annotations
        .iter()
        .map(|ann| Elem {
            id: format!("ann:{}", ann.id),
            what: titled("annotation", &ann.label, &ann.id),
            slots: vec![
                text("line", ann.line.to_string()),
                text("label", &ann.label),
                tags(&ann.tags),
            ],
        })
        .collect()
}

fn titled(noun: &str, label: &str, id: &str) -> String {
    let name = if label.is_empty() { id } else { label };
    format!("{noun} {name}")
}

fn text(name: &'static str, value: impl AsRef<str>) -> Slot {
    Slot::Text {
        name,
        value: value.as_ref().to_string(),
    }
}

fn opt(name: &'static str, value: &Option<String>) -> Slot {
    let shown = match value {
        Some(s) if !s.is_empty() => s.clone(),
        _ => ABSENT.to_string(),
    };
    text(name, shown)
}

fn flag(name: &'static str, value: bool) -> Slot {
    text(name, if value { "true" } else { "false" })
}

fn tags(values: &[String]) -> Slot {
    Slot::Tags(values.to_vec())
}

fn node_kind(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Actor => "actor",
        NodeKind::System => "system",
        NodeKind::External => "external",
        NodeKind::Container => "container",
        NodeKind::Store => "store",
        NodeKind::Queue => "queue",
        NodeKind::Screen => "screen",
        NodeKind::Component => "component",
    }
}

fn edge_style(style: Option<EdgeStyle>) -> &'static str {
    match style.unwrap_or_default() {
        EdgeStyle::Sync => "sync",
        EdgeStyle::Async => "async",
        EdgeStyle::Data => "data",
    }
}

fn message_kind(kind: MessageKind) -> &'static str {
    match kind {
        MessageKind::Call => "call",
        MessageKind::Return => "return",
        MessageKind::Async => "async",
    }
}

fn key_kind(key: Option<KeyKind>) -> &'static str {
    match key.unwrap_or_default() {
        KeyKind::Pk => "pk",
        KeyKind::Fk => "fk",
        KeyKind::None => "none",
    }
}

fn cardinality(value: Cardinality) -> &'static str {
    match value {
        Cardinality::OneOne => "1-1",
        Cardinality::OneMany => "1-n",
        Cardinality::ManyOne => "n-1",
        Cardinality::ManyMany => "n-n",
    }
}

fn id_set<T>(items: &[T], id: impl Fn(&T) -> &str) -> HashSet<String> {
    items.iter().map(|item| id(item).to_string()).collect()
}

/// Append `prev` items whose id is not already in `cur`, keeping `cur` first.
fn extend_missing<T: Clone>(cur: &mut Vec<T>, prev: &[T], id: impl Fn(&T) -> &str) {
    let have = id_set(cur, &id);
    for item in prev {
        if !have.contains(id(item)) {
            cur.push(item.clone());
        }
    }
}

/// Append removed links whose two endpoints are both in `ends`.
fn restore_links<T: Clone>(
    cur: &mut Vec<T>,
    prev: &[T],
    id: impl Fn(&T) -> &str,
    from: impl Fn(&T) -> &str,
    to: impl Fn(&T) -> &str,
    ends: &HashSet<String>,
) {
    let have = id_set(cur, &id);
    for item in prev {
        if !have.contains(id(item)) && ends.contains(from(item)) && ends.contains(to(item)) {
            cur.push(item.clone());
        }
    }
}

fn merge_graph(cur: &mut Graph, prev: &Graph) {
    extend_missing(&mut cur.groups, &prev.groups, |g| g.id.as_str());
    // Nodes before edges: a removed edge comes back when its removed node did.
    extend_missing(&mut cur.nodes, &prev.nodes, |n| n.id.as_str());
    let ends = id_set(&cur.nodes, |n| n.id.as_str());
    restore_links(
        &mut cur.edges,
        &prev.edges,
        |e| e.id.as_str(),
        |e| e.from.as_str(),
        |e| e.to.as_str(),
        &ends,
    );
}

fn merge_sequence(cur: &mut Sequence, prev: &Sequence) {
    extend_missing(&mut cur.participants, &prev.participants, |p| p.id.as_str());
    let ends = id_set(&cur.participants, |p| p.id.as_str());
    restore_links(
        &mut cur.messages,
        &prev.messages,
        |m| m.id.as_str(),
        |m| m.from.as_str(),
        |m| m.to.as_str(),
        &ends,
    );
}

fn merge_state(cur: &mut State, prev: &State) {
    extend_missing(&mut cur.states, &prev.states, |s| s.id.as_str());
    let ends = id_set(&cur.states, |s| s.id.as_str());
    restore_links(
        &mut cur.transitions,
        &prev.transitions,
        |t| t.id.as_str(),
        |t| t.from.as_str(),
        |t| t.to.as_str(),
        &ends,
    );
}

fn merge_er(cur: &mut Er, prev: &Er) {
    for entity in &mut cur.entities {
        if let Some(old) = prev.entities.iter().find(|e| e.id == entity.id) {
            let have = id_set(&entity.fields, |f| f.name.as_str());
            for field in &old.fields {
                if !have.contains(field.name.as_str()) {
                    entity.fields.push(field.clone());
                }
            }
        }
    }
    extend_missing(&mut cur.entities, &prev.entities, |e| e.id.as_str());
    let ends = id_set(&cur.entities, |e| e.id.as_str());
    restore_links(
        &mut cur.relations,
        &prev.relations,
        |r| r.id.as_str(),
        |r| r.from.as_str(),
        |r| r.to.as_str(),
        &ends,
    );
}

fn merge_wireframe(cur: &mut Wireframe, prev: &Wireframe) {
    let have = id_set(&cur.annotations, |a| a.id.as_str());
    let nlines = cur.lines.len();
    for ann in &prev.annotations {
        if !have.contains(ann.id.as_str()) && usize::from(ann.line) < nlines {
            cur.annotations.push(ann.clone());
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{Change, ElementChange, diff, merged};
    use crate::ir::Diagram;
    use pretty_assertions::assert_eq;
    use serde_json::{Value, json};

    fn diagram(value: Value) -> Diagram {
        serde_json::from_value(value).expect("diagram")
    }

    fn ch(element: &str, change: Change, summary: &str) -> ElementChange {
        ElementChange {
            element: element.to_string(),
            change,
            summary: summary.to_string(),
        }
    }

    #[test]
    fn identical_diagrams_have_no_changes() {
        let prev = diagram(json!({
            "name": "context",
            "kind": "graph",
            "title": "Context",
            "graph": {
                "direction": "LR",
                "nodes": [
                    {"id": "author", "label": "Author", "kind": "actor", "tags": ["R-VIS-001"]}
                ],
                "edges": []
            }
        }));
        let cur = prev.clone();
        assert_eq!(diff(&prev, &cur), Vec::<ElementChange>::new());
        assert_eq!(merged(&prev, &cur), cur);

        let mut titled = cur.clone();
        titled.title = "Renamed".to_string();
        assert_eq!(diff(&prev, &titled), Vec::<ElementChange>::new());
    }

    #[test]
    fn graph_added_removed_and_changed() {
        let prev = diagram(json!({
            "name": "context",
            "kind": "graph",
            "title": "Context",
            "graph": {
                "direction": "LR",
                "groups": [
                    {"id": "core", "label": "Core", "tags": ["R-VIS-001"]}
                ],
                "nodes": [
                    {"id": "author", "label": "Author", "kind": "actor", "group": "core", "tags": ["R-VIS-001"]},
                    {"id": "system", "label": "doc-approvals", "kind": "system", "tags": ["R-VIS-002"]},
                    {"id": "smtp", "label": "SMTP relay", "kind": "external", "tags": ["R-VIS-004"]}
                ],
                "edges": [
                    {"id": "submit", "from": "author", "to": "system", "label": "submits", "style": "sync", "tags": ["R-VIS-001"]},
                    {"id": "notify", "from": "system", "to": "smtp", "label": "notifies", "style": "async", "tags": ["R-VIS-004"]}
                ]
            }
        }));
        let cur = diagram(json!({
            "name": "context",
            "kind": "graph",
            "title": "Context v2",
            "graph": {
                "direction": "TB",
                "groups": [
                    {"id": "core", "label": "Platform", "tags": ["R-VIS-001"]},
                    {"id": "extra", "label": "Extra", "tags": ["R-VIS-005"]}
                ],
                "nodes": [
                    {"id": "author", "label": "Author", "kind": "actor", "group": "core", "tags": ["R-VIS-001"]},
                    {"id": "system", "label": "doc-approvals", "kind": "container", "group": "extra", "tags": ["R-VIS-002"]},
                    {"id": "mailer", "label": "Mailer", "kind": "external", "tags": ["R-VIS-004"]}
                ],
                "edges": [
                    {"id": "submit", "from": "author", "to": "system", "label": "sends", "style": "sync", "tags": ["R-VIS-004", "R-VIS-001"]}
                ]
            }
        }));
        assert_eq!(
            diff(&prev, &cur),
            vec![
                ch("group:core", Change::Changed, "label Core → Platform"),
                ch("group:extra", Change::Added, "added group Extra"),
                ch(
                    "node:system",
                    Change::Changed,
                    "kind system → container; group — → extra"
                ),
                ch("node:mailer", Change::Added, "added node Mailer"),
                ch(
                    "edge:submit",
                    Change::Changed,
                    "label submits → sends; tags +R-VIS-004"
                ),
                ch("node:smtp", Change::Removed, "removed node SMTP relay"),
                ch("edge:notify", Change::Removed, "removed edge notifies"),
            ]
        );
    }

    #[test]
    fn sequence_added_removed_and_changed() {
        let prev = diagram(json!({
            "name": "sign-in",
            "kind": "sequence",
            "title": "Sign in",
            "sequence": {
                "participants": [
                    {"id": "browser", "label": "Browser", "tags": ["R-ARC-001"]},
                    {"id": "api", "label": "API", "tags": ["R-ARC-002"]},
                    {"id": "sso", "label": "SSO", "tags": ["R-ARC-003"]}
                ],
                "messages": [
                    {"id": "login", "from": "browser", "to": "api", "label": "POST /login", "kind": "call", "tags": ["R-ARC-001"]},
                    {"id": "check", "from": "api", "to": "sso", "label": "check", "kind": "call", "tags": ["R-ARC-003"]}
                ]
            }
        }));
        let cur = diagram(json!({
            "name": "sign-in",
            "kind": "sequence",
            "title": "Sign in v2",
            "sequence": {
                "participants": [
                    {"id": "browser", "label": "Web", "tags": ["R-ARC-001"]},
                    {"id": "api", "label": "API", "tags": ["R-ARC-002"]},
                    {"id": "worker", "label": "Worker", "tags": ["R-ARC-004"]}
                ],
                "messages": [
                    {"id": "login", "from": "browser", "to": "api", "label": "POST /sign-in", "kind": "async", "tags": ["R-ARC-001"]},
                    {"id": "ack", "from": "api", "to": "browser", "label": "ok", "kind": "return", "tags": ["R-ARC-002"]}
                ]
            }
        }));
        assert_eq!(
            diff(&prev, &cur),
            vec![
                ch("part:browser", Change::Changed, "label Browser → Web"),
                ch("part:worker", Change::Added, "added participant Worker"),
                ch(
                    "msg:login",
                    Change::Changed,
                    "label POST /login → POST /sign-in; kind call → async"
                ),
                ch("msg:ack", Change::Added, "added message ok"),
                ch("part:sso", Change::Removed, "removed participant SSO"),
                ch("msg:check", Change::Removed, "removed message check"),
            ]
        );
    }

    #[test]
    fn state_added_removed_and_changed() {
        let prev = diagram(json!({
            "name": "doc-lifecycle",
            "kind": "state",
            "title": "Document lifecycle",
            "state": {
                "entity": "Document",
                "states": [
                    {"id": "draft", "label": "Draft", "initial": true, "tags": ["R-CON-003"]},
                    {"id": "review", "label": "In Review", "tags": ["R-CON-004"]},
                    {"id": "approved", "label": "Approved", "terminal": true, "tags": ["R-CON-006"]}
                ],
                "transitions": [
                    {"id": "submit", "from": "draft", "to": "review", "event": "submit", "tags": ["R-CON-005"]},
                    {"id": "approve", "from": "review", "to": "approved", "event": "approve", "guard": "ok", "tags": ["R-CON-007"]}
                ]
            }
        }));
        let cur = diagram(json!({
            "name": "doc-lifecycle",
            "kind": "state",
            "title": "Document lifecycle",
            "state": {
                "entity": "Doc",
                "states": [
                    {"id": "draft", "label": "Started", "initial": false, "tags": ["R-CON-003"]},
                    {"id": "review", "label": "In Review", "terminal": true, "tags": ["R-CON-004"]},
                    {"id": "rejected", "label": "Rejected", "terminal": true, "tags": ["R-CON-009"]}
                ],
                "transitions": [
                    {"id": "submit", "from": "draft", "to": "review", "event": "send", "guard": "ready", "tags": ["R-CON-005"]},
                    {"id": "reject", "from": "review", "to": "rejected", "event": "reject", "tags": ["R-CON-008"]}
                ]
            }
        }));
        assert_eq!(
            diff(&prev, &cur),
            vec![
                ch(
                    "state:draft",
                    Change::Changed,
                    "label Draft → Started; initial true → false"
                ),
                ch("state:review", Change::Changed, "terminal false → true"),
                ch("state:rejected", Change::Added, "added state Rejected"),
                ch(
                    "tr:submit",
                    Change::Changed,
                    "event submit → send; guard — → ready"
                ),
                ch("tr:reject", Change::Added, "added transition reject"),
                ch("state:approved", Change::Removed, "removed state Approved"),
                ch("tr:approve", Change::Removed, "removed transition approve"),
            ]
        );
    }

    #[test]
    fn er_added_removed_and_changed() {
        let prev = diagram(json!({
            "name": "documents",
            "kind": "er",
            "title": "Documents",
            "er": {
                "entities": [
                    {
                        "id": "user",
                        "label": "User",
                        "tags": ["R-CON-001"],
                        "fields": [
                            {"name": "id", "type": "uuid", "key": "pk"},
                            {"name": "email", "type": "text"},
                            {"name": "name", "type": "text"},
                            {"name": "age", "type": "int"}
                        ]
                    },
                    {
                        "id": "order",
                        "label": "Order",
                        "tags": ["R-CON-002"],
                        "fields": [
                            {"name": "id", "type": "uuid", "key": "pk"}
                        ]
                    }
                ],
                "relations": [
                    {"id": "alias", "from": "user", "to": "user", "cardinality": "1-1", "label": "alias", "tags": ["R-CON-006"]},
                    {"id": "placed", "from": "user", "to": "order", "cardinality": "1-n", "label": "placed", "tags": ["R-CON-003"]}
                ]
            }
        }));
        let cur = diagram(json!({
            "name": "documents",
            "kind": "er",
            "title": "Accounts",
            "er": {
                "entities": [
                    {
                        "id": "user",
                        "label": "Account",
                        "tags": ["R-CON-001"],
                        "fields": [
                            {"name": "id", "type": "ulid", "key": "fk"},
                            {"name": "name", "type": "text"}
                        ]
                    },
                    {
                        "id": "invoice",
                        "label": "Invoice",
                        "tags": ["R-CON-004"],
                        "fields": [
                            {"name": "id", "type": "uuid", "key": "pk"}
                        ]
                    }
                ],
                "relations": [
                    {"id": "alias", "from": "user", "to": "user", "cardinality": "n-n", "label": "alias", "tags": ["R-CON-006"]},
                    {"id": "billed", "from": "user", "to": "invoice", "cardinality": "1-1", "label": "billed", "tags": ["R-CON-005"]}
                ]
            }
        }));
        assert_eq!(
            diff(&prev, &cur),
            vec![
                ch("entity:user", Change::Changed, "label User → Account"),
                ch(
                    "field:user.id",
                    Change::Changed,
                    "type uuid → ulid; key pk → fk"
                ),
                ch("entity:invoice", Change::Added, "added entity Invoice"),
                ch("field:invoice.id", Change::Added, "added field id"),
                ch("rel:alias", Change::Changed, "cardinality 1-1 → n-n"),
                ch("rel:billed", Change::Added, "added relation billed"),
                ch("field:user.email", Change::Removed, "removed field email"),
                ch("field:user.age", Change::Removed, "removed field age"),
                ch("entity:order", Change::Removed, "removed entity Order"),
                ch("field:order.id", Change::Removed, "removed field id"),
                ch("rel:placed", Change::Removed, "removed relation placed"),
            ]
        );
    }

    #[test]
    fn wireframe_added_removed_and_changed() {
        let prev = diagram(json!({
            "name": "story-001-sign-in",
            "kind": "wireframe",
            "title": "Sign in",
            "wireframe": {
                "screen": "Sign in",
                "lines": ["Email [____]", "Password [____]", "[ Sign in ]"],
                "annotations": [
                    {"id": "email", "line": 0, "label": "work email", "tags": ["R-STY-001"]},
                    {"id": "submit", "line": 2, "label": "signs in", "tags": ["AC1"]},
                    {"id": "extra", "line": 1, "label": "hint", "tags": ["R-STY-002"]}
                ]
            }
        }));
        let cur = diagram(json!({
            "name": "story-001-sign-in",
            "kind": "wireframe",
            "title": "Sign in v2",
            "wireframe": {
                "screen": "Log in",
                "lines": ["Email [____]", "Password [________]", "[ Sign in ]"],
                "annotations": [
                    {"id": "email", "line": 1, "label": "work address", "tags": ["R-STY-001"]},
                    {"id": "submit", "line": 2, "label": "signs in", "tags": ["AC1"]},
                    {"id": "note", "line": 0, "label": "banner", "tags": ["R-STY-003"]}
                ]
            }
        }));
        assert_eq!(
            diff(&prev, &cur),
            vec![
                ch("screen:story-001-sign-in", Change::Changed, "lines changed"),
                ch(
                    "ann:email",
                    Change::Changed,
                    "line 0 → 1; label work email → work address"
                ),
                ch("ann:note", Change::Added, "added annotation banner"),
                ch("ann:extra", Change::Removed, "removed annotation hint"),
            ]
        );
    }

    #[test]
    fn wireframe_screen_label_when_lines_match() {
        let prev = diagram(json!({
            "name": "story-001-sign-in",
            "kind": "wireframe",
            "title": "Sign in",
            "wireframe": {
                "screen": "Sign in",
                "lines": ["Email [____]", "Password [____]", "[ Sign in ]"],
                "annotations": [
                    {"id": "email", "line": 0, "label": "work email", "tags": ["R-STY-001"]}
                ]
            }
        }));
        let mut cur = prev.clone();
        cur.wireframe.as_mut().expect("wireframe").screen = "Log in".to_string();
        assert_eq!(
            diff(&prev, &cur),
            vec![ch(
                "screen:story-001-sign-in",
                Change::Changed,
                "screen Sign in → Log in"
            )]
        );
    }

    #[test]
    fn edge_endpoint_change() {
        let prev = diagram(json!({
            "name": "context",
            "kind": "graph",
            "title": "Context",
            "graph": {
                "direction": "LR",
                "nodes": [
                    {"id": "author", "label": "Author", "kind": "actor", "tags": ["R-VIS-001"]},
                    {"id": "system", "label": "API", "kind": "system", "tags": ["R-VIS-002"]},
                    {"id": "mailer", "label": "Mailer", "kind": "external", "tags": ["R-VIS-004"]}
                ],
                "edges": [
                    {"id": "submit", "from": "author", "to": "system", "label": "submits", "tags": ["R-VIS-001"]}
                ]
            }
        }));
        let cur = diagram(json!({
            "name": "context",
            "kind": "graph",
            "title": "Context",
            "graph": {
                "direction": "LR",
                "nodes": [
                    {"id": "author", "label": "Author", "kind": "actor", "tags": ["R-VIS-001"]},
                    {"id": "system", "label": "API", "kind": "system", "tags": ["R-VIS-002"]},
                    {"id": "mailer", "label": "Mailer", "kind": "external", "tags": ["R-VIS-004"]}
                ],
                "edges": [
                    {"id": "submit", "from": "author", "to": "mailer", "label": "submits", "tags": ["R-VIS-001"]}
                ]
            }
        }));
        assert_eq!(
            diff(&prev, &cur),
            vec![ch("edge:submit", Change::Changed, "to system → mailer")]
        );
        assert_eq!(merged(&prev, &cur), cur);
    }

    #[test]
    fn tag_order_is_not_a_change() {
        let prev = diagram(json!({
            "name": "context",
            "kind": "graph",
            "title": "Context",
            "graph": {
                "direction": "LR",
                "groups": [
                    {"id": "core", "label": "Core", "tags": ["R-VIS-001", "R-VIS-002"]}
                ],
                "nodes": [
                    {"id": "author", "label": "Author", "kind": "actor", "tags": ["R-VIS-002", "R-VIS-001"]}
                ],
                "edges": [
                    {"id": "submit", "from": "author", "to": "author", "label": "loops", "tags": ["R-VIS-001", "?Q-VIS-009"]}
                ]
            }
        }));
        let cur = diagram(json!({
            "name": "context",
            "kind": "graph",
            "title": "Context",
            "graph": {
                "direction": "LR",
                "groups": [
                    {"id": "core", "label": "Core", "tags": ["R-VIS-002", "R-VIS-001"]}
                ],
                "nodes": [
                    {"id": "author", "label": "Author", "kind": "actor", "tags": ["R-VIS-001", "R-VIS-002"]}
                ],
                "edges": [
                    {"id": "submit", "from": "author", "to": "author", "label": "loops", "tags": ["?Q-VIS-009", "R-VIS-001"]}
                ]
            }
        }));
        assert_eq!(diff(&prev, &cur), Vec::<ElementChange>::new());
        assert_eq!(merged(&prev, &cur), cur);
    }

    #[test]
    fn defaults_and_empty_label_are_not_changes() {
        let prev = diagram(json!({
            "name": "context",
            "kind": "graph",
            "title": "Context",
            "graph": {
                "direction": "LR",
                "nodes": [
                    {"id": "author", "label": "Author", "kind": "actor", "tags": ["R-VIS-001"]}
                ],
                "edges": [
                    {"id": "submit", "from": "author", "to": "author", "tags": ["R-VIS-001"]}
                ]
            }
        }));
        let cur = diagram(json!({
            "name": "context",
            "kind": "graph",
            "title": "Context",
            "graph": {
                "direction": "LR",
                "nodes": [
                    {"id": "author", "label": "Author", "kind": "actor", "tags": ["R-VIS-001"]}
                ],
                "edges": [
                    {"id": "submit", "from": "author", "to": "author", "label": "", "style": "sync", "tags": ["R-VIS-001"]}
                ]
            }
        }));
        assert_eq!(diff(&prev, &cur), Vec::<ElementChange>::new());

        let prev_er = diagram(json!({
            "name": "documents",
            "kind": "er",
            "title": "Documents",
            "er": {
                "entities": [{
                    "id": "user",
                    "label": "User",
                    "tags": ["R-CON-001"],
                    "fields": [{"name": "email", "type": "text"}]
                }],
                "relations": []
            }
        }));
        let cur_er = diagram(json!({
            "name": "documents",
            "kind": "er",
            "title": "Documents",
            "er": {
                "entities": [{
                    "id": "user",
                    "label": "User",
                    "tags": ["R-CON-001"],
                    "fields": [{"name": "email", "type": "text", "key": "none", "tags": []}]
                }],
                "relations": []
            }
        }));
        assert_eq!(diff(&prev_er, &cur_er), Vec::<ElementChange>::new());
    }

    #[test]
    fn changed_summary_stops_at_two_fields() {
        let prev = diagram(json!({
            "name": "context",
            "kind": "graph",
            "title": "Context",
            "graph": {
                "direction": "LR",
                "nodes": [
                    {"id": "author", "label": "Author", "kind": "actor", "tags": ["R-VIS-001"]},
                    {"id": "system", "label": "API", "kind": "system", "tags": ["R-VIS-002"]}
                ],
                "edges": [
                    {"id": "submit", "from": "author", "to": "system", "label": "submits", "style": "sync", "tags": ["R-VIS-001"]}
                ]
            }
        }));
        let cur = diagram(json!({
            "name": "context",
            "kind": "graph",
            "title": "Context",
            "graph": {
                "direction": "LR",
                "nodes": [
                    {"id": "author", "label": "Author", "kind": "actor", "tags": ["R-VIS-001"]},
                    {"id": "system", "label": "API", "kind": "system", "tags": ["R-VIS-002"]}
                ],
                "edges": [
                    {"id": "submit", "from": "author", "to": "system", "label": "sends", "style": "async", "tags": ["R-VIS-001", "R-VIS-004"]}
                ]
            }
        }));
        assert_eq!(
            diff(&prev, &cur),
            vec![ch(
                "edge:submit",
                Change::Changed,
                "label submits → sends; style sync → async"
            )]
        );
    }

    #[test]
    fn kind_change_lists_every_element() {
        let prev = diagram(json!({
            "name": "box",
            "kind": "graph",
            "title": "Graph",
            "graph": {
                "direction": "LR",
                "nodes": [
                    {"id": "a", "label": "A", "kind": "system", "tags": ["R-VIS-001"]},
                    {"id": "b", "label": "B", "kind": "system", "tags": ["R-VIS-002"]}
                ],
                "edges": [
                    {"id": "e", "from": "a", "to": "b", "label": "goes", "tags": ["R-VIS-003"]}
                ]
            }
        }));
        let cur = diagram(json!({
            "name": "box",
            "kind": "sequence",
            "title": "Sequence",
            "sequence": {
                "participants": [
                    {"id": "a", "label": "A", "tags": ["R-ARC-001"]},
                    {"id": "c", "label": "C", "tags": ["R-ARC-002"]}
                ],
                "messages": [
                    {"id": "m", "from": "a", "to": "c", "label": "hi", "kind": "call", "tags": ["R-ARC-001"]}
                ]
            }
        }));
        assert_eq!(
            diff(&prev, &cur),
            vec![
                ch("part:a", Change::Added, "added participant A"),
                ch("part:c", Change::Added, "added participant C"),
                ch("msg:m", Change::Added, "added message hi"),
                ch("node:a", Change::Removed, "removed node A"),
                ch("node:b", Change::Removed, "removed node B"),
                ch("edge:e", Change::Removed, "removed edge goes"),
            ]
        );
        assert_eq!(merged(&prev, &cur), cur);
    }

    #[test]
    fn merged_puts_back_removed_node_and_edge() {
        let prev = diagram(json!({
            "name": "context",
            "kind": "graph",
            "title": "Old",
            "graph": {
                "direction": "LR",
                "groups": [
                    {"id": "core", "label": "Core", "tags": ["R-VIS-001"]}
                ],
                "nodes": [
                    {"id": "mailer", "label": "Mailer", "kind": "external", "group": "core", "tags": ["R-VIS-004"]},
                    {"id": "api", "label": "API", "kind": "system", "tags": ["R-VIS-002"]},
                    {"id": "worker", "label": "Worker", "kind": "component", "group": "core", "tags": ["R-VIS-006"]}
                ],
                "edges": [
                    {"id": "send", "from": "mailer", "to": "api", "label": "sends", "tags": ["R-VIS-004"]},
                    {"id": "hop", "from": "api", "to": "worker", "label": "runs", "tags": ["R-VIS-006"]},
                    {"id": "ghost", "from": "mailer", "to": "nowhere", "label": "lost", "tags": ["R-VIS-009"]}
                ]
            }
        }));
        let cur = diagram(json!({
            "name": "context",
            "kind": "graph",
            "title": "New",
            "graph": {
                "direction": "TB",
                "groups": [
                    {"id": "edge-tier", "label": "Edge", "tags": ["R-VIS-008"]}
                ],
                "nodes": [
                    {"id": "audit", "label": "Audit", "kind": "store", "group": "edge-tier", "tags": ["R-VIS-007"]},
                    {"id": "mailer", "label": "Mail", "kind": "external", "tags": ["R-VIS-004"]},
                    {"id": "api", "label": "API", "kind": "system", "tags": ["R-VIS-002"]}
                ],
                "edges": [
                    {"id": "send", "from": "mailer", "to": "api", "label": "sends", "tags": ["R-VIS-004"]},
                    {"id": "ping", "from": "audit", "to": "mailer", "label": "pings", "tags": ["R-VIS-007"]}
                ]
            }
        }));
        let merged = merged(&prev, &cur);
        let g = merged.graph.as_ref().expect("graph");
        assert_eq!(merged.title, "New");
        assert_eq!(
            g.groups
                .iter()
                .map(|group| group.id.as_str())
                .collect::<Vec<_>>(),
            vec!["edge-tier", "core"]
        );
        assert_eq!(
            g.nodes
                .iter()
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            vec!["audit", "mailer", "api", "worker"]
        );
        assert_eq!(
            g.edges
                .iter()
                .map(|edge| edge.id.as_str())
                .collect::<Vec<_>>(),
            vec!["send", "ping", "hop"]
        );
        assert_eq!(
            g.nodes
                .iter()
                .find(|n| n.id == "mailer")
                .expect("mailer")
                .label,
            "Mail"
        );
        assert_eq!(
            g.nodes
                .iter()
                .find(|n| n.id == "worker")
                .expect("worker")
                .label,
            "Worker"
        );
        assert!(g.direction == crate::ir::Direction::TB);
    }

    #[test]
    fn merged_appends_removed_fields_and_skips_dangling_relation() {
        let prev = diagram(json!({
            "name": "documents",
            "kind": "er",
            "title": "Old",
            "er": {
                "entities": [
                    {
                        "id": "user",
                        "label": "User",
                        "tags": ["R-CON-001"],
                        "fields": [
                            {"name": "id", "type": "uuid", "key": "pk"},
                            {"name": "email", "type": "text"},
                            {"name": "name", "type": "text"},
                            {"name": "age", "type": "int"}
                        ]
                    },
                    {
                        "id": "legacy",
                        "label": "Legacy",
                        "tags": ["R-CON-002"],
                        "fields": [
                            {"name": "id", "type": "uuid", "key": "pk"}
                        ]
                    }
                ],
                "relations": [
                    {"id": "old-link", "from": "user", "to": "legacy", "cardinality": "1-n", "label": "had", "tags": ["R-CON-003"]},
                    {"id": "dangling", "from": "user", "to": "missing", "cardinality": "1-1", "label": "nope", "tags": ["R-CON-009"]}
                ]
            }
        }));
        let cur = diagram(json!({
            "name": "documents",
            "kind": "er",
            "title": "New",
            "er": {
                "entities": [
                    {
                        "id": "user",
                        "label": "Account",
                        "tags": ["R-CON-001"],
                        "fields": [
                            {"name": "id", "type": "uuid", "key": "pk"},
                            {"name": "name", "type": "text"}
                        ]
                    }
                ],
                "relations": [
                    {"id": "new-link", "from": "user", "to": "user", "cardinality": "1-1", "label": "self", "tags": ["R-CON-004"]}
                ]
            }
        }));
        let er = merged(&prev, &cur).er.expect("er");
        assert_eq!(
            er.entities
                .iter()
                .map(|e| e.id.as_str())
                .collect::<Vec<_>>(),
            vec!["user", "legacy"]
        );
        assert_eq!(er.entities[0].label, "Account");
        assert_eq!(
            er.entities[0]
                .fields
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>(),
            vec!["id", "name", "email", "age"]
        );
        assert_eq!(er.entities[0].fields[2].ty, "text");
        assert_eq!(er.entities[1].label, "Legacy");
        assert_eq!(
            er.relations
                .iter()
                .map(|r| r.id.as_str())
                .collect::<Vec<_>>(),
            vec!["new-link", "old-link"]
        );
    }

    #[test]
    fn merged_restores_annotations_whose_line_exists() {
        let prev = diagram(json!({
            "name": "story-001-sign-in",
            "kind": "wireframe",
            "title": "Old",
            "wireframe": {
                "screen": "Sign in",
                "lines": ["a", "b", "c", "d"],
                "annotations": [
                    {"id": "keep", "line": 0, "label": "Keep", "tags": ["R-STY-001"]},
                    {"id": "faded", "line": 1, "label": "Faded", "tags": ["R-STY-002"]},
                    {"id": "lost", "line": 3, "label": "Lost", "tags": ["R-STY-003"]}
                ]
            }
        }));
        let cur = diagram(json!({
            "name": "story-001-sign-in",
            "kind": "wireframe",
            "title": "New",
            "wireframe": {
                "screen": "Log in",
                "lines": ["a2", "b2"],
                "annotations": [
                    {"id": "keep", "line": 0, "label": "Kept", "tags": ["R-STY-001"]},
                    {"id": "note", "line": 0, "label": "Note", "tags": ["R-STY-004"]}
                ]
            }
        }));
        let merged = merged(&prev, &cur);
        let w = merged.wireframe.as_ref().expect("wireframe");
        assert_eq!(w.lines, vec!["a2".to_string(), "b2".to_string()]);
        assert_eq!(w.screen, "Log in");
        assert_eq!(
            w.annotations
                .iter()
                .map(|a| a.id.as_str())
                .collect::<Vec<_>>(),
            vec!["keep", "note", "faded"]
        );
        assert_eq!(w.annotations[0].label, "Kept");
        assert_eq!(w.annotations[2].label, "Faded");
    }

    #[test]
    fn merged_restores_messages_and_transitions() {
        let prev_seq = diagram(json!({
            "name": "sign-in",
            "kind": "sequence",
            "title": "Old",
            "sequence": {
                "participants": [
                    {"id": "a", "label": "A", "tags": ["R-ARC-001"]},
                    {"id": "b", "label": "B", "tags": ["R-ARC-002"]}
                ],
                "messages": [
                    {"id": "m", "from": "a", "to": "b", "label": "hi", "kind": "call", "tags": ["R-ARC-001"]},
                    {"id": "ghost", "from": "a", "to": "missing", "label": "nope", "kind": "call", "tags": ["R-ARC-009"]}
                ]
            }
        }));
        let cur_seq = diagram(json!({
            "name": "sign-in",
            "kind": "sequence",
            "title": "New",
            "sequence": {
                "participants": [
                    {"id": "a", "label": "A", "tags": ["R-ARC-001"]}
                ],
                "messages": []
            }
        }));
        let seq = merged(&prev_seq, &cur_seq).sequence.expect("sequence");
        assert_eq!(
            seq.participants
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "b"]
        );
        assert_eq!(
            seq.messages
                .iter()
                .map(|m| m.id.as_str())
                .collect::<Vec<_>>(),
            vec!["m"]
        );

        let prev_state = diagram(json!({
            "name": "life",
            "kind": "state",
            "title": "Old",
            "state": {
                "entity": "Doc",
                "states": [
                    {"id": "a", "label": "A", "tags": ["R-CON-001"]},
                    {"id": "b", "label": "B", "tags": ["R-CON-002"]}
                ],
                "transitions": [
                    {"id": "t", "from": "a", "to": "b", "event": "go", "tags": ["R-CON-003"]},
                    {"id": "ghost", "from": "a", "to": "missing", "event": "nope", "tags": ["R-CON-009"]}
                ]
            }
        }));
        let cur_state = diagram(json!({
            "name": "life",
            "kind": "state",
            "title": "New",
            "state": {
                "entity": "Doc",
                "states": [
                    {"id": "a", "label": "A", "tags": ["R-CON-001"]}
                ],
                "transitions": []
            }
        }));
        let state = merged(&prev_state, &cur_state).state.expect("state");
        assert_eq!(
            state
                .states
                .iter()
                .map(|s| s.id.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "b"]
        );
        assert_eq!(
            state
                .transitions
                .iter()
                .map(|t| t.id.as_str())
                .collect::<Vec<_>>(),
            vec!["t"]
        );
    }
}
