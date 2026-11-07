//! Sprint 0 cards live outside the frozen backlog (user decision, 2026-11-05).
use crate::{
    interview::Changes,
    planning::{
        self, TaskDoc,
        artifacts::{self, TaskCards},
    },
    project::Project,
    review::RenderedDoc,
    validators::SemanticIssue,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub mod proposal;

pub const PLAN: &str = "sprints/sprint-0/plan.md";
pub const TASKS: &str = "sprints/sprint-0/tasks";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Sprint0Task {
    pub card: planning::TaskView,
    pub state: crate::code_loop::TaskState,
    pub accepted: bool,
    pub blocked: Option<String>,
    pub reviews: Vec<crate::review::ReviewPanel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Sprint0View {
    pub planned: bool,
    pub proposal: Option<proposal::ProposalView>,
    pub proposal_error: Option<String>,
    pub planning_blocked: Option<String>,
    pub automated: bool,
    pub ready: bool,
    pub blocked: Option<String>,
    pub blocks: Vec<crate::blocks::DocBlock>,
    pub tasks: Vec<Sprint0Task>,
    pub reviews: Vec<crate::review::ReviewPanel>,
    pub gates: Vec<crate::gates::GateReport>,
}

pub fn view(project: &Project) -> Sprint0View {
    let plan = crate::fsio::read_project_text(&project.root, PLAN)
        .ok()
        .flatten();
    let planned = plan.is_some();
    let automated = project.config_bool("planning", "run_code_loop", true);
    let gates = if planned {
        vec![review_gate(project, false), size_gate(project)]
    } else {
        Vec::new()
    };
    let proposal_result = proposal::view(project);
    let proposal_error = proposal_result.as_ref().err().map(ToString::to_string);
    let proposal = proposal_result.ok().flatten();
    let escalations = crate::review::escalations(project);
    let active = task_ids(project);
    let planning_blocked = if crate::Layer::ALL
        .iter()
        .any(|&l| project.layer_state(l) != crate::LayerState::Approved)
    {
        Some("Approve all four design layers before planning Sprint 0.".into())
    } else if !crate::gates::g11(project).0.passed {
        Some("Approve the changed design artifacts first (G11).".into())
    } else if !project.backlog.stories.iter().any(|s| s.walking_skeleton) {
        Some("Select a walking-skeleton story first.".into())
    } else if escalations
        .iter()
        .any(|e| e.scope == "sprint0" || e.scope == proposal::SCOPE)
    {
        Some("Resolve the plan review escalation first.".into())
    } else {
        None
    };
    let blocked = if crate::Layer::ALL
        .iter()
        .any(|&l| project.layer_state(l) != crate::LayerState::Approved)
    {
        Some("Approve all four design layers before planning Sprint 0.".into())
    } else if !crate::gates::g11(project).0.passed {
        Some("Restore and approve the changed design artifacts first (G11).".into())
    } else if escalations.iter().any(|e| {
        e.scope == "sprint0"
            || e.scope == proposal::SCOPE
            || e.scope
                .strip_prefix("code:")
                .and_then(|s| s.split(':').next())
                .is_some_and(|id| active.iter().any(|t| t == id))
    }) {
        Some("Resolve the Sprint 0 escalation before continuing.".into())
    } else if gates.iter().any(|g| !g.passed) {
        Some("The current plan is stale or a guard failed. Restore its inputs, or generate a reviewed replacement proposal.".into())
    } else if !project.backlog.stories.iter().any(|s| s.walking_skeleton) {
        Some("Select a walking-skeleton story in the backlog first.".into())
    } else {
        None
    };
    let states: BTreeMap<_, _> = active
        .iter()
        .map(|id| (id.clone(), crate::code_loop::load(project, id)))
        .collect();
    let authority = if states.values().any(|state| state.phase == "accepted") {
        crate::execution::plan::AcceptedPlan::sprint0(project).ok()
    } else {
        None
    };
    let accepted_states: BTreeMap<_, _> = states
        .iter()
        .map(|(id, state)| {
            let accepted = authority
                .as_ref()
                .and_then(|plan| plan.task(id).ok())
                .is_some_and(|task| crate::code_loop::accepted_for(project, &task, state));
            (id.clone(), accepted)
        })
        .collect();
    let tasks = active.iter().filter_map(|id| {
        let task = task(project, id)?;
        let state = states.get(id)?.clone();
        let accepted = accepted_states.get(id).copied().unwrap_or(false);
        let task_block = blocked.clone().or_else(|| {
            if accepted { Some("Implementation accepted; frozen tests and source match the review.".into()) }
            else if state.phase == "accepted" { Some("Accepted source or frozen tests changed on disk. Restore them before continuing.".into()) }
            else if state.phase == "invalid_state" { Some("The code-task state cannot be read. Restore a verified state before continuing.".into()) }
            else { task.depends_on.iter().find(|d| !accepted_states.get(*d).copied().unwrap_or(false)).map(|dep| format!("Complete dependency {dep} first.")) }
        });
        let reviews = ["tests", "code"].iter().filter_map(|kind| crate::review::panel(project, &format!("{}/{kind}",task_path(id)))).collect();
        Some(Sprint0Task {card:planning::TaskView {
            id:task.id.clone(),title:task.title.clone(),est_lines:task.est_lines,max_lines:project.config_u32("planning","max_task_lines",300),
            tokens:planning::gates::task_tokens(project,&task).0,budget:planning::gates::task_budget(project),files:task.files.clone(),depends_on:task.depends_on.clone(),tests:task.tests.clone(),blocks:crate::blocks::parse(&task.text),gate:planning::gates::task_check(project,&task),
        },state,accepted,blocked:task_block,reviews})
    }).collect();
    Sprint0View {
        planned,
        proposal,
        proposal_error,
        planning_blocked,
        automated,
        ready: project.state.project.sprint0_ready && review_gate(project, automated).passed,
        blocked,
        blocks: plan.map(|p| crate::blocks::parse(&p)).unwrap_or_default(),
        tasks,
        reviews: crate::review::panel(project, PLAN).into_iter().collect(),
        gates,
    }
}
pub fn task_path(id: &str) -> String {
    format!("{TASKS}/{id}.md")
}

pub fn task_ids(project: &Project) -> Vec<String> {
    crate::fsio::read_project_text(&project.root, PLAN)
        .ok()
        .flatten()
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            line.strip_prefix("- [")
                .and_then(|s| s.split_once(']').map(|(id, _)| id))
        })
        .filter(|id| planning::numbered(id, "TASK-"))
        .map(str::to_string)
        .collect()
}

pub(crate) fn retained_test_names(project: &Project) -> Result<BTreeSet<String>, String> {
    let mut names = BTreeSet::new();
    crate::code_loop::frozen(project, None)?;
    for (artifact, record) in &project.state.review {
        if record.status != crate::review::ReviewStatus::Accepted {
            continue;
        }
        let Some(id) = artifact
            .strip_prefix(&format!("{TASKS}/"))
            .and_then(|p| p.strip_suffix(".md/tests"))
            .filter(|id| planning::numbered(id, "TASK-"))
        else {
            continue;
        };
        let state = crate::code_loop::load(project, id);
        if state.phase == "invalid_state" || state.test_names.is_empty() {
            return Err(format!(
                "retained frozen test state for {id} is missing or invalid"
            ));
        }
        names.extend(state.test_names);
    }
    Ok(names)
}

pub fn check(project: &Project, value: &Value) -> Vec<SemanticIssue> {
    let issue = |code: &str, message: String| SemanticIssue {
        code: code.into(),
        path: PLAN.into(),
        message,
    };
    let mut errors = artifacts::schema("task_cards", value);
    let Ok(cards) = serde_json::from_value::<TaskCards>(value.clone()) else {
        return vec![issue("sprint0.shape", "invalid task cards".into())];
    };
    if u32::try_from(cards.tasks.len())
        .ok()
        .and_then(|n| {
            project
                .ids
                .high_water
                .get("TASK")
                .copied()
                .unwrap_or(0)
                .checked_add(n)
        })
        .is_none()
    {
        errors.push(issue(
            "sprint0.ids",
            "TASK identifier space is exhausted".into(),
        ));
        return errors;
    }
    let keys: BTreeSet<_> = cards.tasks.iter().map(|t| t.key.clone()).collect();
    if keys.len() != cards.tasks.len() {
        errors.push(issue(
            "sprint0.duplicate",
            "task keys must be unique".into(),
        ));
    }
    let retained = match retained_test_names(project) {
        Ok(names) => names,
        Err(error) => {
            errors.push(issue("sprint0.frozen", error));
            BTreeSet::new()
        }
    };
    let mut names = BTreeSet::new();
    let mut index = crate::drafting::id_index(project);
    index.active.extend(planning::gates::transitions(project));
    for task in &cards.tasks {
        if task.story != "sprint0" {
            errors.push(issue(
                "sprint0.scope",
                "all cards must belong to sprint0".into(),
            ));
        }
        for dependency in &task.depends_on {
            if !keys.contains(dependency) {
                errors.push(issue(
                    "sprint0.dependency",
                    format!("unknown Sprint 0 dependency {dependency}"),
                ));
            }
        }
        for test in &task.tests {
            if retained.contains(&test.name) {
                errors.push(issue(
                    "sprint0.frozen",
                    format!(
                        "test {} is already frozen by retained work; use a fresh smoke-test name",
                        test.name
                    ),
                ));
            }
            if !names.insert(test.name.clone()) {
                errors.push(issue(
                    "sprint0.test",
                    format!("duplicate test {}", test.name),
                ));
            }
            let invalid: Vec<_> = test
                .covers
                .iter()
                .filter(|id| !index.active.contains(*id))
                .map(String::as_str)
                .collect();
            if !invalid.is_empty() {
                errors.push(issue(
                    "sprint0.trace",
                    format!(
                        "{} cites unknown or inactive traces: {}. Use active requirement IDs or contract transitions; Sprint 0 has no story-local AC labels.",
                        test.name, invalid.join(", ")
                    ),
                ));
            }
        }
        let rust_target = task
            .files
            .iter()
            .map(|p| p.strip_prefix("new:").unwrap_or(p))
            .any(|p| p.ends_with(".rs") && !crate::code_loop::test_file(p));
        if rust_target
            && let Err(message) = crate::contracts_check::stub_syntax(&task.contract.code)
        {
            errors.push(issue(
                "sprint0.contract_stub",
                format!("{}: {message}", task.key),
            ));
        }
        let candidate = artifacts::candidate_task(task);
        for error in planning::gates::task_check(project, &candidate).items {
            errors.push(issue("g10.split", error.message));
        }
        for error in crate::docs::g5(
            &candidate.text,
            &index,
            &["Files touched", "Definition of done", "Context budget"],
        ) {
            errors.push(issue("sprint0.trace", error.message));
        }
    }
    if planning::cyclic(
        cards
            .tasks
            .iter()
            .map(|t| (t.key.clone(), t.depends_on.clone()))
            .collect(),
    ) {
        errors.push(issue(
            "sprint0.cycle",
            "task dependencies contain a cycle".into(),
        ));
    }
    errors
}

pub fn apply(project: &Project, cards: &TaskCards) -> Changes {
    let mut ids = project.ids.clone();
    if u32::try_from(cards.tasks.len())
        .ok()
        .and_then(|n| {
            ids.high_water
                .get("TASK")
                .copied()
                .unwrap_or(0)
                .checked_add(n)
        })
        .is_none()
    {
        return Changes::default();
    }
    let keys: BTreeMap<_, _> = cards
        .tasks
        .iter()
        .map(|t| (t.key.clone(), ids.next("TASK")))
        .collect();
    let mut remaining: Vec<_> = cards.tasks.iter().collect();
    let mut ordered = Vec::new();
    while !remaining.is_empty() {
        let Some(index) = remaining
            .iter()
            .position(|t| t.depends_on.iter().all(|d| ordered.contains(d)))
        else {
            break;
        };
        let task = remaining.remove(index);
        ordered.push(task.key.clone());
    }
    let mut changes = Changes::default();
    for task in &cards.tasks {
        let dependencies: Vec<_> = task
            .depends_on
            .iter()
            .filter_map(|d| keys.get(d).cloned())
            .collect();
        changes.files.push((
            task_path(&keys[&task.key]),
            artifacts::render_task(&keys[&task.key], task, &dependencies),
        ));
    }
    let mut plan = String::from(
        "# Sprint 0 — Walking skeleton\n\nConnect one minimal end-to-end path through every architecture container. Business rules remain in the backlog.\n\n## Tasks in dependency order\n",
    );
    for key in ordered {
        let id = &keys[&key];
        plan.push_str(&format!("- [{id}](tasks/{id}.md)\n"));
    }
    plan.push_str("\n## Verification\n\nRun the task tests against generated stubs first, freeze accepted tests, then implement and run scripts/check.sh.\n");
    changes.files.push((PLAN.into(), plan));
    changes
        .files
        .push((crate::project::IDS.into(), ids.write()));
    changes
}

pub fn documents(project: &Project, value: &Value) -> Vec<RenderedDoc> {
    serde_json::from_value(value.clone())
        .ok()
        .map(|cards| apply(project, &cards))
        .into_iter()
        .flat_map(|c| c.files)
        .filter(|(path, _)| path.ends_with(".md"))
        .map(|(name, text)| RenderedDoc {
            name,
            head: text,
            sections: Vec::new(),
        })
        .collect()
}

pub fn task(project: &Project, id: &str) -> Option<TaskDoc> {
    TaskDoc::read_path(project, id, &task_path(id))
}

pub fn review_gate(project: &Project, require_code: bool) -> crate::gates::GateReport {
    use crate::gates::{GateItem, GateSeverity, Location};
    let mut items = Vec::new();
    let mut fail = |path: String, message: String| {
        items.push(GateItem {
            severity: GateSeverity::Error,
            message,
            location: Some(Location { path, line: None }),
        })
    };
    if let Err(error) = crate::code_loop::frozen(project, None) {
        fail(PLAN.into(), error);
    }
    let record = project.state.review.get(PLAN);
    #[cfg(unix)]
    if crate::execution::publication::pending(&project.root) {
        fail(PLAN.into(), "an interrupted reviewed write must be recovered in a writable project before continuing".into());
    }
    let ledger = record.and_then(|r| crate::execution::plan_record(project, &r.run_id).ok());
    if !crate::execution::plan_inputs(project).is_ok_and(|w| w.matches_fresh(&project.root)) {
        fail(
            PLAN.into(),
            "the working tree differs from the reviewed plan and recorded accepted outputs".into(),
        );
    }
    if ledger
        .as_ref()
        .map(|l| &l.inputs)
        .is_none_or(|w| !w.design.matches(project))
    {
        fail(
            PLAN.into(),
            "the Sprint 0 plan needs review against the current approved design and policy".into(),
        );
    }
    if !record.is_some_and(|r| r.status == crate::review::ReviewStatus::Accepted) {
        fail(
            PLAN.into(),
            "the Sprint 0 plan needs an accepted review".into(),
        );
    }
    let ids = task_ids(project);
    if ids.is_empty() {
        fail(PLAN.into(), "the Sprint 0 plan has no task cards".into());
    }
    for path in std::iter::once(PLAN.to_string()).chain(ids.iter().map(|id| task_path(id))) {
        let expected = ledger.as_ref().and_then(|l| l.hashes.get(&path));
        if expected.is_none_or(|hash| {
            crate::fsio::read_project(&project.root, &path, 32 * 1024 * 1024)
                .ok()
                .flatten()
                .is_none_or(|bytes| crate::hash::sha256_hex(&bytes) != *hash)
        }) {
            fail(
                path,
                "the Sprint 0 plan or card differs from its accepted review".into(),
            );
        }
    }
    if require_code {
        let authority = crate::execution::plan::AcceptedPlan::sprint0(project).ok();
        for id in ids {
            let state = crate::code_loop::load(project, &id);
            if !authority
                .as_ref()
                .and_then(|plan| plan.task(&id).ok())
                .is_some_and(|task| crate::code_loop::accepted_for(project, &task, &state))
            {
                fail(
                    task_path(&id),
                    format!("{id} needs accepted implementation and unchanged frozen tests"),
                );
            }
        }
    }
    crate::gates::GateReport {
        gate: "G13".into(),
        title: "Sprint 0 review and frozen inputs".into(),
        passed: items.is_empty(),
        summary: if items.is_empty() {
            "Sprint 0 artifacts and frozen hashes match their accepted reviews".into()
        } else {
            format!("{} problems", items.len())
        },
        items,
    }
}

pub fn size_gate(project: &Project) -> crate::gates::GateReport {
    let items = task_ids(project)
        .iter()
        .flat_map(|id| {
            task(project, id)
                .map(|task| planning::gates::task_check(project, &task).items)
                .unwrap_or_else(|| {
                    vec![planning::gates::issue(
                        &task_path(id),
                        "task is missing or invalid",
                    )]
                })
        })
        .collect::<Vec<_>>();
    crate::gates::GateReport {
        gate: "G10".into(),
        title: "Sprint 0 task size and context".into(),
        passed: items.is_empty(),
        summary: if items.is_empty() {
            "all Sprint 0 cards fit the size and context limits".into()
        } else {
            format!("{} problems", items.len())
        },
        items,
    }
}
