//! Quality gates (spec/06). Pure functions over the project; they never call
//! the model. M3 has G11 (freeze); later milestones add the others.

use serde::{Deserialize, Serialize};

use std::path::Path;
use std::time::Duration;

use tokio_util::sync::CancellationToken;

use crate::hash;
use crate::project::Project;
use crate::runner::process::{self, Ending, StepResult, Stream};
use crate::runner::workspace::Workspace;
use crate::snapshot::{Layer, LayerState};
use crate::workflow::{Guards, Trigger, transition};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum GateSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Location {
    pub path: String,
    pub line: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GateItem {
    pub severity: GateSeverity,
    pub message: String,
    pub location: Option<Location>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GateReport {
    /// `G11`.
    pub gate: String,
    pub title: String,
    pub passed: bool,
    /// One line for the passing case, e.g. `2 approved layers unchanged`.
    pub summary: String,
    pub items: Vec<GateItem>,
}

/// A layer moving because of a gate (G11 on file changes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Move {
    pub layer: Layer,
    pub from: LayerState,
    pub to: LayerState,
}

/// G11 — Freeze (spec/03 §8): an approved layer whose hash changed goes to
/// `review`; every later approved layer goes `stale`.
pub fn g11(project: &Project) -> (GateReport, Vec<Move>) {
    if let Some(catalogue) = &project.catalogue
        && let Err(error) = catalogue.require_current(&project.root, &project.state)
    {
        return (
            GateReport {
                gate: "G11".into(),
                title: "Upstream unchanged".into(),
                passed: false,
                summary: "Artefact catalogue inputs changed".into(),
                items: vec![GateItem {
                    severity: GateSeverity::Error,
                    message: error.to_string(),
                    location: None,
                }],
            },
            Vec::new(),
        );
    }
    let mut items = Vec::new();
    let mut moves = Vec::new();
    let mut checked = 0;
    let mut upstream_changed: Option<Layer> = None;
    for layer in Layer::ALL {
        let from = project.layer_state(layer);
        let record = project.state.get(layer);
        let was_approved = record.approved_hash.is_some();
        match from {
            // Already moved by an earlier run: still a failure until resolved.
            LayerState::Stale => {
                checked += 1;
                items.push(GateItem {
                    severity: GateSeverity::Error,
                    message: format!(
                        "{layer} is stale: an upstream layer changed after it was approved; review the impact list and recheck"
                    ),
                    location: None,
                });
                continue;
            }
            LayerState::Review if was_approved => {
                let changed = project.changed_artifacts(layer);
                if !changed.is_empty() {
                    checked += 1;
                    for path in changed {
                        let shown = path.split('#').next().unwrap_or(&path).to_string();
                        items.push(GateItem {
                            severity: GateSeverity::Error,
                            message: format!(
                                "{shown} changed after {layer} was approved; {layer} needs approval again"
                            ),
                            location: Some(Location { path: shown, line: None }),
                        });
                    }
                    upstream_changed.get_or_insert(layer);
                }
                continue;
            }
            LayerState::Approved => {}
            _ => continue,
        }
        checked += 1;
        if let Some(up) = upstream_changed {
            if let Ok(to) = transition(layer, from, Trigger::UpstreamChanged, Guards::default()) {
                moves.push(Move { layer, from, to });
                items.push(GateItem {
                    severity: GateSeverity::Error,
                    message: format!("{layer} is stale: {up} changed after it was approved"),
                    location: None,
                });
            }
            continue;
        }
        let artifacts = project.layer_artifacts(layer);
        let now = hash::approval_hash(&project.root, &artifacts)
            .map(|(h, _)| h)
            .ok();
        if now.is_some() && now == record.approved_hash {
            continue;
        }
        for path in project.changed_artifacts(layer) {
            let shown = path.split('#').next().unwrap_or(&path).to_string();
            items.push(GateItem {
                severity: GateSeverity::Error,
                message: format!("{shown} changed after {layer} was approved"),
                location: Some(Location {
                    path: shown,
                    line: None,
                }),
            });
        }
        if let Ok(to) = transition(layer, from, Trigger::ArtifactChanged, Guards::default()) {
            moves.push(Move { layer, from, to });
        }
        upstream_changed = Some(layer);
    }
    let passed = items.is_empty();
    let summary = if passed {
        match checked {
            0 => "no approved layers yet".to_string(),
            1 => "1 approved layer unchanged".to_string(),
            n => format!("{n} approved layers unchanged"),
        }
    } else {
        format!(
            "{} problem{}",
            items.len(),
            if items.len() == 1 { "" } else { "s" }
        )
    };
    (
        GateReport {
            gate: "G11".into(),
            title: "Upstream unchanged".into(),
            passed,
            summary,
            items,
        },
        moves,
    )
}

/// `docs/reports/<yyyymmdd-hhmmss>-<command>.md` (spec/06).
pub fn report_markdown(command: &str, at: &str, reports: &[GateReport]) -> String {
    let passed = reports.iter().all(|r| r.passed);
    let mut out = format!(
        "{}# Gate report · {command}\n\nRun: {at}\nResult: {}\nSummary: Check gates — {}\n\n",
        crate::formats::views::HEADER,
        if passed { "passed" } else { "failed" },
        if passed {
            "all passed".to_string()
        } else {
            let failed: Vec<&str> = reports
                .iter()
                .filter(|r| !r.passed)
                .map(|r| r.gate.as_str())
                .collect();
            format!("{} failed", failed.join(", "))
        }
    );
    for r in reports {
        out.push_str(&format!(
            "## {} {} — {}\n\n{}\n",
            if r.passed { "✓" } else { "✗" },
            r.gate,
            r.title,
            r.summary
        ));
        for i in &r.items {
            let loc = i
                .location
                .as_ref()
                .map(|l| match l.line {
                    Some(n) => format!(" ({}:{n})", l.path),
                    None => format!(" ({})", l.path),
                })
                .unwrap_or_default();
            out.push_str(&format!(
                "- {}: {}{loc}\n",
                match i.severity {
                    GateSeverity::Error => "error",
                    GateSeverity::Warning => "warning",
                },
                i.message
            ));
        }
        out.push('\n');
    }
    out
}

pub const CHECK_SCRIPT: &str = "scripts/check.sh";

/// The `== step ==` header check.sh printed last: the step that was running.
fn last_step(output: &str) -> Option<String> {
    output.lines().rev().find_map(|l| {
        l.trim()
            .strip_prefix("== ")?
            .strip_suffix(" ==")
            .map(str::to_string)
    })
}

/// G12 — Skeleton builds (spec/06): `scripts/check.sh` exits 0, run through
/// the review runner in a scratch workspace with streamed output.
pub fn g12(
    root: &Path,
    timeout: Duration,
    cancel: &CancellationToken,
    on_line: &mut dyn FnMut(Stream, &str),
) -> (GateReport, Option<StepResult>) {
    let report = |passed: bool, summary: String, items: Vec<GateItem>| GateReport {
        gate: "G12".into(),
        title: "Skeleton builds".into(),
        passed,
        summary,
        items,
    };
    let error = |message: String| GateItem {
        severity: GateSeverity::Error,
        message,
        location: None,
    };
    if !root.join(CHECK_SCRIPT).is_file() {
        return (
            report(
                false,
                "scripts/check.sh is missing".into(),
                vec![error(
                    "scripts/check.sh is missing; it is generated from [checks] at init".into(),
                )],
            ),
            None,
        );
    }
    let run_id = format!(
        "g12-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis())
    );
    let ws = match Workspace::create_current(root, &run_id) {
        Ok(ws) => ws,
        Err(e) => {
            return (
                report(
                    false,
                    "no scratch workspace".into(),
                    vec![error(format!("could not create a scratch workspace: {e}"))],
                ),
                None,
            );
        }
    };
    let result = process::run("bash scripts/check.sh", ws.path(), timeout, cancel, on_line);
    let secs = result.elapsed.as_secs_f32();
    let combined = format!("{}{}", result.stdout, result.stderr);
    let step = last_step(&result.stdout).unwrap_or_else(|| "check".into());
    let (passed, summary, items) = match result.ending {
        _ if result.passed() => (
            true,
            format!("scripts/check.sh passed in {secs:.1} s"),
            Vec::new(),
        ),
        Ending::TimedOut => (
            false,
            format!("timed out at {step}"),
            vec![error(format!(
                "scripts/check.sh did not finish within {} s (stopped during `{step}`); raise [checks].timeout_s or speed up the step",
                timeout.as_secs()
            ))],
        ),
        Ending::Cancelled => (false, "cancelled".into(), vec![error("cancelled".into())]),
        Ending::FailedToStart => (
            false,
            "could not start".into(),
            vec![error(result.stderr.trim().to_string())],
        ),
        Ending::Exited => {
            let mut items = vec![error(format!(
                "`{step}` failed (exit {}) after {secs:.1} s",
                result
                    .exit_code
                    .map_or_else(|| "signal".into(), |c| c.to_string())
            ))];
            // The last lines usually name the failure; the full output is streamed.
            let tail: Vec<&str> = combined.lines().filter(|l| !l.trim().is_empty()).collect();
            for line in tail.iter().skip(tail.len().saturating_sub(8)) {
                items.push(GateItem {
                    severity: GateSeverity::Warning,
                    message: (*line).to_string(),
                    location: None,
                });
            }
            (false, format!("`{step}` failed"), items)
        }
    };
    (report(passed, summary, items), Some(result))
}

/// G3 — Interview coverage, the stop rule (spec/06): no `unknown` category;
/// every `assumed` one has an active assumption as evidence; no open mandatory
/// question; the last analysed round added no requirements.
pub fn g3(project: &Project, scope: &str) -> GateReport {
    let mut items = Vec::new();
    let error = |message: String| GateItem {
        severity: GateSeverity::Error,
        message,
        location: Some(Location {
            path: crate::interview::coverage_path(scope),
            line: None,
        }),
    };
    let coverage = crate::interview::coverage_for(project, scope);
    match coverage {
        None => items.push(error(format!("the {scope} interview has not started"))),
        Some(c) => {
            let unknown: Vec<&str> = c
                .categories
                .iter()
                .filter(|k| k.status == "unknown")
                .map(|k| k.name.as_str())
                .collect();
            if !unknown.is_empty() {
                items.push(error(format!("unknown: {}", unknown.join(", "))));
            }
            for k in c.categories.iter().filter(|k| k.status == "assumed") {
                let backed = k.evidence.iter().any(|e| {
                    project
                        .assumptions
                        .items
                        .iter()
                        .any(|a| &a.id == e && a.status == "active")
                });
                if !backed {
                    items.push(error(format!(
                        "\"{}\" is assumed but no active assumption backs it",
                        k.name
                    )));
                }
            }
            match c
                .extra
                .get(crate::interview::LAST_NEW)
                .and_then(toml::Value::as_integer)
            {
                None => items.push(error("no round has been analysed yet".into())),
                Some(0) => {}
                Some(n) => items.push(error(format!(
                    "the last round added {n} requirement{}; one more round must add none",
                    if n == 1 { "" } else { "s" }
                ))),
            }
        }
    }
    let mandatory: Vec<&str> = project
        .questions
        .items
        .iter()
        .filter(|q| {
            crate::planning::in_scope(&q.layer, &q.story, scope)
                && q.mandatory
                && q.status == "open"
        })
        .map(|q| q.id.as_str())
        .collect();
    if !mandatory.is_empty() {
        items.push(error(format!(
            "open mandatory questions: {}",
            mandatory.join(", ")
        )));
    }
    let passed = items.is_empty();
    GateReport {
        gate: "G3".into(),
        title: "Interview coverage".into(),
        passed,
        summary: if passed {
            "every category is covered".into()
        } else {
            format!(
                "{} condition{} not met",
                items.len(),
                if items.len() == 1 { "" } else { "s" }
            )
        },
        items,
    }
}

pub(crate) fn report(gate: &str, title: &str, ok: &str, items: Vec<GateItem>) -> GateReport {
    let errors = items
        .iter()
        .filter(|i| i.severity == GateSeverity::Error)
        .count();
    GateReport {
        gate: gate.into(),
        title: title.into(),
        passed: errors == 0,
        summary: if errors == 0 {
            ok.into()
        } else {
            format!("{errors} problem{}", if errors == 1 { "" } else { "s" })
        },
        items,
    }
}

pub(crate) fn at(path: String, severity: GateSeverity, message: String) -> GateItem {
    GateItem {
        severity,
        message,
        location: Some(Location { path, line: None }),
    }
}

/// G4 for diagrams (spec/06): no `?Q-` tag in the layer's diagram IR and no
/// open question for the layer.
pub fn g4(project: &Project, layer: Layer) -> GateReport {
    let mut items = Vec::new();
    for e in crate::playback::diagrams(project, layer) {
        for t in crate::playback::tags_of(&e.diagram)
            .into_iter()
            .filter(|t| t.starts_with("?Q-"))
        {
            items.push(at(
                crate::playback::ir_path(layer, &e.diagram.name),
                GateSeverity::Error,
                format!("{} has an open question {t}", e.diagram.name),
            ));
        }
    }
    let scope = crate::state::layer_key(layer);
    for q in project.questions.items.iter().filter(|q| {
        (q.layer == scope || (layer == Layer::Backlog && q.layer == "story")) && q.status == "open"
    }) {
        items.push(at(
            crate::project::QUESTIONS.into(),
            GateSeverity::Error,
            format!("{} is open: {}", q.id, q.text),
        ));
    }
    if layer == Layer::Backlog {
        for story in &project.backlog.stories {
            let dir = crate::planning::wireframe_dir(&story.id);
            for envelope in crate::playback::diagrams_in(project, &dir) {
                for tag in crate::playback::tags_of(&envelope.diagram)
                    .into_iter()
                    .filter(|t| t.starts_with("?Q-"))
                {
                    items.push(at(
                        format!("{dir}/{}.json", envelope.diagram.name),
                        GateSeverity::Error,
                        format!("unresolved wireframe question {tag}"),
                    ));
                }
            }
        }
    }
    report("G4", "No open questions", "no open questions", items)
}

/// G7 (spec/06): every diagram renders within `[diagrams].file_width`; the list
/// form passes with a warning.
pub fn g7(project: &Project, layer: Layer) -> GateReport {
    let opts = crate::playback::layout_opts(project);
    let mut items = Vec::new();
    let mut ds: Vec<_> = crate::playback::diagrams(project, layer)
        .into_iter()
        .map(|e| (crate::playback::ir_path(layer, &e.diagram.name), e))
        .collect();
    let no_layer_diagrams = ds.is_empty();
    if layer == Layer::Backlog {
        for story in &project.backlog.stories {
            let dir = crate::planning::wireframe_dir(&story.id);
            ds.extend(
                crate::playback::diagrams_in(project, &dir)
                    .into_iter()
                    .map(|e| (format!("{dir}/{}.json", e.diagram.name), e)),
            );
        }
    }
    if no_layer_diagrams {
        items.push(at(
            crate::playback::dir(layer),
            GateSeverity::Error,
            "the layer has no diagrams yet".into(),
        ));
    }
    for (path, e) in &ds {
        let path = path.clone();
        match qboot_diagram::layout(&e.diagram, &opts) {
            Err(err) => items.push(at(path, GateSeverity::Error, err.to_string())),
            Ok(l) => {
                let t = qboot_diagram::render_text(&l, crate::playback::charset(project));
                if t.width > opts.width {
                    items.push(at(
                        path,
                        GateSeverity::Error,
                        format!(
                            "{} is {} columns wide; the limit is {}",
                            e.diagram.name, t.width, opts.width
                        ),
                    ));
                } else if l.form == qboot_diagram::Form::List {
                    items.push(at(
                        path,
                        GateSeverity::Warning,
                        format!("{} is shown as a list: too wide to draw", e.diagram.name),
                    ));
                }
            }
        }
    }
    report(
        "G7",
        "Diagrams render",
        "every diagram fits the file width",
        items,
    )
}

/// The layer documents a layer must have (the files the spec writer writes).
pub fn layer_documents(project: &Project, layer: Layer) -> Vec<String> {
    project
        .layer_artifacts(layer)
        .into_iter()
        .filter(|a| a.ends_with(".md") && !a.contains('#') && !a.starts_with("docs/interview/"))
        .collect()
}

/// The primary document of a layer, written even before it exists.
pub fn main_document(layer: Layer) -> Option<&'static str> {
    match layer {
        Layer::Vision => Some("docs/vision.md"),
        Layer::Architecture => Some("docs/architecture.md"),
        _ => None,
    }
}

/// The review record key of a layer's spec-writer runs: its main document,
/// or the contracts folder (contracts have no single main document).
pub fn draft_key(layer: Layer) -> Option<&'static str> {
    match layer {
        Layer::Contracts => Some("docs/contracts"),
        other => main_document(other),
    }
}

/// G13 — Reviewed (spec/15 §8): every artifact of the layer has review status
/// `accepted` or `overridden`, no override covers a failing deterministic
/// check, and G13a holds.
pub fn g13(project: &Project, layer: Layer) -> GateReport {
    use crate::review::ReviewStatus;
    let scope = crate::state::layer_key(layer);
    let mut items = Vec::new();
    let mut required: Vec<String> = layer_documents(project, layer);
    if let Some(main) = main_document(layer)
        && !required.iter().any(|d| d == main)
    {
        required.push(main.to_string());
    }
    if let Some(key) = draft_key(layer)
        && !required.iter().any(|d| d == key)
        && project.state.review.contains_key(key)
    {
        required.push(key.to_string());
    }
    if !crate::playback::diagrams(project, layer).is_empty() {
        required.push(crate::playback::dir(layer));
    }
    if layer == Layer::Backlog {
        required.push(crate::planning::STORE.into());
        for story in &project.backlog.stories {
            required.push(crate::planning::story_path(&story.id));
            if let Some(doc) = crate::planning::StoryDoc::read(project, &story.id) {
                if !doc.tests.is_empty() {
                    required.push(crate::planning::tests_key(&story.id));
                }
                if !doc.tasks.is_empty() {
                    required.push(crate::planning::tasks_key(&story.id));
                }
                required.extend(doc.tasks.iter().map(|id| crate::planning::task_path(id)));
            }
            if !crate::playback::diagrams_in(project, &crate::planning::wireframe_dir(&story.id))
                .is_empty()
            {
                required.push(crate::planning::wireframe_dir(&story.id));
            }
        }
    }
    let interview = format!("docs/interview/{scope}/");
    let mut checked = 0;
    for (artifact, rec) in &project.state.review {
        if !artifact.starts_with(&interview)
            && !(layer == Layer::Backlog && artifact.starts_with("docs/interview/story/"))
            && !required.contains(artifact)
        {
            continue;
        }
        checked += 1;
        match rec.status {
            ReviewStatus::Accepted => {}
            ReviewStatus::Overridden => {
                let deterministic = crate::review::load_ledger(&project.root, &rec.run_id)
                    .ok()
                    .and_then(|l| l.attempts.last().cloned())
                    .is_some_and(|a| a.findings.is_empty() && !a.passed);
                if deterministic {
                    items.push(at(
                        artifact.clone(),
                        GateSeverity::Error,
                        format!("{artifact} was accepted with an override over a failing deterministic check"),
                    ));
                }
            }
            ReviewStatus::NeedsHuman => items.push(at(
                artifact.clone(),
                GateSeverity::Error,
                format!(
                    "{artifact} is waiting for you: its review stopped (run {})",
                    rec.run_id
                ),
            )),
            ReviewStatus::Discarded => {}
        }
    }
    for artifact in &required {
        if !project
            .state
            .review
            .get(artifact)
            .is_some_and(|r| matches!(r.status, ReviewStatus::Accepted | ReviewStatus::Overridden))
        {
            items.push(at(
                artifact.clone(),
                GateSeverity::Error,
                format!("{artifact} has not been reviewed"),
            ));
        }
    }
    let g13a = g13a(project, layer);
    items.extend(g13a.items);
    let summary = format!(
        "{checked} artifact{} reviewed",
        if checked == 1 { "" } else { "s" }
    );
    report("G13", "Reviewed", &summary, items)
}

/// G13a (spec/15 §8): every active requirement of the layer is cited by a
/// diagram element or listed in `not_drawn` with a reason.
pub fn g13a(project: &Project, layer: Layer) -> GateReport {
    let scope = crate::state::layer_key(layer);
    let ds = crate::playback::diagrams(project, layer);
    let cited: Vec<&str> = ds
        .iter()
        .flat_map(|e| crate::playback::tags_of(&e.diagram))
        .collect();
    let not_drawn = crate::playback::playback_file(project, layer).not_drawn;
    let mut items = Vec::new();
    for r in project
        .requirements
        .items
        .iter()
        .filter(|r| r.layer == scope && r.status == "active")
    {
        let listed = not_drawn
            .iter()
            .any(|n| n.id == r.id && !n.reason.trim().is_empty());
        if !cited.contains(&r.id.as_str()) && !listed {
            items.push(at(
                crate::playback::dir(layer),
                GateSeverity::Error,
                format!(
                    "{} is neither drawn nor listed as not drawn: {}",
                    r.id, r.text
                ),
            ));
        }
    }
    report(
        "G13a",
        "Requirements drawn",
        "every requirement is drawn or listed as not drawn",
        items,
    )
}
