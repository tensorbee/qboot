//! Playback (spec/03 §2, spec/07): the layer's diagrams as files. A drafted
//! `diagram_set` becomes one envelope per diagram (`<name>.json`), its text
//! rendering (`<name>.txt`), the requirements it does not draw
//! (`playback.toml`) and new open questions; corrections live in
//! `<name>.notes.toml`. Earlier versions are kept under `.qboot/diagrams/` for
//! the element diff. Pure: functions return the files to write.

use std::collections::BTreeMap;

use qboot_diagram::diff::{self, ElementChange};
use qboot_diagram::ir::{Body, Diagram, Envelope, Kind};
use qboot_diagram::{Charset, Layout, LayoutOpts, render_text};
use serde::{Deserialize, Serialize};

use crate::formats::round::{NewQuestion, render};
use crate::formats::stores::{self, Extra, Note, Notes, Question};
use crate::interview::{self, Changes};
use crate::project::{Project, QUESTIONS};
use crate::snapshot::Layer;
use crate::state::layer_key;

/// Version of the envelope format (spec/07 §9).
pub const ENVELOPE_VERSION: u32 = 1;
const HISTORY: &str = ".qboot/diagrams";

pub fn dir(layer: Layer) -> String {
    format!("docs/diagrams/{}", layer_key(layer))
}

pub fn ir_path(layer: Layer, name: &str) -> String {
    format!("{}/{name}.json", dir(layer))
}

pub fn text_path(layer: Layer, name: &str) -> String {
    format!("{}/{name}.txt", dir(layer))
}

pub fn notes_path(layer: Layer, name: &str) -> String {
    format!("{}/{name}.notes.toml", dir(layer))
}

/// The layer's requirements that no diagram draws, with reasons (G13a).
pub fn not_drawn_path(layer: Layer) -> String {
    format!("{}/playback.toml", dir(layer))
}

pub fn history_path(layer: Layer, name: &str, version: u32) -> String {
    scoped_history_path(layer_key(layer), name, version)
}

pub(crate) fn scoped_history_path(scope: &str, name: &str, version: u32) -> String {
    format!(
        "{HISTORY}/{}/{name}.v{version}.json",
        scope.replace(':', "/")
    )
}

// ── the drafter's output (spec/05 diagram_set) ───────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramNewQuestion {
    pub key: String,
    pub category: String,
    pub question: String,
    pub why: String,
    #[serde(default)]
    pub recommendation_reason: String,
    pub proposed_default: String,
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NotDrawn {
    pub id: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramSet {
    pub diagrams: Vec<Diagram>,
    #[serde(default)]
    pub new_questions: Vec<DiagramNewQuestion>,
    #[serde(default)]
    pub not_drawn: Vec<NotDrawn>,
}

/// `playback.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackFile {
    /// Increases with every playback or redraw of the layer.
    pub version: u32,
    #[serde(default)]
    pub generated_by_call: String,
    #[serde(default)]
    pub not_drawn: Vec<NotDrawn>,
}

// ── reading ──────────────────────────────────────────────────────────────

fn read(project: &Project, rel: &str) -> Option<String> {
    if rel.starts_with("docs/") && !project.registered_artifact(rel) {
        return None;
    }
    crate::fsio::read_project_text(&project.root, rel)
        .ok()
        .flatten()
}

/// The layer's diagram envelopes that parse, sorted by file name.
pub fn diagrams(project: &Project, layer: Layer) -> Vec<Envelope> {
    diagrams_in(project, &dir(layer))
}

pub fn diagrams_in(project: &Project, directory: &str) -> Vec<Envelope> {
    let prefix = format!("{directory}/");
    project
        .files
        .iter()
        .filter(|f| {
            f.starts_with(&prefix) && f.ends_with(".json") && !f[prefix.len()..].contains('/')
        })
        .filter_map(|f| serde_json::from_str::<Envelope>(&read(project, f)?).ok())
        .collect()
}

pub fn diagram(project: &Project, layer: Layer, name: &str) -> Option<Envelope> {
    serde_json::from_str(&read(project, &ir_path(layer, name))?).ok()
}

pub fn previous(project: &Project, layer: Layer, name: &str, version: u32) -> Option<Envelope> {
    let v = version.checked_sub(1).filter(|v| *v > 0)?;
    serde_json::from_str(&read(project, &history_path(layer, name, v))?).ok()
}

pub fn notes(project: &Project, layer: Layer, name: &str) -> Notes {
    read(project, &notes_path(layer, name))
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn playback_file(project: &Project, layer: Layer) -> PlaybackFile {
    read(project, &not_drawn_path(layer))
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default()
}

/// Legend text per tag: requirements, assumptions and questions by id.
pub fn tag_text(project: &Project) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for r in &project.requirements.items {
        out.insert(r.id.clone(), r.text.clone());
    }
    for a in &project.assumptions.items {
        out.insert(a.id.clone(), a.text.clone());
    }
    for q in &project.questions.items {
        out.insert(q.id.clone(), q.text.clone());
    }
    out
}

pub fn layout_opts(project: &Project) -> LayoutOpts {
    LayoutOpts {
        width: u16::try_from(project.config_u32("diagrams", "file_width", 78)).unwrap_or(78),
        tag_text: tag_text(project),
        ..LayoutOpts::default()
    }
}

pub fn charset(project: &Project) -> Charset {
    if project.config_str("diagrams", "charset").as_deref() == Some("ascii") {
        Charset::Ascii
    } else {
        Charset::Unicode
    }
}

/// Every tag of a diagram, in IR order.
pub fn tags_of(d: &Diagram) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    fn add<'a>(out: &mut Vec<&'a str>, t: &'a [String]) {
        out.extend(t.iter().map(String::as_str));
    }
    match d.body() {
        Some(Body::Graph(g)) => {
            g.groups.iter().for_each(|x| add(&mut out, &x.tags));
            g.nodes.iter().for_each(|x| add(&mut out, &x.tags));
            g.edges.iter().for_each(|x| add(&mut out, &x.tags));
        }
        Some(Body::Sequence(s)) => {
            s.participants.iter().for_each(|x| add(&mut out, &x.tags));
            s.messages.iter().for_each(|x| add(&mut out, &x.tags));
        }
        Some(Body::State(s)) => {
            s.states.iter().for_each(|x| add(&mut out, &x.tags));
            s.transitions.iter().for_each(|x| add(&mut out, &x.tags));
        }
        Some(Body::Er(er)) => {
            for e in &er.entities {
                add(&mut out, &e.tags);
                e.fields.iter().for_each(|f| add(&mut out, &f.tags));
            }
            er.relations.iter().for_each(|x| add(&mut out, &x.tags));
        }
        Some(Body::Wireframe(w)) => w.annotations.iter().for_each(|x| add(&mut out, &x.tags)),
        None => {}
    }
    out
}

/// Every tag list of a diagram, mutably (to rewrite `?tmp:N`).
fn for_each_tags(d: &mut Diagram, mut f: impl FnMut(&mut Vec<String>)) {
    if let Some(g) = &mut d.graph {
        g.groups.iter_mut().for_each(|x| f(&mut x.tags));
        g.nodes.iter_mut().for_each(|x| f(&mut x.tags));
        g.edges.iter_mut().for_each(|x| f(&mut x.tags));
    }
    if let Some(s) = &mut d.sequence {
        s.participants.iter_mut().for_each(|x| f(&mut x.tags));
        s.messages.iter_mut().for_each(|x| f(&mut x.tags));
    }
    if let Some(s) = &mut d.state {
        s.states.iter_mut().for_each(|x| f(&mut x.tags));
        s.transitions.iter_mut().for_each(|x| f(&mut x.tags));
    }
    if let Some(er) = &mut d.er {
        for e in &mut er.entities {
            f(&mut e.tags);
            e.fields.iter_mut().for_each(|x| f(&mut x.tags));
        }
        er.relations.iter_mut().for_each(|x| f(&mut x.tags));
    }
    if let Some(w) = &mut d.wireframe {
        w.annotations.iter_mut().for_each(|x| f(&mut x.tags));
    }
}

/// Diagrams each layer must have (spec/07 §5): exact (name, kind) pairs and
/// minimum counts per kind.
/// Exact (name, kind) diagrams, and minimum counts per kind.
pub type Required = (Vec<(String, Kind)>, Vec<(Kind, usize)>);

pub fn required(layer: Layer, project_type: &str) -> Required {
    match layer {
        Layer::Vision => (vec![("context".into(), Kind::Graph)], vec![]),
        Layer::Architecture => (
            vec![
                ("containers".into(), Kind::Graph),
                ("deployment".into(), Kind::Graph),
            ],
            vec![(Kind::Sequence, 1)],
        ),
        Layer::Contracts => (vec![], vec![(Kind::Er, 1)]),
        Layer::Backlog => {
            let mut req = vec![("epics".to_string(), Kind::Graph)];
            if matches!(project_type, "web-app" | "desktop-app" | "mixed") {
                req.push(("screen-flow".into(), Kind::Graph));
            }
            (req, vec![])
        }
    }
}

/// `{{required_diagrams}}` for the prompt.
pub fn required_text(layer: Layer, project_type: &str) -> String {
    let (names, kinds) = required(layer, project_type);
    let mut parts: Vec<String> = names
        .iter()
        .map(|(n, k)| format!("`{n}` ({})", k.as_str()))
        .collect();
    parts.extend(
        kinds
            .iter()
            .map(|(k, n)| format!("at least {n} {} diagram(s)", k.as_str())),
    );
    parts.join(", ")
}

/// `diagram_ir:{layer}`: the current IR, for reusing element ids on redraw.
/// `diagrams:{layer}`: the layer's `.txt` renderings as written to disk.
pub fn text_slot(project: &Project, layer: Layer) -> Option<String> {
    let texts: Vec<String> = diagrams(project, layer)
        .iter()
        .filter_map(|e| {
            let rel = text_path(layer, &e.diagram.name);
            std::fs::read_to_string(project.root.join(&rel))
                .ok()
                .map(|t| format!("### {rel}\n{t}"))
        })
        .collect();
    (!texts.is_empty()).then(|| texts.join("\n\n"))
}

pub fn ir_slot(project: &Project, layer: Layer) -> Option<String> {
    let ds = diagrams(project, layer);
    if ds.is_empty() {
        return None;
    }
    let set: Vec<&Diagram> = ds.iter().map(|e| &e.diagram).collect();
    serde_json::to_string(&set).ok()
}

/// `diagram_notes:{layer}`: open corrections, one per line.
pub fn notes_slot(project: &Project, layer: Layer) -> Option<String> {
    let mut lines = Vec::new();
    for e in diagrams(project, layer) {
        for n in notes(project, layer, &e.diagram.name)
            .items
            .iter()
            .filter(|n| n.resolved_in_version == 0)
        {
            lines.push(format!("- {} {}: {}", e.diagram.name, n.element, n.text));
        }
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

// ── writing ──────────────────────────────────────────────────────────────

/// Apply an accepted diagram set: new questions get real ids and replace their
/// `?tmp:N` tags, every diagram is written with its next version and its text
/// rendering, the previous version moves to the history, open notes are
/// marked resolved in the new version. Returns the changes and new question ids.
/// New open questions from a model's `new_questions` (spec/03 §3b): real
/// `Q-` ids, `questions.toml`, the scope's `adhoc.md`. Returns `?tmp:N` →
/// `?Q-…` and the new ids.
pub fn add_questions(
    p: &mut Project,
    ids: &mut crate::ids::Ids,
    scope: &str,
    questions: &[DiagramNewQuestion],
    origin: &str,
    created: &str,
    c: &mut Changes,
) -> (BTreeMap<String, String>, Vec<String>) {
    let mut builder = QuestionBuilder::new(p, ids, scope);
    let result = builder.add(questions, origin, |_| Extra::new());
    builder.finish(created, c);
    result
}

/// Collect distinct producer groups before rendering their shared canonical buffers.
/// This builder carries data, not review or publication authority.
pub(crate) struct QuestionBuilder<'a> {
    project: &'a mut Project,
    ids: &'a mut crate::ids::Ids,
    scope: &'a str,
    round: u32,
    new: Vec<NewQuestion>,
}
impl<'a> QuestionBuilder<'a> {
    pub(crate) fn new(
        project: &'a mut Project,
        ids: &'a mut crate::ids::Ids,
        scope: &'a str,
    ) -> Self {
        let round = interview::last_round(project, scope).map_or(0, |(n, _)| n);
        Self {
            project,
            ids,
            scope,
            round,
            new: Vec::new(),
        }
    }
    pub(crate) fn add(
        &mut self,
        questions: &[DiagramNewQuestion],
        origin: &str,
        extra: impl Fn(usize) -> Extra,
    ) -> (BTreeMap<String, String>, Vec<String>) {
        let mut keys: BTreeMap<String, String> = BTreeMap::new();
        let mut made = Vec::new();
        for (index, q) in questions.iter().enumerate() {
            let id = self.ids.next(&format!("Q-{}", interview::code(self.scope)));
            made.push(id.clone());
            keys.insert(format!("?{}", q.key), format!("?{id}"));
            self.new.push(NewQuestion {
                id: id.clone(),
                category: q.category.trim().to_lowercase(),
                priority: 1,
                text: q.question.clone(),
                why: crate::operator_question::canonical_why(&q.why, &q.recommendation_reason),
                default: q.proposed_default.clone(),
                options: q.options.clone(),
                blocks: Vec::new(),
                answer: String::new(),
            });
            self.project.questions.items.push(Question {
                id: id.clone(),
                layer: crate::planning::scope_parts(self.scope).0.into(),
                story: crate::planning::scope_parts(self.scope).1.into(),
                round: self.round,
                category: q.category.trim().to_lowercase(),
                priority: 1,
                text: q.question.clone(),
                why: crate::operator_question::canonical_why(&q.why, &q.recommendation_reason),
                proposed_default: q.proposed_default.clone(),
                options: q.options.clone(),
                blocks: Vec::new(),
                mandatory: false,
                origin: origin.into(),
                status: "open".into(),
                answer_ref: format!("{}#{id}", interview::adhoc_path(self.scope)),
                extra: extra(index),
            });
        }
        (keys, made)
    }
    pub(crate) fn finish(self, created: &str, c: &mut Changes) {
        if !self.new.is_empty() {
            let text = match interview::adhoc(self.project, self.scope) {
                Some(mut r) => {
                    let _ = r.append(&self.new);
                    r.write()
                }
                None => render(
                    &interview::title(self.scope),
                    self.scope,
                    0,
                    created,
                    &self.new,
                ),
            };
            c.files.push((interview::adhoc_path(self.scope), text));
            c.files
                .push((QUESTIONS.into(), stores::write(&self.project.questions)));
            c.files.push((
                "docs/questions.md".into(),
                crate::formats::views::questions(&self.project.questions),
            ));
            c.files.push((crate::project::IDS.into(), self.ids.write()));
        }
    }
}

pub fn apply(
    project: &Project,
    layer: Layer,
    set: &DiagramSet,
    call_id: &str,
    created: &str,
) -> (Changes, Vec<String>) {
    apply_scoped(
        project,
        layer_key(layer),
        &dir(layer),
        set,
        call_id,
        created,
    )
}

pub fn apply_scoped(
    project: &Project,
    scope: &str,
    directory: &str,
    set: &DiagramSet,
    call_id: &str,
    created: &str,
) -> (Changes, Vec<String>) {
    apply_scoped_with_review_questions(project, scope, directory, set, call_id, created, &[])
}

pub(crate) fn apply_scoped_with_review_questions(
    project: &Project,
    scope: &str,
    directory: &str,
    set: &DiagramSet,
    call_id: &str,
    created: &str,
    review_questions: &[(DiagramNewQuestion, Extra)],
) -> (Changes, Vec<String>) {
    let ir_path = |name: &str| format!("{directory}/{name}.json");
    let text_path = |name: &str| format!("{directory}/{name}.txt");
    let notes_path = |name: &str| format!("{directory}/{name}.notes.toml");
    let history_path = |name: &str, version: u32| scoped_history_path(scope, name, version);
    let old = diagrams_in(project, directory);
    let mut p = project.clone();
    let mut ids = p.ids.clone();
    let mut c = Changes::default();
    // ?tmp:N → ?Q-…
    let mut builder = QuestionBuilder::new(&mut p, &mut ids, scope);
    let (keys, made) = builder.add(&set.new_questions, "playback", |_| Extra::new());
    let prompts: Vec<_> = review_questions.iter().map(|(q, _)| q.clone()).collect();
    builder.add(&prompts, "review", |index| {
        review_questions[index].1.clone()
    });
    builder.finish(created, &mut c);
    let mut opts = layout_opts(&p);
    if let Some(id) = crate::planning::scope_story(scope)
        && let Some(doc) = crate::planning::StoryDoc::read(&p, id)
    {
        opts.tag_text.extend(
            doc.acceptance
                .iter()
                .map(|a| (a.id.clone(), a.text.clone())),
        );
    }
    let charset = charset(&p);
    for d in &set.diagrams {
        let mut d = d.clone();
        for_each_tags(&mut d, |tags| {
            for t in tags.iter_mut() {
                if let Some(real) = keys.get(t.as_str()) {
                    *t = real.clone();
                }
            }
        });
        let prev = old.iter().find(|e| e.diagram.name == d.name);
        let version = prev.map_or(1, |e| e.version + 1);
        if let Some(prev) = prev {
            c.files.push((
                history_path(&d.name, prev.version),
                serde_json::to_string_pretty(prev).unwrap_or_default() + "\n",
            ));
        }
        let envelope = Envelope {
            qboot_diagram: ENVELOPE_VERSION,
            layer: scope.into(),
            version,
            generated_by_call: (!call_id.is_empty()).then(|| call_id.to_string()),
            diagram: d.clone(),
        };
        c.files.push((
            ir_path(&d.name),
            serde_json::to_string_pretty(&envelope).unwrap_or_default() + "\n",
        ));
        if let Ok(l) = qboot_diagram::layout(&d, &opts) {
            c.files
                .push((text_path(&d.name), render_text(&l, charset).text));
        }
        // Corrections made before this version are addressed by it.
        let mut n: Notes = read(project, &notes_path(&d.name))
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default();
        if n.items.iter().any(|x| x.resolved_in_version == 0) {
            for x in n.items.iter_mut().filter(|x| x.resolved_in_version == 0) {
                x.resolved_in_version = version;
            }
            c.files.push((notes_path(&d.name), stores::write(&n)));
        }
    }
    // Diagrams the drafter dropped leave the layer (their history stays).
    for e in old
        .iter()
        .filter(|e| !set.diagrams.iter().any(|d| d.name == e.diagram.name))
    {
        c.files.push((
            history_path(&e.diagram.name, e.version),
            serde_json::to_string_pretty(e).unwrap_or_default() + "\n",
        ));
        c.remove.push(ir_path(&e.diagram.name));
        c.remove.push(text_path(&e.diagram.name));
    }
    let prev: PlaybackFile = read(project, &format!("{directory}/playback.toml"))
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default();
    let file = PlaybackFile {
        version: prev.version + 1,
        generated_by_call: call_id.to_string(),
        not_drawn: set.not_drawn.clone(),
    };
    c.files.push((
        format!("{directory}/playback.toml"),
        toml::to_string(&file).unwrap_or_default(),
    ));
    (c, made)
}

/// `MarkDiagram`: a correction on one element (spec/04 §8).
pub fn mark(
    project: &Project,
    layer: Layer,
    name: &str,
    element: &str,
    text: &str,
    created: &str,
) -> Changes {
    let mut n = notes(project, layer, name);
    n.items.push(Note {
        element: element.to_string(),
        text: text.trim().to_string(),
        created: created.to_string(),
        resolved_in_version: 0,
        extra: Extra::new(),
    });
    let mut c = Changes::default();
    c.files.push((notes_path(layer, name), stores::write(&n)));
    c
}

// ── the playback screen's view ───────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DiagramInfo {
    pub name: String,
    pub kind: String,
    pub title: String,
    pub version: u32,
    /// Open `?Q` tags in it.
    pub open_questions: Vec<String>,
    /// Corrections not yet redrawn.
    pub open_notes: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PlaybackView {
    pub layer: Layer,
    pub diagrams: Vec<DiagramInfo>,
    pub not_drawn: Vec<NotDrawn>,
    /// Open questions of the layer (any origin): G4 needs none.
    pub open_questions: Vec<String>,
    pub gates: Vec<crate::gates::GateReport>,
    /// The diagram set's review panel (spec/09 §5.13).
    pub review: Option<crate::review::ReviewPanel>,
}

pub fn view(project: &Project, layer: Layer) -> PlaybackView {
    let open: Vec<String> = project
        .questions
        .items
        .iter()
        .filter(|q| q.layer == layer_key(layer) && q.status == "open")
        .map(|q| q.id.clone())
        .collect();
    PlaybackView {
        review: crate::review::panel(project, &dir(layer)),
        layer,
        diagrams: diagrams(project, layer)
            .iter()
            .map(|e| DiagramInfo {
                name: e.diagram.name.clone(),
                kind: e.diagram.kind.as_str().into(),
                title: e.diagram.title.clone(),
                version: e.version,
                open_questions: tags_of(&e.diagram)
                    .into_iter()
                    .filter(|t| t.starts_with("?Q-"))
                    .map(str::to_string)
                    .collect(),
                open_notes: u32::try_from(
                    notes(project, layer, &e.diagram.name)
                        .items
                        .iter()
                        .filter(|n| n.resolved_in_version == 0)
                        .count(),
                )
                .unwrap_or(0),
            })
            .collect(),
        not_drawn: playback_file(project, layer).not_drawn,
        open_questions: open,
        gates: vec![
            crate::gates::g4(project, layer),
            crate::gates::g7(project, layer),
            crate::gates::g13a(project, layer),
        ],
    }
}

/// One diagram as the viewer draws it (spec/09 §5.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DiagramView {
    pub name: String,
    pub version: u32,
    pub scene: Layout,
    /// The `.txt` file exactly as written to disk ("View as text").
    pub text: String,
    pub notes: Vec<NoteView>,
    /// Changes since the previous version (empty when there is none).
    pub changes: Vec<ElementChange>,
    /// The current version plus removed elements, for the diff view.
    pub diff_scene: Option<Layout>,
    pub previous_version: Option<u32>,
    /// Legend text of every tag the diagram uses.
    pub tag_text: BTreeMap<String, String>,
    /// Every element with its label and tags, from the IR.
    pub elements: Vec<ElementInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ElementInfo {
    /// Namespaced id (`node:system`).
    pub element: String,
    /// What it is: `actor node`, `edge`, `transition`, …
    pub what: String,
    pub label: String,
    pub tags: Vec<String>,
}

/// Every element of a diagram, namespaced as in the layout (spec/07 §9).
pub fn elements(d: &Diagram) -> Vec<ElementInfo> {
    let mut out = Vec::new();
    let mut add = |element: String, what: &str, label: String, tags: &[String]| {
        out.push(ElementInfo {
            element,
            what: what.into(),
            label,
            tags: tags.to_vec(),
        });
    };
    match d.body() {
        Some(Body::Graph(g)) => {
            for x in &g.groups {
                add(format!("group:{}", x.id), "group", x.label.clone(), &x.tags);
            }
            for x in &g.nodes {
                let what = format!(
                    "{} node",
                    serde_json::to_value(x.kind)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_string))
                        .unwrap_or_default()
                );
                add(format!("node:{}", x.id), &what, x.label.clone(), &x.tags);
            }
            for x in &g.edges {
                let label = x
                    .label
                    .clone()
                    .unwrap_or_else(|| format!("{} → {}", x.from, x.to));
                add(format!("edge:{}", x.id), "edge", label, &x.tags);
            }
        }
        Some(Body::Sequence(s)) => {
            for x in &s.participants {
                add(
                    format!("part:{}", x.id),
                    "participant",
                    x.label.clone(),
                    &x.tags,
                );
            }
            for x in &s.messages {
                add(format!("msg:{}", x.id), "message", x.label.clone(), &x.tags);
            }
        }
        Some(Body::State(s)) => {
            for x in &s.states {
                add(format!("state:{}", x.id), "state", x.label.clone(), &x.tags);
            }
            for x in &s.transitions {
                add(
                    format!("tr:{}", x.id),
                    "transition",
                    x.event.clone(),
                    &x.tags,
                );
            }
        }
        Some(Body::Er(er)) => {
            for e in &er.entities {
                add(
                    format!("entity:{}", e.id),
                    "entity",
                    e.label.clone(),
                    &e.tags,
                );
                for f in &e.fields {
                    add(
                        format!("field:{}.{}", e.id, f.name),
                        "field",
                        format!("{} : {}", f.name, f.ty),
                        &f.tags,
                    );
                }
            }
            for x in &er.relations {
                let label = x
                    .label
                    .clone()
                    .unwrap_or_else(|| format!("{} → {}", x.from, x.to));
                add(format!("rel:{}", x.id), "relation", label, &x.tags);
            }
        }
        Some(Body::Wireframe(w)) => {
            add(
                format!("screen:{}", d.name),
                "screen",
                w.screen.clone(),
                &[],
            );
            for x in &w.annotations {
                add(
                    format!("ann:{}", x.id),
                    "annotation",
                    x.label.clone(),
                    &x.tags,
                );
            }
        }
        None => {}
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct NoteView {
    pub element: String,
    pub text: String,
    pub created: String,
    pub resolved_in_version: u32,
}

pub fn diagram_view(project: &Project, layer: Layer, name: &str) -> Option<DiagramView> {
    let env = diagram(project, layer, name)?;
    let opts = layout_opts(project);
    let scene = qboot_diagram::layout(&env.diagram, &opts).ok()?;
    let prev = previous(project, layer, name, env.version);
    let (changes, diff_scene) = match &prev {
        Some(p) => {
            let merged = diff::merged(&p.diagram, &env.diagram);
            let drawn = qboot_diagram::layout(&merged, &opts).ok();
            (diff::diff(&p.diagram, &env.diagram), drawn)
        }
        None => (Vec::new(), None),
    };
    let text = read(project, &text_path(layer, name)).unwrap_or_default();
    let used: Vec<String> = tags_of(&env.diagram)
        .iter()
        .map(|t| t.trim_start_matches('?').to_string())
        .collect();
    Some(DiagramView {
        name: name.to_string(),
        version: env.version,
        scene,
        text,
        notes: notes(project, layer, name)
            .items
            .into_iter()
            .map(|n| NoteView {
                element: n.element,
                text: n.text,
                created: n.created,
                resolved_in_version: n.resolved_in_version,
            })
            .collect(),
        changes,
        diff_scene,
        previous_version: prev.map(|p| p.version),
        tag_text: opts
            .tag_text
            .into_iter()
            .filter(|(k, _)| used.contains(k))
            .collect(),
        elements: elements(&env.diagram),
    })
}
