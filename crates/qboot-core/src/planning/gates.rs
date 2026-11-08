//! Planning gates; status is derived from files, never assigned by a drag.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use crate::gates::{GateItem, GateReport, GateSeverity, Location, report};
use crate::planning::{
    Story, StoryDoc, TaskDoc, in_scope, story_path, story_scope, task_path, wireframe_dir,
};
use crate::project::Project;
use crate::snapshot::Layer;

pub fn issue(path: &str, message: impl Into<String>) -> GateItem {
    GateItem {
        severity: GateSeverity::Error,
        message: message.into(),
        location: Some(Location {
            path: path.into(),
            line: None,
        }),
    }
}

/// Existing symlinks may not escape the project, including ancestors of new files.
pub fn safe_path(project: &Project, path: &str) -> Option<PathBuf> {
    let joined = crate::project::safe_join(&project.root, path).ok()?;
    let root = project.root.canonicalize().ok()?;
    let mut ancestor = joined.as_path();
    while !ancestor.exists() {
        ancestor = ancestor.parent()?;
    }
    ancestor
        .canonicalize()
        .ok()?
        .starts_with(root)
        .then_some(joined)
}

pub fn transitions(project: &Project) -> BTreeSet<String> {
    crate::playback::diagrams(project, Layer::Contracts)
        .iter()
        .flat_map(|e| {
            e.diagram.state.iter().flat_map(|s| {
                s.transitions
                    .iter()
                    .map(|t| format!("transition:{}/{}", e.diagram.name, t.id))
            })
        })
        .collect()
}

pub fn g8(project: &Project) -> GateReport {
    let covered: BTreeSet<String> = project
        .backlog
        .stories
        .iter()
        .filter_map(|s| StoryDoc::read(project, &s.id))
        .flat_map(|d| d.tests.into_iter().flat_map(|t| t.covers))
        .collect();
    let items = transitions(project)
        .difference(&covered)
        .map(|id| issue("backlog", format!("uncovered lifecycle transition {id}")))
        .collect();
    report(
        "G8",
        "Lifecycle coverage",
        "every contracts transition has a planned test",
        items,
    )
}

pub fn ready_issues(project: &Project, story: &Story) -> Vec<GateItem> {
    ready_issues_with(project, story, &mut |path| {
        crate::fsio::read_project_text(&project.root, path)
            .ok()
            .flatten()
    })
}

fn ready_issues_with(
    project: &Project,
    story: &Story,
    read: &mut impl FnMut(&str) -> Option<String>,
) -> Vec<GateItem> {
    let path = story_path(&story.id);
    let Some(doc) = read(&path).and_then(|text| StoryDoc::parse(&story.id, &text)) else {
        return vec![issue(&path, "story does not parse or is missing")];
    };
    let mut items = Vec::new();
    let active = project.active_ids();
    if doc.acceptance.is_empty() {
        items.push(issue(
            &path,
            "the story needs at least one acceptance criterion",
        ));
    }
    for ac in &doc.acceptance {
        if ac.traces.is_empty() || ac.traces.iter().any(|id| !active.contains(id)) {
            items.push(issue(
                &path,
                format!("{} must cite active requirements or assumptions", ac.id),
            ));
        }
        if !doc.tests.iter().any(|t| t.covers.contains(&ac.id)) {
            items.push(issue(&path, format!("{} has no planned test", ac.id)));
        }
    }
    if !doc.open_questions.is_empty()
        || project
            .questions
            .items
            .iter()
            .any(|q| in_scope(&q.layer, &q.story, &story_scope(&story.id)) && q.status == "open")
    {
        items.push(issue(&path, "the story has open questions"));
    }
    for screen in &story.screens {
        let expected = format!("{}-{}", story.id.to_lowercase(), screen);
        let wireframe = format!("{}/{expected}.json", wireframe_dir(&story.id));
        let valid = read(&wireframe)
            .and_then(|t| serde_json::from_str::<qboot_diagram::ir::Envelope>(&t).ok())
            .is_some_and(|e| {
                e.diagram.kind == qboot_diagram::Kind::Wireframe && e.diagram.wireframe.is_some()
            });
        if !valid {
            items.push(issue(
                &wireframe,
                format!("screen {screen} needs a wireframe"),
            ));
        }
    }
    items
}

pub fn ready(project: &Project, story: &Story) -> bool {
    ready_issues(project, story).is_empty()
}

/// A single story's G9 requires Carded, not merely Ready.
pub fn g9(project: &Project, story: &Story) -> GateReport {
    let mut items = ready_issues(project, story);
    let tasks = StoryDoc::read(project, &story.id).map_or(Vec::new(), |d| d.tasks);
    if tasks.is_empty() {
        items.push(issue(
            &story_path(&story.id),
            "the story needs at least one task card",
        ));
    }
    let mut assigned = std::collections::BTreeMap::<String, u32>::new();
    let planned: BTreeSet<_> = StoryDoc::read(project, &story.id)
        .into_iter()
        .flat_map(|d| d.tests.into_iter().map(|t| t.name))
        .collect();
    for task in tasks {
        items.extend(g10(project, &task).items);
        if let Some(card) = TaskDoc::read(project, &task) {
            if card.story != story.id {
                items.push(issue(
                    &task_path(&task),
                    "task belongs to a different story",
                ));
            }
            for name in card.tests {
                *assigned.entry(name).or_default() += 1;
            }
        }
    }
    if planned.iter().any(|name| assigned.get(name) != Some(&1))
        || assigned.keys().any(|name| !planned.contains(name))
    {
        items.push(issue(
            &story_path(&story.id),
            "assign every planned test to exactly one task, with no extra tests",
        ));
    }
    report("G9", "Story readiness", "story is carded", items)
}

/// Backlog approval only requires the configured priority and walking skeleton Ready.
pub fn backlog_ready(project: &Project) -> GateReport {
    backlog_ready_with(
        project,
        project.config_u32("planning", "ready_priority", 2),
        &mut |path| {
            crate::fsio::read_project_text(&project.root, path)
                .ok()
                .flatten()
        },
    )
}

pub(crate) fn backlog_ready_with(
    project: &Project,
    threshold: u32,
    read: &mut impl FnMut(&str) -> Option<String>,
) -> GateReport {
    let mut items = Vec::new();
    if project.backlog.stories.is_empty() {
        items.push(issue(super::STORE, "the backlog has no stories"));
    }
    for story in project
        .backlog
        .stories
        .iter()
        .filter(|s| s.priority <= threshold || s.walking_skeleton)
    {
        items.extend(ready_issues_with(project, story, read));
    }
    report(
        "G9",
        "Backlog readiness",
        "required-priority and walking-skeleton stories are ready",
        items,
    )
}

pub fn task_budget(project: &Project) -> u32 {
    let loaded = crate::config::load(&crate::config::ConfigPaths {
        user: crate::config::user_config_path().unwrap_or_default(),
        project: Some(project.root.join(crate::project::CONFIG)),
    });
    loaded.settings.model.prompt_budget(project.config_u32(
        "planning",
        "implementer_max_tokens",
        8000,
    ))
}

pub fn task_tokens(project: &Project, task: &TaskDoc) -> (u32, Vec<GateItem>) {
    let mut count: u32 = 2000;
    let mut items = Vec::new();
    let mut paths: BTreeSet<String> = task.context_files.iter().cloned().collect();
    paths.insert("CONVENTIONS.md".into());
    for path in paths {
        match safe_path(project, &path).and_then(|p| fs::read_to_string(p).ok()) {
            Some(text) => count = count.saturating_add(qboot_model::tokens::estimate(&text).tokens),
            None => items.push(issue(
                &task_path(&task.id),
                format!("context file {path} is missing, unreadable, or outside the project"),
            )),
        }
    }
    count = count.saturating_add(qboot_model::tokens::estimate(&task.text).tokens);
    (count, items)
}

pub fn g10(project: &Project, id: &str) -> GateReport {
    let path = task_path(id);
    let Some(task) = TaskDoc::read(project, id) else {
        return report(
            "G10",
            "Task size and context",
            "task is missing",
            vec![issue(&path, "task does not parse or is missing")],
        );
    };
    task_check(project, &task)
}

pub fn task_check(project: &Project, task: &TaskDoc) -> GateReport {
    let path = task_path(&task.id);
    let max = project.config_u32("planning", "max_task_lines", 300);
    let (tokens, mut items) = task_tokens(project, task);
    let budget = task_budget(project);
    if task.est_lines > max {
        items.push(issue(
            &path,
            format!(
                "{} estimated lines exceeds {max}; split this task",
                task.est_lines
            ),
        ));
    }
    if tokens > budget {
        items.push(issue(
            &path,
            format!("context needs ~{tokens} tokens but the budget is {budget}; split this task"),
        ));
    }
    for file in &task.files {
        let (new, rel) = file
            .strip_prefix("new:")
            .map_or((false, file.as_str()), |s| (true, s));
        let valid = safe_path(project, rel).is_some_and(|p| new || p.is_file());
        if !valid {
            items.push(issue(
                &path,
                format!("file {file} must exist or use new:<path>, and stay inside the project"),
            ));
        }
    }
    report(
        "G10",
        "Task size and context",
        &format!(
            "{} / {max} lines; ~{tokens} / {budget} context tokens",
            task.est_lines
        ),
        items,
    )
}

/// Admission of a new plan only. A retained card may still say `new:` after
/// execution has created its file, so this must not become a universal G10 rule.
pub(crate) fn proposed_targets(project: &Project, files: &[String]) -> Vec<String> {
    let mut errors = Vec::new();
    for file in files {
        let (new, path) = file
            .strip_prefix("new:")
            .map_or((false, file.as_str()), |p| (true, p));
        match writable_target(project, path) {
            Ok(true) if new => errors.push(format!(
                "{path} already exists; declare its existing path without new:"
            )),
            Ok(false) if !new => errors.push(format!(
                "{path} does not exist; use new:<path> for a new file"
            )),
            Ok(_) => {}
            Err(message) => errors.push(message),
        }
    }
    errors
}

/// Return whether a writable ordinary target exists. Neither a new-file label
/// nor atomic replacement grants authority to overwrite a read-only file.
pub(crate) fn writable_target(project: &Project, path: &str) -> Result<bool, String> {
    #[cfg(unix)]
    {
        match crate::fsio::confined::ordinary_mode(&project.root, path)
            .map_err(|e| e.to_string())?
        {
            Some(mode) if mode & 0o222 == 0 => Err(format!(
                "{path} is read-only; remove it from the task write list"
            )),
            mode => Ok(mode.is_some()),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (project, path);
        Err("task target admission requires a supported confined filesystem".into())
    }
}

pub fn all_tasks(project: &Project) -> GateReport {
    let items = project
        .backlog
        .stories
        .iter()
        .filter_map(|s| StoryDoc::read(project, &s.id))
        .flat_map(|s| s.tasks)
        .flat_map(|id| g10(project, &id).items)
        .collect();
    report(
        "G10",
        "Task size and context",
        "all task cards fit line and context limits",
        items,
    )
}

/// Story and task sections are checked in their own trace namespace; AC1 from
/// one story can never satisfy a different story's trace.
pub fn traceability(project: &Project) -> GateReport {
    let mut items = Vec::new();
    for story in &project.backlog.stories {
        let mut ix = crate::drafting::id_index(project);
        ix.active.extend(transitions(project));
        let Some(doc) = StoryDoc::read(project, &story.id) else {
            items.push(issue(&story_path(&story.id), "story is missing or invalid"));
            continue;
        };
        ix.active
            .extend(doc.acceptance.iter().map(|a| a.id.clone()));
        for e in crate::docs::g5(&doc.text, &ix, &["Screens", "Tasks"]) {
            items.push(issue(&story_path(&story.id), e.message));
        }
        for task in doc.tasks {
            if let Some(task) = TaskDoc::read(project, &task) {
                for e in crate::docs::g5(
                    &task.text,
                    &ix,
                    &["Files touched", "Definition of done", "Context budget"],
                ) {
                    items.push(issue(&task_path(&task.id), e.message));
                }
            }
        }
        for e in crate::playback::diagrams_in(project, &wireframe_dir(&story.id)) {
            for tag in crate::playback::tags_of(&e.diagram) {
                if !tag.starts_with('?') && !ix.active.contains(tag) {
                    items.push(issue(
                        &wireframe_dir(&story.id),
                        format!("unknown wireframe trace {tag}"),
                    ));
                }
            }
        }
    }
    report(
        "G5",
        "Traceability",
        "story, test, wireframe and task traces resolve",
        items,
    )
}

pub fn templates(project: &Project) -> GateReport {
    let mut items = Vec::new();
    for story in &project.backlog.stories {
        if let Some(doc) = StoryDoc::read(project, &story.id) {
            if let Some(mut template) = crate::docs::template("story", None) {
                template.may_be_empty = &[
                    "Screens",
                    "Test list",
                    "Tasks",
                    "Out of scope",
                    "Open questions",
                    "Non-goals",
                ];
                for e in crate::docs::g6(&doc.text, &template) {
                    items.push(issue(&story_path(&story.id), e.message));
                }
            }
            for id in doc.tasks {
                if let Some(task) = TaskDoc::read(project, &id)
                    && let Some(template) = crate::docs::template("task", None)
                {
                    for e in crate::docs::g6(&task.text, &template) {
                        items.push(issue(&task_path(&id), e.message));
                    }
                }
            }
        } else {
            items.push(issue(&story_path(&story.id), "story is missing or invalid"));
        }
    }
    report(
        "G6",
        "Template completeness",
        "planning documents follow their stage templates",
        items,
    )
}
