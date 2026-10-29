//! DOT and Mermaid export (spec/07 §1, File › Export Diagrams…).

use crate::ir::{
    Body, Cardinality, Diagram, Direction, Edge, EdgeStyle, Entity, Er, Field, Graph, Group,
    KeyKind, MessageKind, Node, NodeKind, Relation, Sequence, State, Transition,
};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExportError {
    /// Wireframes have no graph form; they are exported as their text rendering.
    #[error("a {0} diagram cannot be exported as {1}")]
    Unsupported(&'static str, &'static str),
    #[error("diagram `{0}` has no body for its kind")]
    MissingBody(String),
}

/// Graphviz DOT (spec/07 §1: File › Export Diagrams…).
pub fn to_dot(d: &Diagram) -> Result<String, ExportError> {
    let mut out = Buf::new();
    match d.body() {
        None => return Err(ExportError::MissingBody(d.name.clone())),
        Some(Body::Sequence(_)) => return Err(ExportError::Unsupported("sequence", "DOT")),
        Some(Body::Wireframe(_)) => return Err(ExportError::Unsupported("wireframe", "DOT")),
        Some(Body::Graph(g)) => {
            open_dot(&mut out, d, rankdir(g.direction));
            write_dot_graph(&mut out, g);
        }
        Some(Body::State(s)) => {
            // State has no direction; the spec example runs left to right.
            open_dot(&mut out, d, "LR");
            write_dot_state(&mut out, s);
        }
        Some(Body::Er(e)) => {
            open_dot(&mut out, d, "LR");
            write_dot_er(&mut out, e);
        }
    }
    out.push(0, "}");
    Ok(out.finish())
}

/// Mermaid (`flowchart`, `sequenceDiagram`, `stateDiagram-v2`, `erDiagram`).
pub fn to_mermaid(d: &Diagram) -> Result<String, ExportError> {
    let mut out = Buf::new();
    match d.body() {
        None => return Err(ExportError::MissingBody(d.name.clone())),
        Some(Body::Wireframe(_)) => return Err(ExportError::Unsupported("wireframe", "Mermaid")),
        Some(Body::Graph(g)) => write_mermaid_graph(&mut out, g),
        Some(Body::Sequence(s)) => write_mermaid_sequence(&mut out, s),
        Some(Body::State(s)) => write_mermaid_state(&mut out, s),
        Some(Body::Er(e)) => write_mermaid_er(&mut out, e),
    }
    Ok(out.finish())
}

struct Buf {
    lines: Vec<String>,
}

impl Buf {
    fn new() -> Buf {
        Buf { lines: Vec::new() }
    }

    fn push(&mut self, indent: usize, text: impl AsRef<str>) {
        let mut line = "  ".repeat(indent);
        line.push_str(text.as_ref());
        self.lines.push(line);
    }

    fn finish(self) -> String {
        let mut text = self.lines.join("\n");
        text.push('\n');
        text
    }
}

fn rankdir(direction: Direction) -> &'static str {
    match direction {
        Direction::LR => "LR",
        Direction::TB => "TB",
    }
}

/// DOT quoted-string escapes. Record labels also treat `{ } | < >` as syntax.
fn escape_dot(s: &str, record: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' | '"' => {
                out.push('\\');
                out.push(c);
            }
            '|' | '{' | '}' | '<' | '>' if record => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            _ => out.push(c),
        }
    }
    out
}

fn qid(id: &str) -> String {
    let id = escape_dot(id, false);
    format!("\"{id}\"")
}

/// Mermaid identifiers: IR ids are `[a-z][a-z0-9_-]*`; `-` is not legal there.
fn mid(id: &str) -> String {
    id.replace('-', "_")
}

fn with_tags(base: &str, tags: &[String]) -> String {
    if tags.is_empty() {
        return base.to_string();
    }
    let list = tags.join(", ");
    if base.is_empty() {
        list
    } else {
        format!("{base}\n{list}")
    }
}

fn dot_label(base: &str, tags: &[String]) -> String {
    escape_dot(&with_tags(base, tags), false)
}

fn quote_mermaid(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "#quot;"))
}

fn mermaid_label(base: &str, tags: &[String]) -> String {
    quote_mermaid(&with_tags(base, tags).replace('\n', "<br/>"))
}

fn partition<'a>(
    groups: &'a [Group],
    nodes: &'a [Node],
) -> (Vec<(&'a Group, Vec<&'a Node>)>, Vec<&'a Node>) {
    let mut grouped: Vec<(&Group, Vec<&Node>)> = groups.iter().map(|g| (g, Vec::new())).collect();
    let mut loose = Vec::new();
    for node in nodes {
        let found = node
            .group
            .as_ref()
            .and_then(|id| grouped.iter().position(|(g, _)| g.id == *id));
        if let Some(index) = found {
            grouped[index].1.push(node);
        } else {
            loose.push(node);
        }
    }
    (grouped, loose)
}

fn open_dot(out: &mut Buf, d: &Diagram, rankdir: &str) {
    let name = escape_dot(&d.name, false);
    out.push(0, format!("digraph \"{name}\" {{"));
    let title = escape_dot(&d.title, false);
    out.push(1, format!("label=\"{title}\";"));
    out.push(1, format!("rankdir={rankdir};"));
}

fn node_shape(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Actor => "shape=plaintext",
        NodeKind::Store => "shape=cylinder",
        NodeKind::Queue => "shape=cds",
        NodeKind::External => "shape=box, style=dashed",
        NodeKind::System | NodeKind::Container | NodeKind::Screen | NodeKind::Component => {
            "shape=box, style=rounded"
        }
    }
}

fn dot_node(n: &Node) -> String {
    let base = if n.kind == NodeKind::Actor {
        format!("◉ {}", n.label)
    } else {
        n.label.clone()
    };
    let label = dot_label(&base, &n.tags);
    let id = qid(&n.id);
    let shape = node_shape(n.kind);
    format!("{id} [label=\"{label}\", {shape}];")
}

fn dot_edge(
    from: &str,
    to: &str,
    label: Option<&str>,
    tags: &[String],
    style: Option<EdgeStyle>,
) -> String {
    let mut attrs = Vec::new();
    if label.is_some_and(|s| !s.is_empty()) || !tags.is_empty() {
        let text = dot_label(label.unwrap_or(""), tags);
        attrs.push(format!("label=\"{text}\""));
    }
    match style {
        Some(EdgeStyle::Async) => {
            attrs.push("style=dashed".to_string());
            attrs.push("arrowhead=empty".to_string());
        }
        Some(EdgeStyle::Data) => attrs.push("style=dotted".to_string()),
        Some(EdgeStyle::Sync) | None => {}
    }
    let from = qid(from);
    let to = qid(to);
    if attrs.is_empty() {
        format!("{from} -> {to};")
    } else {
        let attrs = attrs.join(", ");
        format!("{from} -> {to} [{attrs}];")
    }
}

fn write_dot_graph(out: &mut Buf, g: &Graph) {
    let (groups, loose) = partition(&g.groups, &g.nodes);
    for (group, members) in groups {
        let id = escape_dot(&group.id, false);
        out.push(1, format!("subgraph \"cluster_{id}\" {{"));
        let label = dot_label(&group.label, &group.tags);
        out.push(2, format!("label=\"{label}\";"));
        for node in members {
            out.push(2, dot_node(node));
        }
        out.push(1, "}");
    }
    for node in loose {
        out.push(1, dot_node(node));
    }
    for edge in &g.edges {
        out.push(
            1,
            dot_edge(
                &edge.from,
                &edge.to,
                edge.label.as_deref(),
                &edge.tags,
                edge.style,
            ),
        );
    }
}

fn write_dot_state(out: &mut Buf, s: &State) {
    if s.states.iter().any(|st| st.initial) {
        out.push(1, "__start [shape=point];");
    }
    for st in &s.states {
        let label = dot_label(&st.label, &st.tags);
        let id = qid(&st.id);
        if st.terminal {
            out.push(
                1,
                format!("{id} [label=\"{label}\", shape=box, style=rounded, peripheries=2];"),
            );
        } else {
            out.push(
                1,
                format!("{id} [label=\"{label}\", shape=box, style=rounded];"),
            );
        }
    }
    for st in s.states.iter().filter(|st| st.initial) {
        let id = qid(&st.id);
        out.push(1, format!("__start -> {id};"));
    }
    for t in &s.transitions {
        let base = transition_label(t);
        out.push(1, dot_edge(&t.from, &t.to, Some(&base), &t.tags, None));
    }
}

fn transition_label(t: &Transition) -> String {
    match t.guard.as_deref().filter(|g| !g.is_empty()) {
        Some(guard) => format!("{} [{guard}]", t.event),
        None => t.event.clone(),
    }
}

/// `PK name : type` (spec/07 §4.4). `none` and a missing key print no prefix.
fn field_line(f: &Field) -> String {
    let prefix = match f.key {
        Some(KeyKind::Pk) => "PK ",
        Some(KeyKind::Fk) => "FK ",
        Some(KeyKind::None) | None => "",
    };
    format!("{prefix}{} : {}", f.name, f.ty)
}

fn record_label(entity: &Entity) -> String {
    let mut parts = Vec::with_capacity(1 + entity.fields.len());
    parts.push(escape_dot(&with_tags(&entity.label, &entity.tags), true));
    for field in &entity.fields {
        parts.push(escape_dot(
            &with_tags(&field_line(field), &field.tags),
            true,
        ));
    }
    let body = parts.join("|");
    format!("{{{body}}}")
}

fn relation_text(r: &Relation) -> String {
    let (from, to) = r.cardinality.ends();
    match r.label.as_deref().filter(|s| !s.is_empty()) {
        Some(label) => format!("{from}──{to} {label}"),
        None => format!("{from}──{to}"),
    }
}

fn write_dot_er(out: &mut Buf, er: &Er) {
    for entity in &er.entities {
        let id = qid(&entity.id);
        let label = record_label(entity);
        out.push(1, format!("{id} [shape=record, label=\"{label}\"];"));
    }
    for rel in &er.relations {
        let text = relation_text(rel);
        out.push(
            1,
            dot_edge(&rel.from, &rel.to, Some(&text), &rel.tags, None),
        );
    }
}

fn mermaid_node(n: &Node) -> String {
    let id = mid(&n.id);
    let label = mermaid_label(&n.label, &n.tags);
    match n.kind {
        NodeKind::Actor => format!("{id}(({label}))"),
        NodeKind::Store => format!("{id}[({label})]"),
        // External is a square box; queue (`cds`) is square here too. Rounded kinds use `(…)`.
        NodeKind::External | NodeKind::Queue => format!("{id}[{label}]"),
        NodeKind::System | NodeKind::Container | NodeKind::Screen | NodeKind::Component => {
            format!("{id}({label})")
        }
    }
}

/// Async is `-.->`. Data is the longer dotted arrow so it stays distinct.
fn mermaid_arrow(style: Option<EdgeStyle>) -> &'static str {
    match style {
        Some(EdgeStyle::Async) => "-.->",
        Some(EdgeStyle::Data) => "-..->",
        Some(EdgeStyle::Sync) | None => "-->",
    }
}

fn mermaid_edge(e: &Edge) -> String {
    let from = mid(&e.from);
    let to = mid(&e.to);
    let arrow = mermaid_arrow(e.style);
    if e.label.as_ref().is_none_or(|s| s.is_empty()) && e.tags.is_empty() {
        format!("{from} {arrow} {to}")
    } else {
        let label = mermaid_label(e.label.as_deref().unwrap_or(""), &e.tags);
        format!("{from} {arrow}|{label}| {to}")
    }
}

fn write_mermaid_graph(out: &mut Buf, g: &Graph) {
    out.push(0, format!("flowchart {}", rankdir(g.direction)));
    let (groups, loose) = partition(&g.groups, &g.nodes);
    for (group, members) in groups {
        let title = mermaid_label(&group.label, &group.tags);
        out.push(1, format!("subgraph {} [{title}]", mid(&group.id)));
        for node in members {
            out.push(2, mermaid_node(node));
        }
        out.push(1, "end");
    }
    for node in loose {
        out.push(1, mermaid_node(node));
    }
    for edge in &g.edges {
        out.push(1, mermaid_edge(edge));
    }
}

fn write_mermaid_sequence(out: &mut Buf, s: &Sequence) {
    out.push(0, "sequenceDiagram");
    for p in &s.participants {
        let label = mermaid_label(&p.label, &p.tags);
        out.push(1, format!("participant {} as {label}", mid(&p.id)));
    }
    for m in &s.messages {
        let arrow = match m.kind {
            MessageKind::Call => "->>",
            MessageKind::Return => "-->>",
            MessageKind::Async => "-)",
        };
        let label = mermaid_label(&m.label, &m.tags);
        out.push(1, format!("{}{arrow}{}: {label}", mid(&m.from), mid(&m.to)));
    }
}

fn write_mermaid_state(out: &mut Buf, s: &State) {
    out.push(0, "stateDiagram-v2");
    out.push(1, "direction LR");
    for st in &s.states {
        let label = mermaid_label(&st.label, &st.tags);
        out.push(1, format!("state {label} as {}", mid(&st.id)));
    }
    for st in s.states.iter().filter(|st| st.initial) {
        out.push(1, format!("[*] --> {}", mid(&st.id)));
    }
    for t in &s.transitions {
        let label = mermaid_label(&transition_label(t), &t.tags);
        out.push(1, format!("{} --> {} : {label}", mid(&t.from), mid(&t.to)));
    }
    for st in s.states.iter().filter(|st| st.terminal) {
        out.push(1, format!("{} --> [*]", mid(&st.id)));
    }
}

fn er_token(s: &str) -> String {
    s.replace(['\n', '\r'], " ").replace('"', "#quot;")
}

fn mermaid_field(f: &Field) -> String {
    let suffix = match f.key {
        Some(KeyKind::Pk) => " PK",
        Some(KeyKind::Fk) => " FK",
        Some(KeyKind::None) | None => "",
    };
    let ty = er_token(&f.ty);
    let name = er_token(&f.name);
    if f.tags.is_empty() {
        format!("{ty} {name}{suffix}")
    } else {
        let tags = mermaid_label("", &f.tags);
        format!("{ty} {name}{suffix} {tags}")
    }
}

/// Mermaid names the block by id because relations point at ids.
fn write_mermaid_er(out: &mut Buf, er: &Er) {
    out.push(0, "erDiagram");
    for entity in &er.entities {
        let heading = with_tags(&entity.label, &entity.tags)
            .replace('\n', "<br/>")
            .replace('"', "#quot;");
        out.push(1, format!("%% {heading}"));
        out.push(1, format!("{} {{", mid(&entity.id)));
        for field in &entity.fields {
            out.push(2, mermaid_field(field));
        }
        out.push(1, "}");
    }
    for rel in &er.relations {
        let arrow = match rel.cardinality {
            Cardinality::OneOne => "||--||",
            Cardinality::OneMany => "||--o{",
            Cardinality::ManyOne => "}o--||",
            Cardinality::ManyMany => "}o--o{",
        };
        let from = mid(&rel.from);
        let to = mid(&rel.to);
        if rel.label.as_ref().is_none_or(|s| s.is_empty()) && rel.tags.is_empty() {
            out.push(1, format!("{from} {arrow} {to}"));
        } else {
            let label = mermaid_label(rel.label.as_deref().unwrap_or(""), &rel.tags);
            out.push(1, format!("{from} {arrow} {to} : {label}"));
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    fn diagram(value: serde_json::Value) -> Diagram {
        serde_json::from_value(value).expect("diagram")
    }

    #[test]
    fn graph_with_group_async_edge_and_tags() {
        let d = diagram(json!({
            "name": "context",
            "kind": "graph",
            "title": "System context",
            "graph": {
                "direction": "LR",
                "groups": [{ "id": "core", "label": "Core", "tags": ["R-VIS-002"] }],
                "nodes": [
                    { "id": "user", "label": "Clinician", "kind": "actor", "group": "core", "tags": ["R-VIS-001"] },
                    { "id": "api", "label": "API", "kind": "system", "group": "core", "tags": ["R-VIS-003"] },
                    { "id": "mail", "label": "Mail", "kind": "external", "tags": ["R-VIS-004"] },
                    { "id": "db", "label": "Documents", "kind": "store", "tags": ["R-VIS-005"] },
                    { "id": "jobs", "label": "Jobs", "kind": "queue", "tags": ["R-VIS-006"] }
                ],
                "edges": [
                    { "id": "e1", "from": "user", "to": "api", "label": "uses", "style": "sync", "tags": ["R-VIS-007"] },
                    { "id": "e2", "from": "api", "to": "mail", "label": "notify", "style": "async", "tags": ["R-VIS-008"] },
                    { "id": "e3", "from": "api", "to": "db", "label": "reads", "style": "data", "tags": ["R-VIS-009"] },
                    { "id": "e4", "from": "api", "to": "jobs", "style": "async", "tags": ["R-VIS-010"] }
                ]
            }
        }));
        assert_eq!(to_dot(&d).as_deref(), Ok(GRAPH_DOT));
        assert_eq!(to_mermaid(&d).as_deref(), Ok(GRAPH_MERMAID));
    }

    const GRAPH_DOT: &str = r#"digraph "context" {
  label="System context";
  rankdir=LR;
  subgraph "cluster_core" {
    label="Core\nR-VIS-002";
    "user" [label="◉ Clinician\nR-VIS-001", shape=plaintext];
    "api" [label="API\nR-VIS-003", shape=box, style=rounded];
  }
  "mail" [label="Mail\nR-VIS-004", shape=box, style=dashed];
  "db" [label="Documents\nR-VIS-005", shape=cylinder];
  "jobs" [label="Jobs\nR-VIS-006", shape=cds];
  "user" -> "api" [label="uses\nR-VIS-007"];
  "api" -> "mail" [label="notify\nR-VIS-008", style=dashed, arrowhead=empty];
  "api" -> "db" [label="reads\nR-VIS-009", style=dotted];
  "api" -> "jobs" [label="R-VIS-010", style=dashed, arrowhead=empty];
}
"#;

    const GRAPH_MERMAID: &str = r#"flowchart LR
  subgraph core ["Core<br/>R-VIS-002"]
    user(("Clinician<br/>R-VIS-001"))
    api("API<br/>R-VIS-003")
  end
  mail["Mail<br/>R-VIS-004"]
  db[("Documents<br/>R-VIS-005")]
  jobs["Jobs<br/>R-VIS-006"]
  user -->|"uses<br/>R-VIS-007"| api
  api -.->|"notify<br/>R-VIS-008"| mail
  api -..->|"reads<br/>R-VIS-009"| db
  api -.->|"R-VIS-010"| jobs
"#;

    #[test]
    fn state_diagram() {
        let d = diagram(json!({
            "name": "doc-life",
            "kind": "state",
            "title": "Document lifecycle",
            "state": {
                "entity": "Document",
                "states": [
                    { "id": "draft", "label": "Draft", "initial": true, "tags": ["R-CON-003"] },
                    { "id": "in-review", "label": "In Review", "tags": ["R-CON-004"] },
                    { "id": "approved", "label": "Approved", "terminal": true, "tags": ["R-CON-006"] }
                ],
                "transitions": [
                    { "id": "t1", "from": "draft", "to": "in-review", "event": "submit", "guard": "ready", "tags": ["R-CON-005"] },
                    { "id": "t2", "from": "in-review", "to": "approved", "event": "approve", "tags": ["R-CON-007"] },
                    { "id": "t3", "from": "in-review", "to": "draft", "event": "reject", "tags": ["R-CON-008"] }
                ]
            }
        }));
        assert_eq!(to_dot(&d).as_deref(), Ok(STATE_DOT));
        assert_eq!(to_mermaid(&d).as_deref(), Ok(STATE_MERMAID));
    }

    const STATE_DOT: &str = r#"digraph "doc-life" {
  label="Document lifecycle";
  rankdir=LR;
  __start [shape=point];
  "draft" [label="Draft\nR-CON-003", shape=box, style=rounded];
  "in-review" [label="In Review\nR-CON-004", shape=box, style=rounded];
  "approved" [label="Approved\nR-CON-006", shape=box, style=rounded, peripheries=2];
  __start -> "draft";
  "draft" -> "in-review" [label="submit [ready]\nR-CON-005"];
  "in-review" -> "approved" [label="approve\nR-CON-007"];
  "in-review" -> "draft" [label="reject\nR-CON-008"];
}
"#;

    const STATE_MERMAID: &str = r#"stateDiagram-v2
  direction LR
  state "Draft<br/>R-CON-003" as draft
  state "In Review<br/>R-CON-004" as in_review
  state "Approved<br/>R-CON-006" as approved
  [*] --> draft
  draft --> in_review : "submit [ready]<br/>R-CON-005"
  in_review --> approved : "approve<br/>R-CON-007"
  in_review --> draft : "reject<br/>R-CON-008"
  approved --> [*]
"#;

    #[test]
    fn er_diagram() {
        let d = diagram(json!({
            "name": "model",
            "kind": "er",
            "title": "Data model",
            "er": {
                "entities": [
                    {
                        "id": "user",
                        "label": "User",
                        "tags": ["R-CON-001"],
                        "fields": [
                            { "name": "id", "type": "uuid", "key": "pk" },
                            { "name": "email", "type": "text", "tags": ["R-CON-002"] }
                        ]
                    },
                    {
                        "id": "doc",
                        "label": "Document",
                        "tags": ["R-CON-003"],
                        "fields": [
                            { "name": "id", "type": "uuid", "key": "pk" },
                            { "name": "title", "type": "text", "key": "none" },
                            { "name": "author", "type": "uuid", "key": "fk", "tags": ["R-CON-004"] }
                        ]
                    }
                ],
                "relations": [
                    {
                        "id": "wrote",
                        "from": "user",
                        "to": "doc",
                        "cardinality": "1-n",
                        "label": "wrote",
                        "tags": ["R-CON-009"]
                    }
                ]
            }
        }));
        assert_eq!(to_dot(&d).as_deref(), Ok(ER_DOT));
        assert_eq!(to_mermaid(&d).as_deref(), Ok(ER_MERMAID));
    }

    const ER_DOT: &str = r#"digraph "model" {
  label="Data model";
  rankdir=LR;
  "user" [shape=record, label="{User\nR-CON-001|PK id : uuid|email : text\nR-CON-002}"];
  "doc" [shape=record, label="{Document\nR-CON-003|PK id : uuid|title : text|FK author : uuid\nR-CON-004}"];
  "user" -> "doc" [label="1──n wrote\nR-CON-009"];
}
"#;

    const ER_MERMAID: &str = r#"erDiagram
  %% User<br/>R-CON-001
  user {
    uuid id PK
    text email "R-CON-002"
  }
  %% Document<br/>R-CON-003
  doc {
    uuid id PK
    text title
    uuid author FK "R-CON-004"
  }
  user ||--o{ doc : "wrote<br/>R-CON-009"
"#;

    #[test]
    fn sequence_mermaid_and_dot_unsupported() {
        let d = diagram(json!({
            "name": "upload",
            "kind": "sequence",
            "title": "Upload flow",
            "sequence": {
                "participants": [
                    { "id": "user", "label": "Clinician", "tags": ["R-ARC-001"] },
                    { "id": "api-gw", "label": "API", "tags": ["R-ARC-002"] },
                    { "id": "store", "label": "Store", "tags": ["R-ARC-003"] }
                ],
                "messages": [
                    { "id": "m1", "from": "user", "to": "api-gw", "label": "upload", "kind": "call", "tags": ["R-ARC-004"] },
                    { "id": "m2", "from": "api-gw", "to": "store", "label": "save", "kind": "async", "tags": ["R-ARC-005"] },
                    { "id": "m3", "from": "store", "to": "api-gw", "label": "ok", "kind": "return", "tags": ["R-ARC-006"] },
                    { "id": "m4", "from": "api-gw", "to": "user", "label": "done", "kind": "return", "tags": ["R-ARC-007"] }
                ]
            }
        }));
        assert_eq!(to_dot(&d), Err(ExportError::Unsupported("sequence", "DOT")));
        assert_eq!(to_mermaid(&d).as_deref(), Ok(SEQUENCE_MERMAID));
    }

    const SEQUENCE_MERMAID: &str = r#"sequenceDiagram
  participant user as "Clinician<br/>R-ARC-001"
  participant api_gw as "API<br/>R-ARC-002"
  participant store as "Store<br/>R-ARC-003"
  user->>api_gw: "upload<br/>R-ARC-004"
  api_gw-)store: "save<br/>R-ARC-005"
  store-->>api_gw: "ok<br/>R-ARC-006"
  api_gw-->>user: "done<br/>R-ARC-007"
"#;

    #[test]
    fn wireframe_unsupported() {
        let d = diagram(json!({
            "name": "home",
            "kind": "wireframe",
            "title": "Home",
            "wireframe": {
                "screen": "Home",
                "lines": ["Title", "----", "[ Go ]"],
                "annotations": [{ "id": "a1", "line": 0, "label": "title", "tags": ["R-1"] }]
            }
        }));
        assert_eq!(
            to_dot(&d),
            Err(ExportError::Unsupported("wireframe", "DOT"))
        );
        assert_eq!(
            to_mermaid(&d),
            Err(ExportError::Unsupported("wireframe", "Mermaid"))
        );
    }

    #[test]
    fn missing_body() {
        let d = diagram(json!({
            "name": "broken",
            "kind": "state",
            "title": "Broken"
        }));
        assert_eq!(to_dot(&d), Err(ExportError::MissingBody("broken".into())));
        assert_eq!(
            to_mermaid(&d),
            Err(ExportError::MissingBody("broken".into()))
        );
    }

    #[test]
    fn escapes_quotes() {
        let d = diagram(json!({
            "name": "quotes",
            "kind": "graph",
            "title": "Say \"hi\"",
            "graph": {
                "direction": "TB",
                "nodes": [
                    { "id": "n", "label": "a\\b \"c\"", "kind": "component", "tags": ["R-1", "say \"x\""] },
                    { "id": "m-1", "label": "ok", "kind": "external", "tags": ["R-2"] }
                ],
                "edges": [
                    { "id": "e", "from": "n", "to": "m-1", "label": "go \"there\"", "tags": ["R-3"] }
                ]
            }
        }));
        assert_eq!(to_dot(&d).as_deref(), Ok(QUOTE_DOT));
        assert_eq!(to_mermaid(&d).as_deref(), Ok(QUOTE_MERMAID));
    }

    const QUOTE_DOT: &str = r#"digraph "quotes" {
  label="Say \"hi\"";
  rankdir=TB;
  "n" [label="a\\b \"c\"\nR-1, say \"x\"", shape=box, style=rounded];
  "m-1" [label="ok\nR-2", shape=box, style=dashed];
  "n" -> "m-1" [label="go \"there\"\nR-3"];
}
"#;

    const QUOTE_MERMAID: &str = r#"flowchart TB
  n("a\b #quot;c#quot;<br/>R-1, say #quot;x#quot;")
  m_1["ok<br/>R-2"]
  n -->|"go #quot;there#quot;<br/>R-3"| m_1
"#;
}
