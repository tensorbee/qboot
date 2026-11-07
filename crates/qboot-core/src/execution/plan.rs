//! Execution authority comes from an approved plan and its exact recorded writes.
//! These handles cannot be constructed from a task filename or deserialized input.
use super::{PlanRecord, StageInputs};
use crate::{error::CoreError, planning::TaskDoc, project::Project, review::ReviewStatus};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct AcceptedPlan<'project> {
    project: &'project Project,
    run: String,
    record: PlanRecord,
    expected: StageInputs,
    tasks: BTreeMap<String, (String, TaskDoc)>,
}

pub(crate) struct TaskRef<'a> {
    plan: &'a AcceptedPlan<'a>,
    path: &'a str,
    card: &'a TaskDoc,
}

fn refused(message: impl Into<String>) -> CoreError {
    CoreError::Refused(message.into())
}

fn read_member(
    root: &std::path::Path,
    path: &str,
    expected: &str,
    remaining: &mut usize,
) -> Result<String, CoreError> {
    if *remaining == 0 {
        return Err(refused(
            "approved plan members exceed their aggregate read budget",
        ));
    }
    let result = (|| {
        let bytes = crate::fsio::read_project(root, path, (*remaining).min(32 * 1024 * 1024))?
            .ok_or_else(|| refused(format!("approved plan member {path} is missing")))?;
        *remaining = remaining.saturating_sub(bytes.len());
        if crate::hash::sha256_hex(&bytes) != expected {
            return Err(refused(format!("approved plan member {path} changed")));
        }
        String::from_utf8(bytes).map_err(|e| refused(e.to_string()))
    })();
    if result.is_err() {
        *remaining = 0;
    }
    result
}

impl<'project> AcceptedPlan<'project> {
    pub(crate) fn sprint0(project: &'project Project) -> Result<Self, CoreError> {
        #[cfg(unix)]
        if super::publication::pending(&project.root) {
            return Err(refused(
                "recover the interrupted reviewed write before resolving a plan",
            ));
        }
        let review = project
            .state
            .review
            .get(crate::sprint0::PLAN)
            .filter(|r| r.status == ReviewStatus::Accepted)
            .ok_or_else(|| refused("execution needs an accepted plan"))?;
        let record = super::plan_record(project, &review.run_id)?;
        let expected = super::plan_inputs(project)?;
        if !record.inputs.design.matches(project) {
            return Err(refused(
                "the approved plan's recorded execution inputs changed",
            ));
        }
        crate::code_loop::frozen(project, None).map_err(refused)?;
        let mut remaining = 256 * 1024 * 1024usize;
        let mut read = |path: &str| -> Result<String, CoreError> {
            let expected = record
                .hashes
                .get(path)
                .ok_or_else(|| refused(format!("approved plan has no witness for {path}")))?;
            read_member(&project.root, path, expected, &mut remaining)
        };
        let plan = read(crate::sprint0::PLAN)?;
        let ids: Vec<_> = plan
            .lines()
            .filter_map(|line| {
                line.strip_prefix("- [")
                    .and_then(|s| s.split_once(']').map(|(id, _)| id))
            })
            .collect();
        let unique: BTreeSet<_> = ids.iter().copied().collect();
        if ids.is_empty()
            || ids.len() > 4096
            || unique.len() != ids.len()
            || ids.iter().any(|id| !crate::planning::numbered(id, "TASK-"))
        {
            return Err(refused(
                "approved task membership is empty, duplicated or invalid",
            ));
        }
        let mut tasks = BTreeMap::new();
        for id in ids {
            let path = crate::sprint0::task_path(id);
            let card = TaskDoc::parse(&path, id, read(&path)?)
                .ok_or_else(|| refused(format!("approved card {id} cannot be parsed")))?;
            if card.story != "sprint0"
                || card.depends_on.iter().any(|d| !unique.contains(d.as_str()))
            {
                return Err(refused(
                    "approved card scope or dependencies differ from its plan",
                ));
            }
            tasks.insert(id.to_string(), (path, card));
        }
        if crate::planning::cyclic(
            tasks
                .iter()
                .map(|(id, (_, card))| (id.clone(), card.depends_on.clone()))
                .collect(),
        ) {
            return Err(refused("approved task dependencies contain a cycle"));
        }
        // Read/parse/hash each member from the same bytes, then recheck the
        // complete source population. A current directory is never a new baseline.
        if !expected.matches_fresh(&project.root) {
            return Err(refused(
                "execution inputs changed while resolving the approved plan",
            ));
        }
        let state = crate::fsio::read_project_text(&project.root, crate::project::STATE)?
            .ok_or_else(|| refused("project state disappeared while resolving the plan"))?;
        let state = crate::state::StateFile::parse(crate::project::STATE, &state)?;
        if state.review.get(crate::sprint0::PLAN) != Some(review) {
            return Err(refused(
                "plan selection changed while resolving its authority",
            ));
        }
        Ok(Self {
            project,
            run: review.run_id.clone(),
            record,
            expected,
            tasks,
        })
    }

    pub(crate) fn task(&self, id: &str) -> Result<TaskRef<'_>, CoreError> {
        let (path, card) = self
            .tasks
            .get(id)
            .ok_or_else(|| refused("task does not belong to the resolved approved plan"))?;
        Ok(TaskRef {
            plan: self,
            path,
            card,
        })
    }
}

impl TaskRef<'_> {
    pub(crate) fn belongs_to(&self, project: &Project) -> bool {
        std::ptr::eq(self.plan.project, project)
    }
    pub(crate) fn card(&self) -> &TaskDoc {
        self.card
    }
    pub(crate) fn path(&self) -> &str {
        self.path
    }
    pub(crate) fn inputs(&self) -> &StageInputs {
        &self.plan.expected
    }
    pub(crate) fn run(&self) -> &str {
        &self.plan.run
    }
    pub(crate) fn original_inputs(&self) -> &StageInputs {
        &self.plan.record.inputs
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::engine::{Command, Engine, Outcome};
    use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
    use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
    use serde_json::json;
    use std::{fs, sync::Arc};

    #[test]
    fn member_reads_share_one_byte_budget_and_refuse_before_io_when_exhausted() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("plan.md"), "aé").unwrap();
        fs::write(root.path().join("card.md"), "β").unwrap();
        let first = crate::hash::sha256_hex("aé".as_bytes());
        let second = crate::hash::sha256_hex("β".as_bytes());
        let mut quota = 5;
        assert_eq!(
            read_member(root.path(), "plan.md", &first, &mut quota).unwrap(),
            "aé"
        );
        assert_eq!(
            read_member(root.path(), "card.md", &second, &mut quota).unwrap(),
            "β"
        );
        assert!(
            read_member(root.path(), "absent.md", &first, &mut quota)
                .unwrap_err()
                .to_string()
                .contains("budget")
        );
        let mut quota = 4;
        read_member(root.path(), "plan.md", &first, &mut quota).unwrap();
        assert!(read_member(root.path(), "card.md", &second, &mut quota).is_err());
        assert_eq!(quota, 0, "a failed lookup cannot leave quota reusable");
        let mut quota = 5;
        assert!(read_member(root.path(), "plan.md", &second, &mut quota).is_err());
        assert_eq!(quota, 0);
        assert_eq!(
            fs::read_to_string(root.path().join("plan.md")).unwrap(),
            "aé"
        );
        assert_eq!(
            fs::read_to_string(root.path().join("card.md")).unwrap(),
            "β"
        );
    }

    async fn proposal() -> (tempfile::TempDir, Engine, MockServer, String, String) {
        proposal_with(Vec::new()).await
    }

    async fn proposal_with(
        extra: Vec<ScriptedCall>,
    ) -> (tempfile::TempDir, Engine, MockServer, String, String) {
        proposal_with_second(extra, false).await
    }

    async fn proposal_with_second(
        extra: Vec<ScriptedCall>,
        second: bool,
    ) -> (tempfile::TempDir, Engine, MockServer, String, String) {
        let root = tempfile::tempdir().unwrap();
        qboot_testkit::sprint0::write_project(root.path()).unwrap();
        let mut cards = json!({"tasks":[{"key":"tmp:1","title":"Connect addition","story":"sprint0","files":["src/lib.rs","new:tests/add.rs"],"contract":{"language":"rust","code":"pub fn add(a: i32, b: i32) -> i32;"},"behaviour":[{"text":"Expose addition","traces":["R-CON-001"]}],"tests":[{"name":"adds_values","covers":["R-CON-001"]}],"edge_cases":[],"depends_on":[],"est_lines":30,"context_files":["CONVENTIONS.md"]}]});
        if second {
            cards["tasks"].as_array_mut().unwrap().push(json!({"key":"tmp:2","title":"Connect second path","story":"sprint0","files":["new:src/second.rs","new:tests/second.rs"],"contract":{"language":"rust","code":"pub fn second(a: i32, b: i32) -> i32;"},"behaviour":[{"text":"Expose the second approved path","traces":["R-CON-001"]}],"tests":[{"name":"adds_second","covers":["R-CON-001"]}],"edge_cases":[],"depends_on":["tmp:1"],"est_lines":30,"context_files":["CONVENTIONS.md"]}));
        }
        let mut calls = vec![
            ScriptedCall::new("task-carder", &cards.to_string()),
            ScriptedCall::new(
                "reviewer",
                &json!({"lens":"completeness","findings":[]}).to_string(),
            ),
        ];
        calls.extend(extra);
        let server = MockServer::start(Scenario::new(calls)).await.unwrap();
        let engine = Engine::open(root.path(), false).unwrap();
        engine.set_model(Some(Arc::new(
            Client::new(
                ModelConfig {
                    base_url: server.base_url(),
                    ..ModelConfig::default()
                },
                Capabilities::for_profile(ServerProfile::LlamaCpp),
                Arc::new(SchemaStore::builtin().unwrap()),
            )
            .unwrap(),
        )));
        let Outcome::PlanProposed { run_id, hash } =
            engine.run(Command::PlanSprint0).await.unwrap()
        else {
            panic!("the fixture must pass actual plan review before synthetic test approval")
        };
        (root, engine, server, run_id, hash)
    }

    #[tokio::test]
    async fn a_reviewed_proposal_is_not_an_executable_plan() {
        let (root, _engine, server, _, _) = proposal().await;
        assert!(AcceptedPlan::sprint0(&Project::load(root.path()).unwrap()).is_err());
        assert_eq!(server.remaining(), 0);
        assert!(server.failures().is_empty());
    }

    #[tokio::test]
    async fn explicit_approval_resolves_exact_cards_without_changing_the_backlog() {
        let (root, engine, server, run_id, hash) = proposal().await;
        let backlog = fs::read(root.path().join(crate::planning::STORE)).unwrap();
        engine
            .run(Command::ApproveSprint0 {
                run_id: run_id.clone(),
                hash,
            })
            .await
            .unwrap();
        let project = Project::load(root.path()).unwrap();
        let plan = AcceptedPlan::sprint0(&project).unwrap();
        let task = plan.task("TASK-001").unwrap();
        assert_eq!(task.path(), "sprints/sprint-0/tasks/TASK-001.md");
        assert_eq!(task.card().story, "sprint0");
        assert_eq!(task.run(), run_id);
        assert_eq!(task.inputs().design, task.original_inputs().design);
        assert!(task.inputs().matches_fresh(root.path()));
        assert!(plan.task("TASK-002").is_err());
        assert!(plan.task("../TASK-001").is_err());
        assert_eq!(
            fs::read(root.path().join(crate::planning::STORE)).unwrap(),
            backlog
        );
        assert!(crate::gates::g11(&project).0.passed);
        assert_eq!(server.remaining(), 0);
        assert!(server.failures().is_empty());
    }

    #[tokio::test]
    async fn a_backlog_copy_cannot_replace_the_approved_card() {
        let (root, engine, server, run_id, hash) = proposal().await;
        engine
            .run(Command::ApproveSprint0 { run_id, hash })
            .await
            .unwrap();
        let canonical = root.path().join(crate::sprint0::task_path("TASK-001"));
        fs::create_dir_all(root.path().join("backlog/tasks")).unwrap();
        fs::rename(canonical, root.path().join("backlog/tasks/TASK-001.md")).unwrap();
        assert!(AcceptedPlan::sprint0(&Project::load(root.path()).unwrap()).is_err());
        assert_eq!(server.remaining(), 0);
    }

    #[tokio::test]
    async fn a_resolved_task_cannot_be_used_for_another_project() {
        let (first, engine, _, run_id, hash) = proposal().await;
        engine
            .run(Command::ApproveSprint0 { run_id, hash })
            .await
            .unwrap();
        let (second, other, _, run_id, hash) = proposal().await;
        other
            .run(Command::ApproveSprint0 { run_id, hash })
            .await
            .unwrap();
        let project = Project::load(first.path()).unwrap();
        let foreign = Project::load(second.path()).unwrap();
        let plan = AcceptedPlan::sprint0(&project).unwrap();
        let task = plan.task("TASK-001").unwrap();
        assert!(crate::execution::TaskInputs::capture_for(&project, &task).is_ok());
        assert!(
            crate::execution::TaskInputs::capture_for(&foreign, &task)
                .unwrap_err()
                .to_string()
                .contains("another project")
        );
        let reloaded = Project::load(first.path()).unwrap();
        assert!(
            crate::execution::TaskInputs::capture_for(&reloaded, &task).is_err(),
            "a handle belongs to one loaded snapshot, even at the same root"
        );
    }

    #[tokio::test]
    async fn shared_plan_acceptance_still_rejects_a_task_state_with_another_identity() {
        let clear = |lens: &str| {
            ScriptedCall::new("reviewer", &json!({"lens":lens,"findings":[]}).to_string())
        };
        let (root, engine, server, run_id, hash) = proposal_with_second(vec![
            ScriptedCall::new("test-writer", &json!({"files":[{"path":"tests/add.rs","content":"// R-CON-001: arithmetic addition.\n#[test]\nfn adds_values() { assert_eq!(sample::add(1, 2), 3); }\n"}],"summary":"Check the approved addition contract"}).to_string()),
            clear("spec_conformance"),
            ScriptedCall::new("implementer", &json!({"files":[{"path":"src/lib.rs","content":"pub fn add(a: i32, b: i32) -> i32 { a + b }\n"}],"summary":"Return the arithmetic sum"}).to_string()),
            clear("spec_conformance"),
            clear("edge_cases"),
        ], true).await;
        engine
            .run(Command::ApproveSprint0 { run_id, hash })
            .await
            .unwrap();
        let result = engine
            .run(Command::RunCodeTask {
                task_id: "TASK-001".into(),
            })
            .await
            .unwrap();
        assert!(matches!(result, Outcome::Done), "{result:?}");
        let project = Project::load(root.path()).unwrap();
        let plan = AcceptedPlan::sprint0(&project).unwrap();
        let task = plan.task("TASK-001").unwrap();
        let mut state = crate::code_loop::load(&project, "TASK-001");
        assert!(crate::code_loop::accepted_for(&project, &task, &state));
        state.task = "TASK-002".into();
        assert!(!crate::code_loop::accepted_for(&project, &task, &state));
        fs::write(
            root.path().join(crate::code_loop::state_path("TASK-001")),
            toml::to_string(&state).unwrap(),
        )
        .unwrap();
        let changed = Project::load(root.path()).unwrap();
        assert!(
            !crate::code_loop::accepted(&changed, &crate::code_loop::load(&changed, "TASK-001")),
            "a retained record cannot impersonate another existing approved task"
        );
        assert_eq!(
            crate::code_loop::load(&changed, "TASK-001").phase,
            "invalid_state"
        );
        assert!(!crate::sprint0::view(&changed).tasks[0].accepted);
        assert_eq!(server.remaining(), 0);
        assert!(server.failures().is_empty());
    }

    #[tokio::test]
    async fn resolving_a_plan_cannot_rebase_outside_edits() {
        let (root, engine, server, run_id, hash) = proposal().await;
        engine
            .run(Command::ApproveSprint0 { run_id, hash })
            .await
            .unwrap();
        let path = root.path().join("src/lib.rs");
        let changed = "// outside edit after approval\n";
        fs::write(&path, changed).unwrap();
        assert!(AcceptedPlan::sprint0(&Project::load(root.path()).unwrap()).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), changed);
        assert_eq!(server.remaining(), 0);
    }
}
