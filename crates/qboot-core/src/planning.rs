//! Backlog files and derived story readiness (spec/03, spec/04, spec/06).
//! Markdown remains authoritative for editable stories, tests and task cards.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::error::ParseError;
use crate::formats::doc::{DocFile, DocKind};
use crate::formats::stores::{Checked, Extra};
use crate::project::Project;
use crate::state::Override;

pub mod artifacts;
pub mod gates;
pub(crate) mod readiness;
pub(crate) mod refinement_inputs;
pub(crate) mod split_inputs;

pub const STORE: &str = "backlog/backlog.toml";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Backlog {
    #[serde(default, rename = "epic")]
    pub epics: Vec<Epic>,
    #[serde(default, rename = "story")]
    pub stories: Vec<Story>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Epic {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub traces: Vec<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Story {
    pub id: String,
    pub epic: String,
    pub title: String,
    pub priority: u32,
    #[serde(default)]
    pub rank: u32,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub screens: Vec<String>,
    #[serde(default)]
    pub walking_skeleton: bool,
    #[serde(default)]
    pub refine_started: bool,
    #[serde(default)]
    pub interview_closed: bool,
    #[serde(default)]
    pub overrides: Vec<Override>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Checked for Backlog {
    fn check(&self, path: &str, text: &str) -> Result<(), ParseError> {
        let mut ids = BTreeSet::new();
        for (id, prefix) in self
            .epics
            .iter()
            .map(|e| (&e.id, "E-"))
            .chain(self.stories.iter().map(|s| (&s.id, "STORY-")))
        {
            if !ids.insert(id) || !numbered(id, prefix) {
                return Err(store_error(
                    path,
                    text,
                    id,
                    "invalid or duplicate backlog id",
                ));
            }
        }
        let epics: BTreeSet<_> = self.epics.iter().map(|e| &e.id).collect();
        let stories: BTreeSet<_> = self.stories.iter().map(|s| &s.id).collect();
        for story in &self.stories {
            if !(1..=5).contains(&story.priority)
                || !epics.contains(&story.epic)
                || story.depends_on.iter().any(|id| !stories.contains(id))
                || story.screens.iter().any(|s| !slug(s))
            {
                return Err(store_error(
                    path,
                    text,
                    &story.id,
                    "invalid priority, epic, dependency or screen",
                ));
            }
        }
        if cyclic(
            self.stories
                .iter()
                .map(|s| (s.id.clone(), s.depends_on.clone()))
                .collect(),
        ) {
            return Err(ParseError::new(
                "store.parse.backlog",
                path,
                1,
                "story dependencies contain a cycle",
            ));
        }
        Ok(())
    }
}

fn store_error(path: &str, text: &str, id: &str, message: &str) -> ParseError {
    let line = text
        .lines()
        .position(|line| line.contains(&format!("\"{id}\"")))
        .unwrap_or(0)
        + 1;
    ParseError::new(
        "store.parse.backlog",
        path,
        u32::try_from(line).unwrap_or(u32::MAX),
        message,
    )
}

pub fn numbered(value: &str, prefix: &str) -> bool {
    value
        .strip_prefix(prefix)
        .is_some_and(|n| n.len() == 3 && n.bytes().all(|b| b.is_ascii_digit()))
}

pub fn slug(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 40
        && value.as_bytes()[0].is_ascii_lowercase()
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn cyclic(edges: BTreeMap<String, Vec<String>>) -> bool {
    fn visit(
        id: &str,
        edges: &BTreeMap<String, Vec<String>>,
        visiting: &mut BTreeSet<String>,
        done: &mut BTreeSet<String>,
    ) -> bool {
        if done.contains(id) {
            return false;
        }
        if !visiting.insert(id.to_string()) {
            return true;
        }
        if edges
            .get(id)
            .is_some_and(|deps| deps.iter().any(|d| visit(d, edges, visiting, done)))
        {
            return true;
        }
        visiting.remove(id);
        done.insert(id.to_string());
        false
    }
    let mut visiting = BTreeSet::new();
    let mut done = BTreeSet::new();
    edges
        .keys()
        .any(|id| visit(id, &edges, &mut visiting, &mut done))
}

pub fn story_path(id: &str) -> String {
    format!("backlog/stories/{id}.md")
}
pub fn task_path(id: &str) -> String {
    format!("backlog/tasks/{id}.md")
}
pub fn wireframe_dir(id: &str) -> String {
    format!("docs/diagrams/story/{id}")
}
pub fn tests_key(id: &str) -> String {
    format!("{}#tests", story_path(id))
}
pub fn tasks_key(id: &str) -> String {
    format!("{}#tasks", story_path(id))
}
pub fn story_scope(id: &str) -> String {
    format!("story:{id}")
}

/// Scope identity is explicit in stores; ids remain globally allocated.
pub fn scope_story(scope: &str) -> Option<&str> {
    scope
        .strip_prefix("story:")
        .filter(|id| numbered(id, "STORY-"))
}

pub fn in_scope(layer: &str, story: &str, scope: &str) -> bool {
    match scope_story(scope) {
        Some(id) => layer == "story" && story == id,
        None => layer == scope && story.is_empty(),
    }
}

pub fn scope_parts(scope: &str) -> (&str, &str) {
    scope_story(scope).map_or((scope, ""), |id| ("story", id))
}

pub fn section(text: &str, heading: &str) -> String {
    let mut active = false;
    let mut fenced = false;
    let mut out = Vec::new();
    for line in text.lines() {
        if line.as_bytes().starts_with(&[96, 96, 96]) {
            fenced = !fenced;
        }
        if !fenced && let Some(h) = line.strip_prefix("## ") {
            if active {
                break;
            }
            active = h.trim() == heading;
        } else if active {
            out.push(line);
        }
    }
    out.join("\n").trim().to_string()
}

/// Change one section, preserving every byte outside that section.
pub fn replace_section(text: &str, heading: &str, body: &str) -> String {
    let mut offset = 0;
    let mut start = None;
    let mut end = text.len();
    let mut fenced = false;
    for line in text.split_inclusive('\n') {
        if line.as_bytes().starts_with(&[96, 96, 96]) {
            fenced = !fenced;
        }
        if !fenced && line.starts_with("## ") {
            if start.is_some() {
                end = offset;
                break;
            }
            if line.trim_end() == format!("## {heading}") {
                start = Some(offset + line.len());
            }
        }
        offset += line.len();
    }
    match start {
        Some(start) => format!("{}\n{}\n\n{}", &text[..start], body.trim(), &text[end..]),
        None => format!("{}\n## {heading}\n{}\n", text.trim_end(), body.trim()),
    }
}

pub fn tags(text: &str) -> Vec<String> {
    crate::formats::trace::trace_tags(text)
        .into_iter()
        .flat_map(|tag| tag.ids)
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Acceptance {
    pub id: String,
    pub text: String,
    pub traces: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PlannedTest {
    pub name: String,
    pub given: String,
    pub when: String,
    pub then: String,
    pub covers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryDoc {
    pub title: String,
    pub text: String,
    pub acceptance: Vec<Acceptance>,
    pub tests: Vec<PlannedTest>,
    pub tasks: Vec<String>,
    pub open_questions: String,
}

impl StoryDoc {
    pub fn read(project: &Project, id: &str) -> Option<Self> {
        let text = crate::fsio::read_project_text(&project.root, &story_path(id))
            .ok()
            .flatten()?;
        Self::parse(id, &text)
    }

    /// Parse the caller's exact inspected buffer without reopening its path.
    pub fn parse(id: &str, text: &str) -> Option<Self> {
        let parsed = DocFile::parse(&story_path(id), text, DocKind::Story).ok()?;
        if parsed.attr("id") != Some(id) {
            return None;
        }
        let title = parsed
            .title
            .as_deref()
            .unwrap_or_default()
            .strip_prefix(&format!("{id} "))
            .unwrap_or(parsed.title.as_deref().unwrap_or_default())
            .to_string();
        let acceptance = section(text, "Acceptance criteria")
            .lines()
            .filter_map(|line| {
                let line = line.strip_prefix("- ")?;
                let (id, body) = line.split_once(' ')?;
                if !id
                    .strip_prefix("AC")
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                {
                    return None;
                }
                Some(Acceptance {
                    id: id.to_string(),
                    text: body.to_string(),
                    traces: tags(body),
                })
            })
            .collect();
        let mut tests = Vec::<PlannedTest>::new();
        for line in section(text, "Test list").lines() {
            if let Some(line) = line.strip_prefix("- ") {
                let name = line.split_whitespace().nth(1).unwrap_or("");
                if !name.is_empty() {
                    tests.push(PlannedTest {
                        name: name.to_string(),
                        given: String::new(),
                        when: String::new(),
                        then: String::new(),
                        covers: tags(line),
                    });
                }
            } else if let Some(test) = tests.last_mut() {
                let line = line.trim();
                if let Some(value) = line.strip_prefix("Given: ") {
                    test.given = value.to_string();
                }
                if let Some(value) = line.strip_prefix("When: ") {
                    test.when = value.to_string();
                }
                if let Some(value) = line.strip_prefix("Then: ") {
                    test.then = value.to_string();
                }
            }
        }
        let tasks = section(text, "Tasks")
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|id| numbered(id, "TASK-"))
            .map(str::to_string)
            .collect();
        let open_questions = section(text, "Open questions");
        Some(Self {
            title,
            text: text.to_string(),
            acceptance,
            tests,
            tasks,
            open_questions,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDoc {
    pub id: String,
    pub story: String,
    pub title: String,
    pub est_lines: u32,
    pub files: Vec<String>,
    pub context_files: Vec<String>,
    pub depends_on: Vec<String>,
    pub tests: Vec<String>,
    pub text: String,
}

impl TaskDoc {
    pub fn read(project: &Project, id: &str) -> Option<Self> {
        Self::read_path(project, id, &task_path(id))
    }

    pub fn read_path(project: &Project, id: &str, path: &str) -> Option<Self> {
        let text = crate::fsio::read_project_text(&project.root, path)
            .ok()
            .flatten()?;
        Self::parse(path, id, text)
    }

    /// Parse the same bytes that an execution authority already verified.
    pub(crate) fn parse(path: &str, id: &str, text: String) -> Option<Self> {
        let doc = DocFile::parse(path, &text, DocKind::Task).ok()?;
        if doc.attr("id") != Some(id) {
            return None;
        }
        let list = |heading| {
            section(&text, heading)
                .lines()
                .filter_map(|l| l.strip_prefix("- ").map(str::to_string))
                .collect::<Vec<_>>()
        };
        let tests = list("Tests")
            .iter()
            .filter_map(|line| line.split_whitespace().next().map(str::to_string))
            .collect();
        Some(Self {
            id: id.to_string(),
            story: doc.attr("story")?.into(),
            title: doc
                .title
                .as_deref()
                .unwrap_or_default()
                .strip_prefix(&format!("{id} "))
                .unwrap_or(doc.title.as_deref().unwrap_or_default())
                .to_string(),
            est_lines: doc.attr("size")?.parse().ok()?,
            depends_on: doc
                .attr("depends")
                .unwrap_or("")
                .split_whitespace()
                .map(str::to_string)
                .collect(),
            files: list("Files touched"),
            context_files: list("Context budget"),
            tests,
            text,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum StoryStatus {
    NotReady,
    Refining,
    Ready,
    Carded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StorySummary {
    pub id: String,
    pub title: String,
    pub epic: String,
    pub epic_title: String,
    pub priority: u32,
    pub rank: u32,
    pub status: StoryStatus,
    pub depends_on: Vec<String>,
    pub unmet_dependencies: Vec<String>,
    pub walking_skeleton: bool,
    pub open_questions: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct BacklogView {
    pub review: Option<crate::review::ReviewPanel>,
    pub stories: Vec<StorySummary>,
    pub can_review: bool,
}

pub fn status(project: &Project, story: &Story) -> StoryStatus {
    if gates::ready(project, story) {
        let tasks = StoryDoc::read(project, &story.id).map_or(Vec::new(), |s| s.tasks);
        if !tasks.is_empty() && gates::g9(project, story).passed {
            StoryStatus::Carded
        } else {
            StoryStatus::Ready
        }
    } else if story.refine_started {
        StoryStatus::Refining
    } else {
        StoryStatus::NotReady
    }
}

pub fn view(project: &Project) -> BacklogView {
    let mut stories: Vec<_> = project
        .backlog
        .stories
        .iter()
        .map(|story| {
            let status = status(project, story);
            StorySummary {
                id: story.id.clone(),
                title: StoryDoc::read(project, &story.id)
                    .map_or_else(|| story.title.clone(), |d| d.title),
                epic: story.epic.clone(),
                epic_title: project
                    .backlog
                    .epics
                    .iter()
                    .find(|e| e.id == story.epic)
                    .map_or(String::new(), |e| e.title.clone()),
                priority: story.priority,
                rank: story.rank,
                status,
                depends_on: story.depends_on.clone(),
                unmet_dependencies: story
                    .depends_on
                    .iter()
                    .filter(|id| {
                        project
                            .backlog
                            .stories
                            .iter()
                            .find(|s| &s.id == *id)
                            .is_none_or(|s| {
                                !matches!(
                                    self::status(project, s),
                                    StoryStatus::Ready | StoryStatus::Carded
                                )
                            })
                    })
                    .cloned()
                    .collect(),
                walking_skeleton: story.walking_skeleton,
                open_questions: u32::try_from(
                    project
                        .questions
                        .items
                        .iter()
                        .filter(|q| {
                            in_scope(&q.layer, &q.story, &story_scope(&story.id))
                                && q.status == "open"
                        })
                        .count(),
                )
                .unwrap_or(u32::MAX),
            }
        })
        .collect();
    stories.sort_by_key(|s| (s.rank, s.priority, s.id.clone()));
    BacklogView {
        review: crate::review::panel(project, STORE),
        stories,
        can_review: gates::backlog_ready(project).passed,
    }
}

pub fn markdown(backlog: &Backlog) -> String {
    let mut out = String::from("<!-- generated by qboot; edits are overwritten -->\n# Backlog\n\n");
    for epic in &backlog.epics {
        out.push_str(&format!("## {} {}\n\n", epic.id, epic.title));
        let mut stories: Vec<_> = backlog
            .stories
            .iter()
            .filter(|s| s.epic == epic.id)
            .collect();
        stories.sort_by_key(|s| (s.rank, s.priority));
        for story in stories {
            out.push_str(&format!(
                "- {} {} · priority {}\n",
                story.id, story.title, story.priority
            ));
        }
        out.push('\n');
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum RefineStep {
    Interview,
    Wireframes,
    Tests,
    Tasks,
}

/// Reordering changes only rank. The destination must be in the same column;
/// readiness always comes from the artifact files and gates.
pub fn reordered(
    project: &Project,
    id: &str,
    before: Option<&str>,
) -> Result<Backlog, crate::error::CoreError> {
    let fail = |message: &str| crate::error::CoreError::Refused(message.to_string());
    let story = project
        .backlog
        .stories
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| fail("unknown story"))?;
    let column = status(project, story);
    if let Some(target) = before {
        let target = project
            .backlog
            .stories
            .iter()
            .find(|s| s.id == target)
            .ok_or_else(|| fail("unknown destination story"))?;
        if status(project, target) != column {
            return Err(fail(
                "dragging between columns is refused; refine the story to change its status",
            ));
        }
    }
    let mut backlog = project.backlog.clone();
    let mut order: Vec<_> = view(project)
        .stories
        .into_iter()
        .filter(|s| s.status == column)
        .map(|s| s.id)
        .collect();
    if before == Some(id) {
        return Ok(backlog);
    }
    order.retain(|s| s != id);
    let index = before
        .and_then(|target| order.iter().position(|s| s == target))
        .unwrap_or(order.len());
    order.insert(index, id.to_string());
    for (rank, id) in order.iter().enumerate() {
        if let Some(story) = backlog.stories.iter_mut().find(|s| &s.id == id) {
            story.rank = u32::try_from(rank).unwrap_or(u32::MAX);
        }
    }
    Ok(backlog)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TaskView {
    pub id: String,
    pub title: String,
    pub est_lines: u32,
    pub max_lines: u32,
    pub tokens: u32,
    pub budget: u32,
    pub files: Vec<String>,
    pub depends_on: Vec<String>,
    pub tests: Vec<String>,
    pub blocks: Vec<crate::blocks::DocBlock>,
    pub gate: crate::gates::GateReport,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct WireframeView {
    pub name: String,
    pub version: u32,
    pub scene: qboot_diagram::Layout,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StoryView {
    pub summary: StorySummary,
    pub blocks: Vec<crate::blocks::DocBlock>,
    pub acceptance: Vec<Acceptance>,
    pub screens: Vec<String>,
    pub interview: crate::interview::InterviewView,
    pub interview_closed: bool,
    pub wireframes: Vec<WireframeView>,
    pub tests: Vec<PlannedTest>,
    pub tasks: Vec<TaskView>,
    pub gates: Vec<crate::gates::GateReport>,
    pub reviews: Vec<crate::review::ReviewPanel>,
}

pub fn story_view(project: &Project, id: &str) -> Option<StoryView> {
    let story = project.backlog.stories.iter().find(|s| s.id == id)?;
    let summary = view(project).stories.into_iter().find(|s| s.id == id)?;
    let doc = StoryDoc::read(project, id)?;
    let mut opts = crate::playback::layout_opts(project);
    opts.tag_text.extend(
        doc.acceptance
            .iter()
            .map(|a| (a.id.clone(), a.text.clone())),
    );
    let wireframes = crate::playback::diagrams_in(project, &wireframe_dir(id))
        .iter()
        .filter_map(|e| {
            let scene = qboot_diagram::layout(&e.diagram, &opts).ok()?;
            let text = qboot_diagram::render_text(&scene, crate::playback::charset(project)).text;
            Some(WireframeView {
                name: e.diagram.name.clone(),
                version: e.version,
                scene,
                text,
            })
        })
        .collect();
    let tasks = doc
        .tasks
        .iter()
        .filter_map(|id| {
            let task = TaskDoc::read(project, id)?;
            Some(TaskView {
                id: id.clone(),
                title: task.title.clone(),
                est_lines: task.est_lines,
                max_lines: project.config_u32("planning", "max_task_lines", 300),
                tokens: gates::task_tokens(project, &task).0,
                budget: gates::task_budget(project),
                files: task.files.clone(),
                depends_on: task.depends_on.clone(),
                tests: task.tests.clone(),
                blocks: crate::blocks::parse(&task.text),
                gate: gates::g10(project, id),
            })
        })
        .collect();
    Some(StoryView {
        summary,
        blocks: crate::blocks::parse(&doc.text),
        acceptance: doc.acceptance,
        screens: story.screens.clone(),
        interview: crate::interview::view(project, &story_scope(id)),
        interview_closed: story.interview_closed,
        wireframes,
        tests: doc.tests,
        tasks,
        gates: vec![gates::g9(project, story)],
        reviews: [
            story_path(id),
            wireframe_dir(id),
            tests_key(id),
            tasks_key(id),
        ]
        .iter()
        .filter_map(|key| crate::review::panel(project, key))
        .collect(),
    })
}
