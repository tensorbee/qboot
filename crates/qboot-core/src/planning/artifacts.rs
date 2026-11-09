//! Validated planning artifacts and their file changes. No model calls or UI.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Backlog, Epic, PlannedTest, Story, StoryDoc, TaskDoc};
use crate::formats::stores::{self, Extra};
use crate::interview::Changes;
use crate::project::Project;
use crate::validators::SemanticIssue;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorySet {
    pub epics: Vec<EpicDraft>,
    pub stories: Vec<StoryDraft>,
    #[serde(default)]
    pub new_questions: Vec<crate::playback::DiagramNewQuestion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EpicDraft {
    pub key: String,
    pub title: String,
    pub traces: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryDraft {
    pub key: String,
    pub epic: String,
    pub title: String,
    pub role: String,
    pub capability: String,
    pub outcome: String,
    pub acceptance: Vec<CriterionDraft>,
    pub depends_on: Vec<String>,
    pub priority: u32,
    pub screens: Vec<String>,
    pub walking_skeleton: bool,
    pub traces: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CriterionDraft {
    pub given: String,
    pub when: String,
    pub then: String,
    pub traces: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestList {
    pub story: String,
    pub tests: Vec<PlannedTest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskCards {
    pub tasks: Vec<TaskDraft>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskDraft {
    pub key: String,
    pub title: String,
    pub story: String,
    pub files: Vec<String>,
    pub contract: Contract,
    pub behaviour: Vec<Step>,
    pub tests: Vec<TaskTest>,
    pub edge_cases: Vec<String>,
    pub depends_on: Vec<String>,
    pub est_lines: u32,
    pub context_files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit_scope: Option<crate::code_loop::exact::Scope>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Contract {
    pub language: String,
    pub code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    pub text: String,
    pub traces: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskTest {
    pub name: String,
    pub covers: Vec<String>,
}

fn issue(code: &str, message: impl Into<String>) -> SemanticIssue {
    SemanticIssue {
        code: code.into(),
        path: String::new(),
        message: message.into(),
    }
}

pub fn schema(name: &str, value: &Value) -> Vec<SemanticIssue> {
    match qboot_model::SchemaStore::builtin() {
        Ok(store) => match store.validate(name, value) {
            Some(issues) => issues
                .into_iter()
                .map(|e| issue("planning.schema", format!("{e:?}")))
                .collect(),
            None => vec![issue(
                "planning.schema",
                format!("unknown planning schema: {name}"),
            )],
        },
        Err(e) => vec![issue("planning.schema", e.to_string())],
    }
}

fn traces(ids: &[String], active: &BTreeSet<String>, issues: &mut Vec<SemanticIssue>) {
    for id in ids {
        if !active.contains(id) {
            issues.push(issue(
                "planning.trace",
                format!("unknown or inactive trace {id}"),
            ));
        }
    }
}

fn unique<'a>(items: impl Iterator<Item = &'a str>, what: &str, issues: &mut Vec<SemanticIssue>) {
    let mut seen = BTreeSet::new();
    for key in items {
        if !seen.insert(key) {
            issues.push(issue(
                "planning.duplicate",
                format!("duplicate {what} {key}"),
            ));
        }
    }
}

/// Count only new identities; re-splitting unchanged titles preserves IDs.
pub(crate) fn new_story_id_counts(before: &Backlog, set: &StorySet) -> (usize, usize) {
    (
        set.epics
            .iter()
            .filter(|e| {
                !before
                    .epics
                    .iter()
                    .any(|old| identity(&old.title) == identity(&e.title))
            })
            .count(),
        set.stories
            .iter()
            .filter(|s| {
                !before
                    .stories
                    .iter()
                    .any(|old| identity(&old.title) == identity(&s.title))
            })
            .count(),
    )
}

pub fn check_stories(project: &Project, value: &Value) -> Vec<SemanticIssue> {
    let mut issues = schema("story_set", value);
    issues.extend(crate::operator_question::check_array(
        value,
        "new_questions",
    ));
    let Ok(set) = serde_json::from_value::<StorySet>(value.clone()) else {
        return issues;
    };
    let active = project.active_ids();
    unique(
        set.epics
            .iter()
            .map(|e| e.key.as_str())
            .chain(set.stories.iter().map(|s| s.key.as_str())),
        "temporary key",
        &mut issues,
    );
    let epic_titles: Vec<_> = set.epics.iter().map(|e| identity(&e.title)).collect();
    let story_titles: Vec<_> = set.stories.iter().map(|s| identity(&s.title)).collect();
    unique(
        epic_titles.iter().map(String::as_str),
        "epic title",
        &mut issues,
    );
    unique(
        story_titles.iter().map(String::as_str),
        "story title",
        &mut issues,
    );
    let epics: BTreeSet<_> = set.epics.iter().map(|e| &e.key).collect();
    let stories: BTreeSet<_> = set.stories.iter().map(|s| &s.key).collect();
    let mut cited = BTreeSet::new();
    for epic in &set.epics {
        traces(&epic.traces, &active, &mut issues);
    }
    for story in &set.stories {
        if !epics.contains(&story.epic) {
            issues.push(issue(
                "story_set.epic",
                format!("{} has an unknown epic", story.key),
            ));
        }
        for id in &story.depends_on {
            if !stories.contains(id) {
                issues.push(issue(
                    "story_set.dependency",
                    format!("{} depends on unknown story {id}", story.key),
                ));
            }
        }
        traces(&story.traces, &active, &mut issues);
        cited.extend(story.traces.iter().cloned());
        for ac in &story.acceptance {
            traces(&ac.traces, &active, &mut issues);
            cited.extend(ac.traces.iter().cloned());
        }
        unique(
            story.screens.iter().map(String::as_str),
            "screen",
            &mut issues,
        );
    }
    for epic in &set.epics {
        if !set.stories.iter().any(|s| s.epic == epic.key) {
            issues.push(issue(
                "story_set.empty_epic",
                format!("{} has no stories", epic.key),
            ));
        }
    }
    if !set.stories.iter().any(|s| s.walking_skeleton) {
        issues.push(issue(
            "story_set.skeleton",
            "mark at least one walking-skeleton story",
        ));
    }
    if super::cyclic(
        set.stories
            .iter()
            .map(|s| (s.key.clone(), s.depends_on.clone()))
            .collect(),
    ) {
        issues.push(issue(
            "story_set.cycle",
            "story dependencies contain a cycle",
        ));
    }
    for r in project
        .requirements
        .items
        .iter()
        .filter(|r| r.status == "active" && r.layer != "story")
    {
        if !cited.contains(&r.id)
            && !set.new_questions.iter().any(|q| {
                crate::formats::trace::id_references(&format!("{} {}", q.question, q.why))
                    .iter()
                    .any(|(id, _)| id == &r.id)
            })
        {
            issues.push(issue(
                "story_set.coverage",
                format!(
                    "{} is not covered by any story; cover it or ask a question",
                    r.id
                ),
            ));
        }
    }
    issues
}

fn identity(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn apply_stories(project: &Project, set: &StorySet, at: &str) -> (Changes, Vec<String>) {
    apply_stories_with_review_questions(project, set, at, &[])
}

pub(crate) fn apply_stories_with_review_questions(
    project: &Project,
    set: &StorySet,
    at: &str,
    review_questions: &[(crate::playback::DiagramNewQuestion, Extra)],
) -> (Changes, Vec<String>) {
    let mut ids = project.ids.clone();
    let (mut changes, backlog) = story_documents(&project.backlog, set, &mut ids, |id| {
        StoryDoc::read(project, id)
    });
    let mut p = project.clone();
    let mut builder = crate::playback::QuestionBuilder::new(&mut p, &mut ids, "backlog");
    let (_, questions) = builder.add(&set.new_questions, "review", |_| Extra::new());
    let prompts: Vec<_> = review_questions.iter().map(|(q, _)| q.clone()).collect();
    builder.add(&prompts, "review", |index| {
        review_questions[index].1.clone()
    });
    builder.finish(at, &mut changes);
    if let Some((_, content)) = changes
        .files
        .iter_mut()
        .find(|(path, _)| path == crate::project::IDS)
    {
        *content = ids.write();
    } else {
        changes
            .files
            .push((crate::project::IDS.into(), ids.write()));
    }
    save_backlog(&mut changes, &backlog);
    (changes, questions)
}

/// Pure document/identity producer, reused with retained originals during replay.
pub(crate) fn story_documents(
    before: &Backlog,
    set: &StorySet,
    ids: &mut crate::ids::Ids,
    mut read: impl FnMut(&str) -> Option<StoryDoc>,
) -> (Changes, Backlog) {
    let mut keys = BTreeMap::new();
    for epic in &set.epics {
        let existing = before
            .epics
            .iter()
            .find(|e| identity(&e.title) == identity(&epic.title));
        keys.insert(
            epic.key.clone(),
            existing.map_or_else(|| ids.next("E"), |e| e.id.clone()),
        );
    }
    for story in &set.stories {
        let existing = before
            .stories
            .iter()
            .find(|s| identity(&s.title) == identity(&story.title));
        keys.insert(
            story.key.clone(),
            existing.map_or_else(|| ids.next("STORY"), |s| s.id.clone()),
        );
    }
    let mut backlog = Backlog {
        extra: before.extra.clone(),
        ..Backlog::default()
    };
    let mut changes = Changes::default();
    for epic in &set.epics {
        backlog.epics.push(Epic {
            id: keys[&epic.key].clone(),
            title: epic.title.clone(),
            traces: epic.traces.clone(),
            extra: before
                .epics
                .iter()
                .find(|e| e.id == keys[&epic.key])
                .map_or_else(Extra::new, |e| e.extra.clone()),
        });
    }
    for (rank, story) in set.stories.iter().enumerate() {
        let id = keys[&story.key].clone();
        let epic = keys[&story.epic].clone();
        let existing = before.stories.iter().find(|s| s.id == id);
        let mut text = format!(
            "<!-- qboot:story id={id} epic={epic} -->\n# {id} {}\nTraces: [{}]\n\nAs a {}, I want {}, so that {}. [{}]\n\n## Acceptance criteria\n",
            story.title,
            story.traces.join(", "),
            story.role,
            story.capability,
            story.outcome,
            story.traces.join(", ")
        );
        for (i, ac) in story.acceptance.iter().enumerate() {
            text.push_str(&format!(
                "- AC{} Given {} When {} Then {} [{}]\n",
                i + 1,
                ac.given,
                ac.when,
                ac.then,
                ac.traces.join(", ")
            ));
        }
        text.push_str("\n## Screens\n");
        for screen in &story.screens {
            text.push_str(&format!(
                "- {screen} → {}/{}-{screen}.json\n",
                super::wireframe_dir(&id),
                id.to_lowercase()
            ));
        }
        text.push_str("\n## Test list\n\n## Out of scope\n\n## Open questions\n\n## Tasks\n");
        if let Some(old) = existing.and_then(|s| read(&s.id)) {
            // Re-closing an interview can split the same logical story again.
            // Update its authored fields without erasing refinement or human sections.
            if let (Some(new_head), Some(old_head)) = (text.find("\n## "), old.text.find("\n## ")) {
                let mut merged = format!("{}{}", &text[..new_head], &old.text[old_head..]);
                for heading in ["Acceptance criteria", "Screens"] {
                    merged =
                        super::replace_section(&merged, heading, &super::section(&text, heading));
                }
                text = merged;
            }
        }
        changes.files.push((super::story_path(&id), text));
        backlog.stories.push(Story {
            id,
            epic,
            title: story.title.clone(),
            priority: story.priority,
            rank: existing.map_or_else(|| u32::try_from(rank).unwrap_or(u32::MAX), |s| s.rank),
            depends_on: story
                .depends_on
                .iter()
                .map(|key| keys[key].clone())
                .collect(),
            screens: story.screens.clone(),
            walking_skeleton: story.walking_skeleton,
            refine_started: existing.is_some_and(|s| s.refine_started),
            interview_closed: existing.is_some_and(|s| s.interview_closed),
            overrides: existing.map_or_else(Vec::new, |s| s.overrides.clone()),
            extra: existing.map_or_else(Extra::new, |s| s.extra.clone()),
        });
    }
    // Removed stories remain historical in review artifacts; their IDs are never reassigned.
    changes.remove.extend(
        before
            .stories
            .iter()
            .filter(|s| !backlog.stories.iter().any(|next| next.id == s.id))
            .map(|s| super::story_path(&s.id)),
    );
    (changes, backlog)
}

pub fn save_backlog(changes: &mut Changes, backlog: &Backlog) {
    changes
        .files
        .push((super::STORE.into(), stores::write(backlog)));
    changes
        .files
        .push(("backlog/backlog.md".into(), super::markdown(backlog)));
}

pub fn check_tests(project: &Project, story: &str, value: &Value) -> Vec<SemanticIssue> {
    let mut issues = schema("test_list", value);
    let Ok(list) = serde_json::from_value::<TestList>(value.clone()) else {
        return issues;
    };
    let Some(doc) = StoryDoc::read(project, story) else {
        issues.push(issue("test_list.story", "story is missing"));
        return issues;
    };
    if list.story != story {
        issues.push(issue(
            "test_list.story",
            "test list belongs to another story",
        ));
    }
    unique(
        list.tests.iter().map(|t| t.name.as_str()),
        "test name",
        &mut issues,
    );
    let acs: BTreeSet<_> = doc.acceptance.iter().map(|a| a.id.clone()).collect();
    let mut valid = project.active_ids();
    valid.extend(acs.iter().cloned());
    valid.extend(super::gates::transitions(project));
    for test in &list.tests {
        traces(&test.covers, &valid, &mut issues);
    }
    for ac in acs {
        if !list.tests.iter().any(|t| t.covers.contains(&ac)) {
            issues.push(issue("test_list.coverage", format!("{ac} needs a test")));
        }
    }
    issues
}

pub fn tests_markdown(tests: &[PlannedTest]) -> String {
    tests
        .iter()
        .enumerate()
        .map(|(i, t)| {
            format!(
                "- T{} {} [{}]\n  Given: {}\n  When: {}\n  Then: {}\n",
                i + 1,
                t.name,
                t.covers.join(", "),
                t.given,
                t.when,
                t.then
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn apply_tests(project: &Project, list: &TestList) -> Changes {
    let path = super::story_path(&list.story);
    let text = fs::read_to_string(project.root.join(&path)).unwrap_or_default();
    test_documents(&text, list)
}

pub(crate) fn test_documents(text: &str, list: &TestList) -> Changes {
    Changes {
        files: vec![(
            super::story_path(&list.story),
            super::replace_section(text, "Test list", &tests_markdown(&list.tests)),
        )],
        remove: Vec::new(),
    }
}

pub fn render_task(id: &str, task: &TaskDraft, dependencies: &[String]) -> String {
    let fence = char::from(96).to_string().repeat(3);
    let mut text = format!(
        "<!-- qboot:task id={id} story={} size={} depends=\"{}\" -->\n# {id} {}\n\n## Files touched\n",
        task.story,
        task.est_lines,
        dependencies.join(" "),
        task.title
    );
    for file in &task.files {
        text.push_str(&format!("- {file}\n"));
    }
    text.push_str(&format!(
        "\n## Contract\n{fence}{}\n{}\n{fence}\nTraces: [{}]\n\n## Behaviour\n",
        task.contract.language,
        task.contract.code,
        task.behaviour
            .first()
            .map_or(String::new(), |b| b.traces.join(", "))
    ));
    for (i, step) in task.behaviour.iter().enumerate() {
        text.push_str(&format!(
            "{}. {} [{}]\n",
            i + 1,
            step.text,
            step.traces.join(", ")
        ));
    }
    text.push_str("\n## Tests\n");
    for test in &task.tests {
        text.push_str(&format!("- {} [{}]\n", test.name, test.covers.join(", ")));
    }
    text.push_str("\n## Edge cases\n");
    let trace = task
        .behaviour
        .first()
        .map_or(String::new(), |b| b.traces.join(", "));
    for edge in &task.edge_cases {
        text.push_str(&format!("- {edge} [{trace}]\n"));
    }
    text.push_str("\n## Definition of done\n- scripts/check.sh passes\n\n## Context budget\n");
    for file in &task.context_files {
        text.push_str(&format!("- {file}\n"));
    }
    if let Some(scope) = &task.edit_scope {
        // Typed values serialize without an I/O or fallible custom serializer.
        if let Ok(json) = serde_json::to_string(scope) {
            text.push_str(&format!(
                "\n## Exact edit scope\n{fence}json\n{json}\n{fence}\nEdit only these exact source spans. [{trace}]\n"
            ));
        }
    }
    text
}

pub fn candidate_task(task: &TaskDraft) -> TaskDoc {
    TaskDoc {
        id: task.key.clone(),
        story: task.story.clone(),
        title: task.title.clone(),
        est_lines: task.est_lines,
        files: task.files.clone(),
        context_files: task.context_files.clone(),
        depends_on: task.depends_on.clone(),
        tests: task.tests.iter().map(|t| t.name.clone()).collect(),
        text: render_task(&task.key, task, &task.depends_on),
    }
}

/// Dependencies must survive replacement of the selected story's old cards.
pub(crate) fn replaced_card_dependencies(story: &StoryDoc, cards: &TaskCards) -> BTreeSet<String> {
    cards
        .tasks
        .iter()
        .flat_map(|t| t.depends_on.iter())
        .filter(|d| story.tasks.contains(d))
        .cloned()
        .collect()
}

/// Canonical task filenames have exactly three digits. Check before allocation,
/// including imported counters that exceed the supported range.
pub(crate) fn task_ids_fit(ids: &crate::ids::Ids, count: usize) -> bool {
    let mark = ids.high_water.get("TASK").copied().unwrap_or(0);
    mark <= 999 && count <= (999 - mark) as usize
}

pub fn check_tasks(project: &Project, story: &str, value: &Value) -> Vec<SemanticIssue> {
    let mut issues = schema("task_cards", value);
    let Ok(cards) = serde_json::from_value::<TaskCards>(value.clone()) else {
        return issues;
    };
    if !task_ids_fit(&project.ids, cards.tasks.len()) {
        issues.push(issue(
            "task_cards.ids_exhausted",
            "Task IDs cannot fit this batch within the canonical three-digit range. Reduce the batch without dropping required tests.",
        ));
    }
    let Some(doc) = StoryDoc::read(project, story) else {
        issues.push(issue("task_cards.story", "story is missing"));
        return issues;
    };
    unique(
        cards.tasks.iter().map(|t| t.key.as_str()),
        "task key",
        &mut issues,
    );
    for dependency in replaced_card_dependencies(&doc, &cards) {
        issues.push(issue("task_cards.retired_dependency", format!("Dependency {dependency} is being replaced; use a new card in this batch or a retained card instead.")));
    }
    let mut active = project.active_ids();
    active.extend(doc.acceptance.iter().map(|a| a.id.clone()));
    let keys: BTreeSet<_> = cards.tasks.iter().map(|t| t.key.as_str()).collect();
    let mut assigned = BTreeMap::<String, u32>::new();
    for task in &cards.tasks {
        for message in super::gates::proposed_targets(project, &task.files) {
            issues.push(issue("task_cards.target", message));
        }
        if task.story != story {
            issues.push(issue("task_cards.story", "task belongs to another story"));
        }
        for step in &task.behaviour {
            traces(&step.traces, &active, &mut issues);
        }
        for test in &task.tests {
            *assigned.entry(test.name.clone()).or_default() += 1;
            match doc.tests.iter().find(|t| t.name == test.name) {
                Some(planned) if planned.covers == test.covers => {}
                _ => issues.push(issue(
                    "task_cards.test",
                    format!("{} must match the approved test list", test.name),
                )),
            }
        }
        for dependency in &task.depends_on {
            if !keys.contains(dependency.as_str()) && TaskDoc::read(project, dependency).is_none() {
                issues.push(issue(
                    "task_cards.dependency",
                    format!("unknown task {dependency}"),
                ));
            }
        }
        let task = candidate_task(task);
        if let Err(message) = crate::code_loop::exact::validate_scope(project, &task) {
            issues.push(issue("task_cards.exact_edit", message));
        }
        for error in super::gates::task_check(project, &task).items {
            issues.push(issue("g10.split", error.message));
        }
        let mut ix = crate::drafting::id_index(project);
        ix.active
            .extend(doc.acceptance.iter().map(|a| a.id.clone()));
        ix.active.extend(super::gates::transitions(project));
        for error in crate::docs::g5(
            &task.text,
            &ix,
            &["Files touched", "Definition of done", "Context budget"],
        ) {
            issues.push(issue("task_cards.trace", error.message));
        }
    }
    for test in &doc.tests {
        if assigned.get(&test.name) != Some(&1) {
            issues.push(issue(
                "task_cards.assignment",
                format!("assign test {} to exactly one card", test.name),
            ));
        }
    }
    if super::cyclic(
        cards
            .tasks
            .iter()
            .map(|t| (t.key.clone(), t.depends_on.clone()))
            .collect(),
    ) {
        issues.push(issue(
            "task_cards.cycle",
            "task dependencies contain a cycle",
        ));
    }
    issues
}

pub fn apply_tasks(project: &Project, story: &str, cards: &TaskCards) -> Changes {
    let mut ids = project.ids.clone();
    let text = fs::read_to_string(project.root.join(super::story_path(story))).unwrap_or_default();
    task_documents(story, &text, cards, &mut ids)
}

pub(crate) fn task_documents(
    story: &str,
    text: &str,
    cards: &TaskCards,
    ids: &mut crate::ids::Ids,
) -> Changes {
    let keys: BTreeMap<_, _> = cards
        .tasks
        .iter()
        .map(|t| (t.key.clone(), ids.next("TASK")))
        .collect();
    let mut changes = Changes::default();
    for task in &cards.tasks {
        let deps: Vec<_> = task
            .depends_on
            .iter()
            .map(|d| keys.get(d).cloned().unwrap_or_else(|| d.clone()))
            .collect();
        changes.files.push((
            super::task_path(&keys[&task.key]),
            render_task(&keys[&task.key], task, &deps),
        ));
    }
    let path = super::story_path(story);
    let links = cards
        .tasks
        .iter()
        .map(|t| format!("- {}", keys[&t.key]))
        .collect::<Vec<_>>()
        .join("\n");
    changes
        .files
        .push((path, super::replace_section(text, "Tasks", &links)));
    changes
        .files
        .push((crate::project::IDS.into(), ids.write()));
    if let Some(old) = StoryDoc::parse(story, text) {
        changes
            .remove
            .extend(old.tasks.iter().map(|id| super::task_path(id)));
    }
    changes
}
