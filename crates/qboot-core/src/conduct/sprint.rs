//! Reviewed previews, explicit approval and recoverable plan activation.
use super::*;
use crate::{
    code_loop::CodeFile,
    execution::{
        self, History,
        publication::{self, Authority, Intent},
    },
    sprint0::proposal::{self, Approval, Envelope},
};
use std::collections::{BTreeMap, BTreeSet};

fn eligible(project: &Project) -> Result<(), CoreError> {
    if Layer::ALL
        .iter()
        .any(|&l| project.layer_state(l) != LayerState::Approved)
        || !crate::gates::g11(project).0.passed
    {
        return Err(refused(
            "approve every design layer before proposing or approving a sprint plan",
        ));
    }
    if !project.backlog.stories.iter().any(|s| s.walking_skeleton) {
        return Err(refused("select an approved walking-skeleton story first"));
    }
    Ok(())
}
fn add_destinations(
    root: &std::path::Path,
    metadata: &mut BTreeMap<String, String>,
    files: &[CodeFile],
    sources: &BTreeSet<String>,
) -> Result<(), CoreError> {
    for file in files.iter().filter(|f| !sources.contains(&f.path)) {
        if !metadata.contains_key(&file.path) {
            let existing = crate::fsio::confined::inspect(root, &file.path, 32 * 1024 * 1024)?;
            if existing.is_some()
                && (file.path.contains("/proposals/")
                    || file.path.contains("/approvals/")
                    || file.path.contains("/archives/"))
            {
                return Err(refused("immutable plan record already exists"));
            }
            metadata.insert(
                file.path.clone(),
                existing
                    .as_ref()
                    .map(publication::metadata_token)
                    .unwrap_or_else(|| "absent".into()),
            );
        }
    }
    Ok(())
}

impl Engine {
    pub(crate) async fn propose_sprint0(&self) -> Result<Outcome, CoreError> {
        self.writable()?;
        self.reload();
        let project = self.project().clone();
        eligible(&project)?;
        self.require_no_escalation("sprint0")?;
        self.require_no_escalation(proposal::SCOPE)?;
        let guard = self.begin()?;
        let params = Params {
            values: vec![
                ("layer", "sprint0".into()),
                ("story_id", "sprint0".into()),
                ("project_name", project.name.clone()),
            ],
        };
        let spec = self.spec(&project, Kind::Sprint0, proposal::SCOPE, &params, None)?;
        self.review(spec, guard).await
    }

    pub(super) fn publish_plan_proposal(
        &self,
        project: &Project,
        value: Value,
        mut ledger: Ledger,
        reason: Option<String>,
    ) -> Result<Outcome, CoreError> {
        let _publication = self
            .inner
            .publication
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.writable()?;
        execution::require_current(&ledger, self.root())?;
        if ledger.scope != proposal::SCOPE {
            return Err(refused(
                "legacy planning reviews must be proposed again before plan approval",
            ));
        }
        let initial = Envelope::new(
            project,
            &ledger,
            value.clone(),
            ledger.notes.last().cloned(),
            reason.clone(),
        )?;
        for path in initial.body.files.iter().filter_map(|f| {
            f.path
                .strip_prefix(&format!("{}/", crate::sprint0::TASKS))
                .and_then(|p| p.strip_suffix(".md"))
        }) {
            let path = crate::code_loop::state_path(path);
            if crate::fsio::confined::inspect(self.root(), &path, 32 * 1024 * 1024)?.is_some() {
                return Err(refused("a newly reserved task already has execution state"));
            }
            ledger.metadata_inputs.insert(path, "absent".into());
        }
        let envelope = Envelope::new(
            project,
            &ledger,
            value,
            ledger.notes.last().cloned(),
            reason,
        )?;
        let sources = BTreeSet::new();
        let provisional = proposal::reservation_files(&envelope, &ledger)?;
        let mut metadata = ledger.metadata_inputs.clone();
        add_destinations(self.root(), &mut metadata, &provisional, &sources)?;
        ledger.metadata_inputs = metadata.clone();
        // Destination admission does not alter rendering inputs; persist the full
        // admitted population in the review so recovery can check it independently.
        let files = proposal::reservation_files(&envelope, &ledger)?;
        let before = envelope.body.inputs.clone();
        let intent = Intent::prepare_with(
            self.root(),
            (before.clone(), before),
            &ledger.run_id,
            History::default(),
            files,
            &sources,
            &metadata,
            Authority::Proposal,
        )?;
        self.save_plan_intent(&intent, proposal::SCOPE)?;
        Ok(Outcome::PlanProposed {
            run_id: ledger.run_id,
            hash: envelope.hash,
        })
    }

    pub(crate) fn approve_sprint0(&self, run: &str, hash: &str) -> Result<Outcome, CoreError> {
        self.writable()?;
        let _publication = self
            .inner
            .publication
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let project = Project::load(self.root())?;
        eligible(&project)?;
        let proposal = proposal::current(self.root())?
            .ok_or_else(|| refused("there is no reviewed plan proposal"))?;
        if proposal.body.run_id != run || proposal.hash != hash {
            return Err(refused("approve the exact current plan preview"));
        }
        if crate::fsio::read_project(self.root(), &proposal::approval_path(run), 1024 * 1024)?
            .is_some()
        {
            return Err(refused("this plan proposal is already approved"));
        }
        proposal::approval_ready(&project, &proposal)?;
        if !proposal.body.inputs.matches_fresh(self.root()) {
            return Err(refused(
                "plan preview inputs changed; generate and review a fresh proposal",
            ));
        }
        publication::require_metadata(self.root(), &proposal.body.context_metadata)?;
        let ledger = review::load_ledger(self.root(), run)?;
        let mut metadata = publication::metadata_inputs(&project, run, Some(&ledger))?;
        let ids_mode = ledger
            .metadata_inputs
            .get(crate::project::IDS)
            .and_then(|t| t.rsplit_once(':'))
            .map(|(_, m)| m)
            .ok_or_else(|| refused("proposal allocator witness is missing"))?;
        let reserved = format!(
            "{}:{ids_mode}",
            crate::hash::sha256_hex(proposal.body.reserved_ids.write().as_bytes())
        );
        if metadata.get(crate::project::IDS) != Some(&reserved) {
            return Err(refused(
                "identifier reservations changed; generate a fresh proposal",
            ));
        }
        for path in [proposal::path(run), proposal::KEY.into()] {
            let inspected = crate::fsio::confined::inspect(self.root(), &path, 16 * 1024 * 1024)?
                .ok_or_else(|| refused("proposal record is missing"))?;
            metadata.insert(path, publication::metadata_token(&inspected));
        }
        let base_state = crate::fsio::read_project_text(self.root(), crate::project::STATE)?
            .ok_or_else(|| refused("project state is missing"))?;
        if metadata
            .get(crate::project::STATE)
            .and_then(|t| t.split(':').next())
            != Some(crate::hash::sha256_hex(base_state.as_bytes()).as_str())
        {
            return Err(refused("project state changed while preparing approval"));
        }
        let archive = proposal::archive(&project, &proposal)?;
        let archive_text =
            serde_json::to_string_pretty(&archive).map_err(|e| refused(e.to_string()))?;
        let mut receipt = Approval {
            version: 1,
            run_id: run.into(),
            proposal_hash: hash.into(),
            approved_at: now_rfc3339(),
            archive_hash: crate::hash::sha256_hex(archive_text.as_bytes()),
            outputs: BTreeMap::new(),
            context_metadata: BTreeMap::new(),
        };
        for file in &proposal.body.files {
            let mode = proposal
                .body
                .inputs
                .files
                .get(&file.path)
                .and_then(|t| t.rsplit_once(':'))
                .map_or("0", |(_, m)| m);
            receipt.outputs.insert(
                file.path.clone(),
                format!(
                    "{}:{mode}",
                    crate::hash::sha256_hex(file.content.as_bytes())
                ),
            );
        }
        let sources = proposal.body.files.iter().map(|f| f.path.clone()).collect();
        let provisional = proposal::activation_files(&proposal, &receipt, &base_state, &archive)?;
        add_destinations(self.root(), &mut metadata, &provisional, &sources)?;
        receipt.context_metadata = metadata.clone();
        let files = proposal::activation_files(&proposal, &receipt, &base_state, &archive)?;
        let before = proposal.body.inputs.clone();
        let mut after = before.clone();
        after.files.extend(receipt.outputs);
        let intent = Intent::prepare_with(
            self.root(),
            (before, after),
            run,
            History::default(),
            files,
            &sources,
            &metadata,
            Authority::Activation { state: base_state },
        )?;
        self.save_plan_intent(&intent, "sprint0-approval")?;
        Ok(Outcome::Done)
    }

    fn save_plan_intent(&self, intent: &Intent, scope: &str) -> Result<(), CoreError> {
        for (path, content) in intent.outputs() {
            self.inner
                .tags
                .record(&self.root().join(path), content.as_bytes());
        }
        let result = intent.apply(self.root(), |point| {
            self.publication_checkpoint(scope, point)
        });
        self.publication_changed(intent);
        if result.is_err() {
            self.emit(Event::Notice { level: NoticeLevel::Warning, text: "Saving the plan was interrupted. Reopen the project to recover; outside edits are preserved.".into() });
        }
        result
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::engine::Command;
    use qboot_model::{Capabilities, ModelConfig, SchemaStore, ServerProfile};
    use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
    use serde_json::json;
    use std::fs;

    async fn setup() -> (tempfile::TempDir, Engine, MockServer) {
        let dir = tempfile::tempdir().unwrap();
        qboot_testkit::sprint0::write_project(dir.path()).unwrap();
        let cards = json!({"tasks":[{"key":"tmp:1","title":"Connect addition","story":"sprint0","files":["src/lib.rs","new:tests/add.rs"],"contract":{"language":"rust","code":"pub fn add(a: i32, b: i32) -> i32;"},"behaviour":[{"text":"Expose addition","traces":["R-CON-001"]}],"tests":[{"name":"adds_values","covers":["R-CON-001"]}],"edge_cases":[],"depends_on":[],"est_lines":30,"context_files":["CONVENTIONS.md"]}]});
        let server = MockServer::start(Scenario::new(vec![
            ScriptedCall::new("task-carder", &cards.to_string()),
            ScriptedCall::new(
                "reviewer",
                &json!({"lens":"completeness","findings":[]}).to_string(),
            ),
        ]))
        .await
        .unwrap();
        let engine = Engine::open(dir.path(), false).unwrap();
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
        (dir, engine, server)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn sprint_proposal_admission_refuses_a_real_legacy_review_with_wide_task_ids() {
        let (dir, engine, server) = setup().await;
        let mut ids = engine.project().ids.clone();
        ids.high_water.insert("TASK".into(), 999);
        engine
            .write(crate::project::IDS, ids.write().as_bytes())
            .unwrap();
        engine.reload();
        let project = engine.project().clone();
        let params = Params {
            values: vec![
                ("layer", "sprint0".into()),
                ("story_id", "sprint0".into()),
                ("project_name", project.name.clone()),
            ],
        };
        let mut spec = engine
            .spec(&project, Kind::Sprint0, proposal::SCOPE, &params, None)
            .unwrap();
        // Exercise the actual old review protocol, which checked u32 overflow
        // but not the three-digit namespace. The calls and review are genuine;
        // no accepted ledger or model response is manufactured by the test.
        spec.precheck = Box::new(|value| {
            crate::sprint0::check(&project, value)
                .into_iter()
                .filter(|issue| issue.code != "sprint0.ids")
                .collect()
        });
        let (sink, pump) = engine.sink((
            spec.budget,
            spec.repair_budget,
            spec.critique.as_ref().map_or(0, |c| c.budget),
        ));
        let client = engine.client().unwrap();
        let result = review::run(&client, spec, &sink, CancellationToken::new(), &|_| {})
            .await
            .unwrap();
        drop(sink);
        pump.await.unwrap();
        let End::Accepted { value, ledger } = result else {
            panic!("the historical review must genuinely pass")
        };
        assert_eq!(ledger.plan_ids.as_ref(), Some(&ids));
        assert_eq!(ledger.attempts.len(), 1);
        assert!(ledger.attempts[0].passed);
        assert_eq!(server.requests().len(), 2);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
        let before = fs::read(dir.path().join(crate::project::IDS)).unwrap();
        let result = Envelope::new(&project, &ledger, value, None, None);
        if let Ok(envelope) = &result
            && let Ok(path) = std::env::var("QBOOT_CAPTURE_LEGACY_SPRINT_REVIEW")
        {
            use std::io::Write;
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .unwrap();
            file.write_all(&serde_json::to_vec_pretty(&(envelope, &ledger)).unwrap())
                .unwrap();
        }
        assert!(
            result.is_err(),
            "a genuine old accepted review cannot authorize TASK-1000: {result:?}"
        );
        assert_eq!(
            fs::read(dir.path().join(crate::project::IDS)).unwrap(),
            before
        );
        assert!(!publication::pending(dir.path()));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn sprint_planning_keeps_its_last_valid_task_id_and_stops_at_exhaustion() {
        for mark in [998, 999] {
            let (dir, engine, server) = setup().await;
            let mut ids = engine.project().ids.clone();
            ids.high_water.insert("TASK".into(), mark);
            engine
                .write(crate::project::IDS, ids.write().as_bytes())
                .unwrap();
            engine.reload();
            let outcome = engine.run(Command::PlanSprint0).await.unwrap();
            if mark == 998 {
                let Outcome::PlanProposed { run_id, hash } = outcome else {
                    panic!("{outcome:?}")
                };
                assert_eq!(engine.project().ids.high_water["TASK"], 999);
                engine
                    .run(Command::ApproveSprint0 { run_id, hash })
                    .await
                    .unwrap();
                assert!(
                    dir.path()
                        .join(crate::sprint0::task_path("TASK-999"))
                        .exists()
                );
                assert_eq!(server.requests().len(), 2);
            } else {
                let Outcome::Escalated { run_id, .. } = outcome else {
                    panic!("{outcome:?}")
                };
                let ledger = review::load_ledger(dir.path(), &run_id).unwrap();
                assert_eq!(ledger.stop, Some(review::StopReason::IdCapacity));
                assert_eq!(ledger.attempts.len(), 1);
                assert_eq!(engine.project().ids, ids);
                assert_eq!(server.requests().len(), 1);
                assert_eq!(server.remaining(), 1);
            }
            assert!(
                !dir.path()
                    .join(crate::sprint0::task_path("TASK-1000"))
                    .exists()
            );
            assert!(!publication::pending(dir.path()));
            assert!(server.failures().is_empty(), "{:?}", server.failures());
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_retained_real_wide_id_sprint_proposal_cannot_be_loaded_or_approved() {
        let bytes = include_bytes!(
            "../../../../handover/work-in-progress/id-allocation-guard-continuation/legacy-sprint-wide-id-review.json"
        );
        let (envelope, ledger): (Envelope, Ledger) = serde_json::from_slice(bytes).unwrap();
        assert_eq!(envelope.body.original_ids.high_water["TASK"], 999);
        assert_eq!(envelope.body.reserved_ids.high_water["TASK"], 1000);
        assert_eq!(ledger.status, ReviewStatus::Accepted);
        assert!(ledger.attempts[0].passed);
        let (dir, engine, server) = setup().await;
        // Restore the actual historical reservation, not a fabricated approval.
        let files = proposal::reservation_files(&envelope, &ledger).unwrap();
        for file in &files {
            let path = dir.path().join(&file.path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, &file.content).unwrap();
        }
        let before: Vec<_> = files
            .iter()
            .map(|file| fs::read(dir.path().join(&file.path)).unwrap())
            .collect();
        assert!(
            proposal::load(dir.path(), &ledger.run_id).is_err(),
            "a retained, genuine old review still must obey the supported task namespace"
        );
        let result = engine
            .run(Command::ApproveSprint0 {
                run_id: ledger.run_id,
                hash: envelope.hash,
            })
            .await;
        assert!(
            matches!(result, Err(ref error) if error.to_string().contains("ID")),
            "{result:?}"
        );
        for (file, bytes) in files.iter().zip(before) {
            assert_eq!(fs::read(dir.path().join(&file.path)).unwrap(), bytes);
        }
        assert!(
            !dir.path()
                .join(crate::sprint0::task_path("TASK-1000"))
                .exists()
        );
        assert!(!publication::pending(dir.path()));
        assert!(server.requests().is_empty());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn plan_reservation_and_activation_recover_at_every_write_without_model_calls() {
        for activation in [false, true] {
            for point in 0..=if activation { 7 } else { 8 } {
                let (dir, engine, server) = setup().await;
                let outcome = if activation {
                    let Outcome::PlanProposed { run_id, hash } =
                        engine.run(Command::PlanSprint0).await.unwrap()
                    else {
                        panic!("proposal missing")
                    };
                    *engine.inner.publication_fault.lock().unwrap() =
                        Some(("sprint0-approval".into(), point));
                    engine.run(Command::ApproveSprint0 { run_id, hash }).await
                } else {
                    *engine.inner.publication_fault.lock().unwrap() =
                        Some((proposal::SCOPE.into(), point));
                    engine.run(Command::PlanSprint0).await
                };
                assert!(
                    outcome
                        .unwrap_err()
                        .to_string()
                        .contains("simulated interruption"),
                    "activation={activation}, boundary={point}"
                );
                let intent = fs::read(dir.path().join(publication::INTENT)).unwrap();
                let readonly = Engine::open(dir.path(), true).unwrap();
                assert!(!readonly.snapshot().sprint0_ready);
                assert_eq!(
                    fs::read(dir.path().join(publication::INTENT)).unwrap(),
                    intent
                );
                drop(readonly);
                drop(engine);
                let recovered = Engine::open(dir.path(), false).unwrap();
                assert!(!publication::pending(dir.path()));
                let preview = proposal::current(dir.path()).unwrap().unwrap();
                assert_eq!(
                    Project::load(dir.path())
                        .unwrap()
                        .ids
                        .high_water
                        .get("TASK"),
                    Some(&1)
                );
                assert_eq!(dir.path().join(crate::sprint0::PLAN).exists(), activation);
                if activation {
                    assert!(
                        crate::sprint0::review_gate(&Project::load(dir.path()).unwrap(), false)
                            .passed
                    );
                    proposal::approval(dir.path(), &preview).unwrap();
                } else {
                    assert!(
                        proposal::approval_ready(&Project::load(dir.path()).unwrap(), &preview)
                            .is_ok()
                    );
                }
                let paths = [
                    crate::project::IDS.to_string(),
                    crate::project::STATE.to_string(),
                    proposal::path(&preview.body.run_id),
                    review::ledger_path(&preview.body.run_id),
                ];
                let bytes: Vec<_> = paths
                    .iter()
                    .map(|p| fs::read(dir.path().join(p)).unwrap())
                    .collect();
                drop(recovered);
                let _again = Engine::open(dir.path(), false).unwrap();
                for (path, before) in paths.iter().zip(bytes) {
                    assert_eq!(fs::read(dir.path().join(path)).unwrap(), before);
                }
                assert!(!dir.path().join("tests/add.rs").exists());
                assert_eq!(server.requests().len(), 2);
                assert!(server.failures().is_empty());
            }
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn pending_plan_recovery_preserves_unexpected_metadata_and_source_edits() {
        for activation in [false, true] {
            let (dir, engine, server) = setup().await;
            let scope = if activation {
                "sprint0-approval"
            } else {
                proposal::SCOPE
            };
            if activation {
                let Outcome::PlanProposed { run_id, hash } =
                    engine.run(Command::PlanSprint0).await.unwrap()
                else {
                    panic!("missing")
                };
                *engine.inner.publication_fault.lock().unwrap() = Some((scope.into(), 1));
                assert!(
                    engine
                        .run(Command::ApproveSprint0 { run_id, hash })
                        .await
                        .is_err()
                );
            } else {
                *engine.inner.publication_fault.lock().unwrap() = Some((scope.into(), 1));
                assert!(engine.run(Command::PlanSprint0).await.is_err());
            }
            let path = dir.path().join(if activation {
                "src/lib.rs"
            } else {
                crate::project::IDS
            });
            let before = fs::read(&path).unwrap();
            fs::write(&path, b"outside edit\n").unwrap();
            let intent = fs::read(dir.path().join(publication::INTENT)).unwrap();
            drop(engine);
            assert!(Engine::open(dir.path(), false).is_err());
            assert_eq!(fs::read(&path).unwrap(), b"outside edit\n");
            assert_eq!(
                fs::read(dir.path().join(publication::INTENT)).unwrap(),
                intent
            );
            fs::write(path, before).unwrap();
            let _recovered = Engine::open(dir.path(), false).unwrap();
            assert!(!publication::pending(dir.path()));
            assert_eq!(server.requests().len(), 2);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod retired_tests {
    use super::*;
    use crate::engine::Command;
    use qboot_model::{Capabilities, ModelConfig, SchemaStore, ServerProfile};
    use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
    use serde_json::json;
    use std::{fs, path::Path};
    fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
        fn visit(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
            for item in fs::read_dir(dir).unwrap() {
                let path = item.unwrap().path();
                if path.is_dir() {
                    visit(root, &path, out);
                } else {
                    out.insert(
                        path.strip_prefix(root)
                            .unwrap()
                            .to_string_lossy()
                            .to_string(),
                        fs::read(path).unwrap(),
                    );
                }
            }
        }
        let mut out = BTreeMap::new();
        visit(root, root, &mut out);
        out
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn retired_code_and_audit_resumes_refuse_before_calls_or_writes() {
        let dir = tempfile::tempdir().unwrap();
        qboot_testkit::sprint0::write_project(dir.path()).unwrap();
        let cards = json!({"tasks":[{"key":"tmp:1","title":"Connect addition","story":"sprint0","files":["src/lib.rs","new:tests/add.rs"],"contract":{"language":"rust","code":"pub fn add(a: i32, b: i32) -> i32;"},"behaviour":[{"text":"Expose addition","traces":["R-CON-001"]}],"tests":[{"name":"adds_values","covers":["R-CON-001"]}],"edge_cases":[],"depends_on":[],"est_lines":30,"context_files":["CONVENTIONS.md"]}]});
        let mut calls = Vec::new();
        for _ in 0..2 {
            calls.push(ScriptedCall::new("task-carder", &cards.to_string()));
            calls.push(ScriptedCall::new(
                "reviewer",
                &json!({"lens":"completeness","findings":[]}).to_string(),
            ));
        }
        let server = MockServer::start(Scenario::new(calls)).await.unwrap();
        let engine = Engine::open(dir.path(), false).unwrap();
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
        for _ in 0..2 {
            let Outcome::PlanProposed { run_id, hash } =
                engine.run(Command::ProposeSprint0).await.unwrap()
            else {
                panic!("proposal missing")
            };
            engine
                .run(Command::ApproveSprint0 { run_id, hash })
                .await
                .unwrap();
        }
        assert!(
            dir.path()
                .join(crate::sprint0::task_path("TASK-001"))
                .exists()
        );
        let before = files(dir.path());
        let proposal = proposal::current(dir.path()).unwrap().unwrap();
        let mut ledger = review::load_ledger(dir.path(), &proposal.body.run_id).unwrap();
        ledger.scope = "code:TASK-001:implementation".into();
        ledger.kind = "code_change".into();
        assert!(
            engine
                .resume_code(ledger.clone(), None, None)
                .await
                .unwrap_err()
                .to_string()
                .contains("active Sprint 0 plan")
        );
        ledger.scope = "code:TASK-001:audit".into();
        ledger.kind = "test_dispute".into();
        assert!(
            engine
                .resume_test_audit(ledger, None, None)
                .await
                .unwrap_err()
                .to_string()
                .contains("active Sprint 0 plan")
        );
        assert_eq!(files(dir.path()), before);
        assert_eq!(server.requests().len(), 4);
        assert!(server.failures().is_empty());
    }
}
