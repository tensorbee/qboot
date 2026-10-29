//! Structural checks of one diagram (spec/05 `diagram_set` validator, the parts
//! that need only the IR): the body for the kind, unique element ids, edge
//! endpoints that exist, group references, wireframe annotation lines.

use crate::ir::{Body, Diagram};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// JSON pointer inside the diagram (`/graph/edges/2/to`).
    pub path: String,
    pub message: String,
}

fn eid_ok(id: &str) -> bool {
    let mut chars = id.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && id.len() <= 32
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

pub fn check(d: &Diagram) -> Vec<Problem> {
    let mut out = Vec::new();
    let mut problem = |path: String, message: String| out.push(Problem { path, message });
    let Some(body) = d.body() else {
        problem(
            String::new(),
            format!(
                "kind is {} but there is no `{}` object",
                d.kind.as_str(),
                d.kind.as_str()
            ),
        );
        return out;
    };
    let kind = d.kind.as_str();
    // (pointer, id) of every element, then the endpoint references.
    let mut ids: Vec<(String, &str)> = Vec::new();
    let mut refs: Vec<(String, &str, &'static str)> = Vec::new();
    match body {
        Body::Graph(g) => {
            for (i, x) in g.groups.iter().enumerate() {
                ids.push((format!("/{kind}/groups/{i}/id"), &x.id));
            }
            for (i, x) in g.nodes.iter().enumerate() {
                ids.push((format!("/{kind}/nodes/{i}/id"), &x.id));
                if let Some(group) = &x.group
                    && !g.groups.iter().any(|gr| &gr.id == group)
                {
                    problem(
                        format!("/{kind}/nodes/{i}/group"),
                        format!("group `{group}` is not declared in groups"),
                    );
                }
            }
            for (i, x) in g.edges.iter().enumerate() {
                ids.push((format!("/{kind}/edges/{i}/id"), &x.id));
                refs.push((format!("/{kind}/edges/{i}/from"), &x.from, "node"));
                refs.push((format!("/{kind}/edges/{i}/to"), &x.to, "node"));
            }
        }
        Body::Sequence(s) => {
            for (i, x) in s.participants.iter().enumerate() {
                ids.push((format!("/{kind}/participants/{i}/id"), &x.id));
            }
            for (i, x) in s.messages.iter().enumerate() {
                ids.push((format!("/{kind}/messages/{i}/id"), &x.id));
                refs.push((format!("/{kind}/messages/{i}/from"), &x.from, "participant"));
                refs.push((format!("/{kind}/messages/{i}/to"), &x.to, "participant"));
            }
        }
        Body::State(s) => {
            for (i, x) in s.states.iter().enumerate() {
                ids.push((format!("/{kind}/states/{i}/id"), &x.id));
            }
            for (i, x) in s.transitions.iter().enumerate() {
                ids.push((format!("/{kind}/transitions/{i}/id"), &x.id));
                refs.push((format!("/{kind}/transitions/{i}/from"), &x.from, "state"));
                refs.push((format!("/{kind}/transitions/{i}/to"), &x.to, "state"));
            }
        }
        Body::Er(er) => {
            for (i, x) in er.entities.iter().enumerate() {
                ids.push((format!("/{kind}/entities/{i}/id"), &x.id));
                for (j, f) in x.fields.iter().enumerate() {
                    if x.fields[..j].iter().any(|g| g.name == f.name) {
                        problem(
                            format!("/{kind}/entities/{i}/fields/{j}/name"),
                            format!("field `{}` appears twice in `{}`", f.name, x.id),
                        );
                    }
                }
            }
            for (i, x) in er.relations.iter().enumerate() {
                ids.push((format!("/{kind}/relations/{i}/id"), &x.id));
                refs.push((format!("/{kind}/relations/{i}/from"), &x.from, "entity"));
                refs.push((format!("/{kind}/relations/{i}/to"), &x.to, "entity"));
            }
        }
        Body::Wireframe(w) => {
            for (i, x) in w.annotations.iter().enumerate() {
                ids.push((format!("/{kind}/annotations/{i}/id"), &x.id));
                if usize::from(x.line) >= w.lines.len() {
                    problem(
                        format!("/{kind}/annotations/{i}/line"),
                        format!(
                            "line {} is past the last line ({} lines)",
                            x.line,
                            w.lines.len()
                        ),
                    );
                }
            }
        }
    }
    for (i, (path, id)) in ids.iter().enumerate() {
        if !eid_ok(id) {
            problem(
                path.clone(),
                format!(
                    "`{id}` is not a valid element id (lowercase letter first, then a-z 0-9 _ -)"
                ),
            );
        }
        if ids[..i].iter().any(|(_, other)| other == id) {
            problem(
                path.clone(),
                format!("element id `{id}` is used twice in this diagram"),
            );
        }
    }
    let declared = |id: &str, what: &str| -> bool {
        match body {
            Body::Graph(g) => what == "node" && g.nodes.iter().any(|n| n.id == id),
            Body::Sequence(s) => s.participants.iter().any(|n| n.id == id),
            Body::State(s) => s.states.iter().any(|n| n.id == id),
            Body::Er(er) => er.entities.iter().any(|n| n.id == id),
            Body::Wireframe(_) => false,
        }
    };
    for (path, id, what) in refs {
        if !declared(id, what) {
            problem(path, format!("`{id}` is not a {what} of this diagram"));
        }
    }
    out
}
