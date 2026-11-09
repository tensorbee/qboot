//! Project publication owns final metadata payloads as well as reviewed source.
//! All payloads and timestamps freeze before the durable intent is installed.
use super::*;
use crate::{
    code_loop::{Change, CodeFile, TaskState},
    execution::{self, History, TaskInputs, publication::Intent},
};
use std::collections::BTreeSet;

fn file(path: String, content: String) -> CodeFile {
    CodeFile { path, content }
}

impl Engine {
    pub(super) fn publish_code(
        &self,
        state: &mut TaskState,
        value: &Value,
        mut ledger: Ledger,
        tests: bool,
    ) -> Result<(), CoreError> {
        if review::awaiting_operator_decision(&ledger) {
            return Err(refused(
                "an unresolved operator decision cannot publish code or freeze tests",
            ));
        }
        let _publication = self
            .inner
            .publication
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.writable()?;
        execution::require_current(&ledger, self.root())?;
        let mut metadata = ledger.metadata_inputs.clone();
        let mut project = Project::load(self.root())?;
        let state_file = self
            .publication_metadata(crate::project::STATE, &metadata)?
            .ok_or_else(|| refused("project state is missing"))?;
        project.state = crate::state::StateFile::parse(
            crate::project::STATE,
            std::str::from_utf8(&state_file.bytes).map_err(|e| refused(e.to_string()))?,
        )?;
        let report = review::report_path(&ledger);
        if !metadata.contains_key(&report) {
            metadata.insert(
                report.clone(),
                crate::fsio::confined::inspect(self.root(), &report, 32 * 1024 * 1024)?
                    .as_ref()
                    .map(execution::publication::metadata_token)
                    .unwrap_or_else(|| "absent".into()),
            );
        }
        let before = ledger
            .frozen_inputs
            .clone()
            .ok_or_else(|| refused("review has no input witness"))?;
        let change: Change =
            serde_json::from_value(value.clone()).map_err(|e| refused(e.to_string()))?;
        let resolved = crate::code_loop::exact::resolve(
            &project,
            &crate::sprint0::task(&project, &state.task)
                .ok_or_else(|| refused("publication task is missing"))?,
            &change,
        )
        .map_err(refused)?;
        let mut after = before.clone();
        let mut final_task = state.clone();
        for output in &resolved {
            let hash = crate::hash::sha256_hex(output.content.as_bytes());
            let mode = before
                .files
                .get(&output.path)
                .and_then(|token| token.rsplit_once(':'))
                .map_or("0", |(_, mode)| mode);
            after
                .files
                .insert(output.path.clone(), format!("{hash}:{mode}"));
            if tests {
                final_task.frozen_hashes.insert(output.path.clone(), hash);
            } else {
                final_task.accepted_hashes.insert(output.path.clone(), hash);
            }
        }
        if tests {
            final_task.red_first = true;
            final_task.rewrite_test = None;
            final_task.test_run = Some(ledger.run_id.clone());
            final_task.phase = "tests_frozen".into();
            ledger.frozen_hashes = final_task.frozen_hashes.clone();
            ledger.frozen_outputs = final_task
                .frozen_hashes
                .keys()
                .filter_map(|path| {
                    after
                        .files
                        .get(path)
                        .map(|token| (path.clone(), token.clone()))
                })
                .collect();
        } else {
            final_task.phase = "accepted".into();
            final_task.code_run = Some(ledger.run_id.clone());
            final_task.accepted_inputs = Some(TaskInputs {
                design: after.design.clone(),
                files: after.files.clone(),
            });
            ledger.frozen_outputs = resolved
                .iter()
                .filter_map(|output| {
                    after
                        .files
                        .get(&output.path)
                        .map(|token| (output.path.clone(), token.clone()))
                })
                .collect();
        }
        let plan_run = project
            .state
            .review
            .get(crate::sprint0::PLAN)
            .ok_or_else(|| refused("plan has no accepted review"))?
            .run_id
            .clone();
        let previous = match self.publication_metadata(execution::HISTORY, &metadata)? {
            Some(file) => {
                serde_json::from_slice(&file.bytes).map_err(|e| refused(e.to_string()))?
            }
            None => History {
                plan_run,
                runs: Vec::new(),
                archive_hash: None,
            },
        };
        let history = execution::planned_history_from(&project, &ledger, Some(&previous))?;
        let mut final_state = project.state.clone();
        final_state.review.insert(
            ledger.artifact.clone(),
            ReviewRecord {
                status: ledger.status,
                run_id: ledger.run_id.clone(),
                at: ledger.finished_at.clone().unwrap_or_else(now_rfc3339),
                reason: None,
            },
        );
        final_state.refresh_phase();
        let sources: BTreeSet<_> = resolved.iter().map(|f| f.path.clone()).collect();
        let mut files = resolved;
        files.push(file(
            review::ledger_path(&ledger.run_id),
            toml::to_string(&ledger).map_err(|e| refused(e.to_string()))?,
        ));
        files.push(file(
            review::pending_path(&ledger.run_id),
            serde_json::to_string_pretty(value).map_err(|e| refused(e.to_string()))? + "\n",
        ));
        files.push(file(
            review::report_path(&ledger),
            review::report_markdown(&ledger),
        ));
        for id in crate::sprint0::task_ids(&project) {
            if id == state.task {
                continue;
            }
            let path = crate::code_loop::state_path(&id);
            let Some(record) = self.publication_metadata(&path, &metadata)? else {
                continue;
            };
            let mut other: TaskState = toml::from_str(
                std::str::from_utf8(&record.bytes).map_err(|e| refused(e.to_string()))?,
            )
            .map_err(|e| refused(e.to_string()))?;
            if other.phase == "accepted"
                && let Some(witness) = &mut other.accepted_inputs
                && witness.design == before.design
                && witness.files == before.files
            {
                witness.files = after.files.clone();
                files.push(file(
                    crate::code_loop::state_path(&id),
                    toml::to_string(&other).map_err(|e| refused(e.to_string()))?,
                ));
            }
        }
        files.push(file(
            crate::code_loop::state_path(&state.task),
            toml::to_string(&final_task).map_err(|e| refused(e.to_string()))?,
        ));
        files.push(file(crate::project::STATE.into(), final_state.write()));
        let history = serde_json::to_string_pretty(&history).map_err(|e| refused(e.to_string()))?;
        if history.len() > 1024 * 1024 {
            return Err(refused("execution history exceeds its reader budget"));
        }
        files.push(file(execution::HISTORY.into(), history));
        let intent = Intent::prepare(
            self.root(),
            (before, after),
            &ledger.run_id,
            previous,
            files,
            &sources,
            &metadata,
        )?;
        for (path, content) in intent.outputs() {
            self.inner
                .tags
                .record(&self.root().join(path), content.as_bytes());
        }
        if let Err(error) = intent.apply(self.root(), |point| {
            self.publication_checkpoint(&ledger.scope, point)
        }) {
            self.publication_changed(&intent);
            self.emit(Event::Notice { level: NoticeLevel::Warning, text: "Saving the reviewed task was interrupted. Reload or reopen the project to recover; outside edits will be preserved.".into() });
            return Err(error);
        }
        self.publication_changed(&intent);
        *state = final_task;
        Ok(())
    }

    pub(super) fn publication_changed(&self, intent: &Intent) {
        if let Ok(project) = Project::load(self.root()) {
            *self
                .inner
                .project
                .write()
                .unwrap_or_else(|e| e.into_inner()) = project;
        }
        self.bump();
        for (path, content) in intent.outputs() {
            if crate::fsio::read_project(self.root(), path, 32 * 1024 * 1024)
                .is_ok_and(|bytes| bytes.as_deref() == Some(content.as_bytes()))
            {
                self.emit(Event::FileChanged {
                    path: path.into(),
                    origin: crate::engine::ChangeOrigin::Qboot,
                });
            }
        }
    }

    fn publication_metadata(
        &self,
        path: &str,
        expected: &std::collections::BTreeMap<String, String>,
    ) -> Result<Option<crate::fsio::confined::Inspected>, CoreError> {
        let file = crate::fsio::confined::inspect(self.root(), path, 32 * 1024 * 1024)?;
        let token = file
            .as_ref()
            .map(execution::publication::metadata_token)
            .unwrap_or_else(|| "absent".into());
        if expected.get(path) != Some(&token) {
            return Err(refused(format!(
                "workflow metadata {path} changed before publication"
            )));
        }
        Ok(file)
    }

    pub(super) fn selected_publication_changed(
        &self,
        intent: &execution::publication::selected::Intent,
    ) {
        if let Ok(project) = Project::load(self.root()) {
            *self
                .inner
                .project
                .write()
                .unwrap_or_else(|e| e.into_inner()) = project;
        }
        self.bump();
        for (path, content) in intent.outputs() {
            if crate::fsio::read_project(self.root(), path, 16 * 1024 * 1024)
                .is_ok_and(|bytes| bytes.as_deref() == Some(content.as_bytes()))
            {
                self.emit(Event::FileChanged {
                    path: path.into(),
                    origin: crate::engine::ChangeOrigin::Qboot,
                });
            }
        }
    }
    pub(crate) fn recover_publication(&self) -> Result<bool, CoreError> {
        if self.read_only() {
            return Ok(false);
        }
        let _publication = self
            .inner
            .publication
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(intent) = execution::publication::round::Intent::load(self.root())? {
            let outputs: Vec<_> = intent.outputs().collect();
            let result = intent.apply(self.root(), |point| {
                if point > 0 && point <= outputs.len() {
                    let (path, content) = outputs[point - 1];
                    self.inner
                        .tags
                        .record(&self.root().join(path), content.as_bytes());
                }
                Ok(())
            });
            self.question_publication_changed(&intent);
            result?;
            self.emit(Event::Notice {level:NoticeLevel::Good,text:"Finished saving the previously reviewed interview. No model calls were repeated.".into()});
            return Ok(true);
        }
        if let Some(intent) = execution::publication::selected::Intent::load(self.root())? {
            let outputs: Vec<_> = intent.outputs().collect();
            let result = intent.apply(self.root(), |point| {
                if point > 0 && point <= outputs.len() {
                    let (path, content) = outputs[point - 1];
                    self.inner
                        .tags
                        .record(&self.root().join(path), content.as_bytes());
                }
                Ok(())
            });
            self.selected_publication_changed(&intent);
            result?;
            self.emit(Event::Notice {
                level: NoticeLevel::Good,
                text: "Finished saving the selected review question. No model calls were repeated."
                    .into(),
            });
            return Ok(true);
        }
        let Some(intent) = Intent::load(self.root())? else {
            return Ok(false);
        };
        for (path, content) in intent.outputs() {
            self.inner
                .tags
                .record(&self.root().join(path), content.as_bytes());
        }
        if let Err(error) = intent.apply(self.root(), |_| Ok(())) {
            self.publication_changed(&intent);
            return Err(error);
        }
        self.publication_changed(&intent);
        self.emit(Event::Notice {
            level: NoticeLevel::Good,
            text: "Finished saving the previously reviewed task. No model calls were repeated."
                .into(),
        });
        Ok(true)
    }

    pub(super) fn publication_checkpoint(
        &self,
        scope: &str,
        point: usize,
    ) -> Result<(), CoreError> {
        #[cfg(test)]
        {
            let mut fault = self
                .inner
                .publication_fault
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if fault
                .as_ref()
                .is_some_and(|(expected, at)| expected == scope && *at == point)
            {
                fault.take();
                return Err(refused("simulated interruption of reviewed publication"));
            }
        }
        let _ = (scope, point);
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{code_loop, engine::Command};
    use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
    use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
    use serde_json::json;
    use std::fs;

    async fn interrupted(point: usize) -> (tempfile::TempDir, Engine, MockServer) {
        interrupted_with_pending_task(point, false).await
    }

    async fn interrupted_with_pending_task(
        point: usize,
        other_task: bool,
    ) -> (tempfile::TempDir, Engine, MockServer) {
        interrupted_mode(point, other_task, false).await
    }

    async fn interrupted_mode(
        point: usize,
        other_task: bool,
        exact: bool,
    ) -> (tempfile::TempDir, Engine, MockServer) {
        let dir = tempfile::tempdir().unwrap();
        qboot_testkit::sprint0::write_project(dir.path()).unwrap();
        let config = dir.path().join("qboot.toml");
        fs::write(
            &config,
            format!(
                "{}\n[planning]\nrun_code_loop=false\n",
                fs::read_to_string(&config).unwrap()
            ),
        )
        .unwrap();
        let call = |role, value: Value| ScriptedCall::new(role, &value.to_string());
        let clear = |lens| call("reviewer", json!({"lens":lens,"findings":[]}));
        let mut cards = json!({"tasks":[{"key":"tmp:1","title":"Connect addition","story":"sprint0","files":["src/lib.rs","new:src/addition.txt","new:tests/add.rs"],"contract":{"language":"rust","code":"pub fn add(a: i32, b: i32) -> i32;"},"behaviour":[{"text":"Expose the approved addition function","traces":["R-CON-001"]}],"tests":[{"name":"adds_values","covers":["R-CON-001"]}],"edge_cases":[],"depends_on":[],"est_lines":30,"context_files":["CONVENTIONS.md"]}]});
        let source = if exact {
            let source = format!(
                "{}pub fn add(a: i32, b: i32) -> i32 {{ a - b }}\n",
                "// Preserve unrelated bytes.\r\n".repeat(2500)
            );
            fs::write(dir.path().join("src/lib.rs"), &source).unwrap();
            cards["tasks"][0]["edit_scope"] = json!({"version":1,"files":[{"path":"src/lib.rs","source_sha256":crate::hash::sha256_hex(source.as_bytes()),"spans":[{"start":source.find("pub fn").unwrap(),"text":"pub fn add(a: i32, b: i32) -> i32 { a - b }\n"}]}]});
            Some(source)
        } else {
            None
        };
        let implementation = if let Some(source) = source {
            json!({"edits":[{"path":"src/lib.rs","source_sha256":crate::hash::sha256_hex(source.as_bytes()),"replacements":[{"old":"a - b","new":"a + b"}]}],"files":[{"path":"src/addition.txt","content":"addition source\n"}]})
        } else {
            json!({"files":[{"path":"src/lib.rs","content":"pub fn add(a: i32, b: i32) -> i32 { let _ = include_str!(\"addition.txt\"); a + b }\n"},{"path":"src/addition.txt","content":"addition source\n"}]})
        };
        if other_task {
            cards["tasks"].as_array_mut().unwrap().push(json!({"key":"tmp:2","title":"Check the second addition adapter","story":"sprint0","files":["new:src/second.rs","new:tests/second.rs"],"contract":{"language":"rust","code":"pub fn add(a: i32, b: i32) -> i32;"},"behaviour":[{"text":"Expose addition through another adapter","traces":["R-CON-001"]}],"tests":[{"name":"second_adds_values","covers":["R-CON-001"]}],"edge_cases":[],"depends_on":[],"est_lines":30,"context_files":["CONVENTIONS.md"]}));
        }
        let server = MockServer::start(Scenario::new(vec![
            call("task-carder", cards),
            clear("completeness"),
            call("test-writer", json!({"files":[{"path":"tests/add.rs","content":"// R-CON-001: return the arithmetic sum.\n#[test] fn adds_values() { assert_eq!(sample::add(1, 2), 3); }\n"}]})),
            clear("spec_conformance"),
            call("implementer", implementation),
            clear("spec_conformance"), clear("edge_cases"),
        ])).await.unwrap();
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
        let planned = engine.run(Command::PlanSprint0).await.unwrap();
        let Outcome::PlanProposed { run_id, hash } = planned else {
            let ledger = match &planned {
                Outcome::Escalated { run_id, .. } => {
                    Some(review::load_ledger(dir.path(), run_id).unwrap())
                }
                _ => None,
            };
            panic!(
                "proposal missing: {planned:?}; {ledger:?}; {:?}",
                server.failures()
            )
        };
        engine
            .run(Command::ApproveSprint0 { run_id, hash })
            .await
            .unwrap();
        assert!(matches!(
            engine.run(Command::PlanSprint0).await.unwrap(),
            Outcome::Checked { .. }
        ));
        *engine.inner.publication_fault.lock().unwrap() =
            Some(("code:TASK-001:implementation".into(), point));
        let result = engine
            .run(Command::RunCodeTask {
                task_id: "TASK-001".into(),
            })
            .await;
        let error = match result {
            Err(error) => error,
            Ok(Outcome::Escalated { run_id, .. }) => panic!(
                "unexpected review escalation: {:?}; model failures: {:?}",
                review::load_ledger(dir.path(), &run_id).unwrap(),
                server.failures()
            ),
            Ok(result) => panic!("unexpected outcome: {result:?}"),
        };
        assert!(
            error.to_string().contains("simulated interruption"),
            "{error}"
        );
        assert!(execution::publication::pending(dir.path()));
        assert!(server.failures().is_empty(), "{:?}", server.failures());
        assert_eq!(server.remaining(), 0);
        (dir, engine, server)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn surface_inspection_in_a_writable_window_does_not_recover_a_pending_save() {
        let (dir, engine, server) = interrupted(1).await;
        engine.set_model(None);
        let intent_path = dir.path().join(execution::publication::INTENT);
        let intent = fs::read(&intent_path).unwrap();
        let state = fs::read(dir.path().join(crate::project::STATE)).unwrap();
        let ids = fs::read(dir.path().join(crate::project::IDS)).unwrap();
        let history = fs::read(dir.path().join(execution::HISTORY)).ok();
        assert!(!dir.path().join("src/addition.txt").exists());
        let result = engine
            .run(Command::PrepareFeatureAssuranceSurface {
                story: "STORY-001".into(),
                design_run_id: "missing".into(),
                design_hash: "0".repeat(64),
                tasks_run_id: "missing".into(),
                tasks_hash: "0".repeat(64),
                classifications_run_id: "missing".into(),
                classifications_hash: "0".repeat(64),
                task_key: "tmp:001".into(),
                path: "src/lib.rs".into(),
                token_budget: 6000,
            })
            .await;
        assert!(
            result.is_err(),
            "Missing retained parents cannot become usable inputs."
        );
        assert!(
            execution::publication::pending(dir.path()),
            "Inspection must not run writable command recovery."
        );
        assert_eq!(fs::read(intent_path).unwrap(), intent);
        assert_eq!(
            fs::read(dir.path().join(crate::project::STATE)).unwrap(),
            state
        );
        assert_eq!(fs::read(dir.path().join(crate::project::IDS)).unwrap(), ids);
        assert_eq!(fs::read(dir.path().join(execution::HISTORY)).ok(), history);
        assert!(!dir.path().join("src/addition.txt").exists());
        assert_eq!(server.requests().len(), 7);
        assert!(server.failures().is_empty());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn reopening_recovers_every_publication_boundary_without_repeating_model_calls() {
        // Intent, both source renames, ledger/artifact/report, task/project state,
        // history and the last point before intent removal.
        for point in 0..=9 {
            let (dir, engine, server) = interrupted(point).await;
            let intent = fs::read(dir.path().join(execution::publication::INTENT)).unwrap();
            let readonly = Engine::open(dir.path(), true).unwrap();
            assert!(!readonly.snapshot().sprint0_ready);
            assert_eq!(
                fs::read(dir.path().join(execution::publication::INTENT)).unwrap(),
                intent
            );
            drop(readonly);
            drop(engine);
            let recovered = Engine::open(dir.path(), false).unwrap();
            let project = Project::load(dir.path()).unwrap();
            assert!(
                code_loop::accepted(&project, &code_loop::load(&project, "TASK-001")),
                "boundary {point}"
            );
            assert!(!execution::publication::pending(dir.path()));
            assert!(
                fs::read_to_string(dir.path().join("src/addition.txt"))
                    .unwrap()
                    .contains("addition source")
            );
            let metadata: Vec<_> = [
                execution::HISTORY,
                crate::project::STATE,
                ".qboot/code/TASK-001.toml",
            ]
            .iter()
            .map(|path| (path, fs::read(dir.path().join(path)).unwrap()))
            .collect();
            let plan = project.state.review.get(crate::sprint0::PLAN).unwrap();
            assert_eq!(
                History::load(dir.path(), &plan.run_id).unwrap().runs.len(),
                2
            );
            drop(recovered);
            let _again = Engine::open(dir.path(), false).unwrap();
            for (path, bytes) in metadata {
                assert_eq!(
                    fs::read(dir.path().join(path)).unwrap(),
                    bytes,
                    "reopening must not change timestamps or append history twice"
                );
            }
            assert_eq!(server.requests().len(), 7, "recovery has no model client");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn exact_edit_publication_retains_originals_across_partial_source_writes() {
        for point in [0, 1, 3, 9] {
            let (dir, engine, server) = interrupted_mode(point, false, true).await;
            let intent: Value = serde_json::from_slice(
                &fs::read(dir.path().join(execution::publication::INTENT)).unwrap(),
            )
            .unwrap();
            let original = intent["body"]["edit_originals"]["src/lib.rs"]
                .as_str()
                .unwrap()
                .to_string();
            assert!(original.len() > 60000);
            assert!(original.ends_with("a - b }\n"));
            drop(engine);
            let _recovered = Engine::open(dir.path(), false).unwrap();
            let project = Project::load(dir.path()).unwrap();
            assert!(
                code_loop::accepted(&project, &code_loop::load(&project, "TASK-001")),
                "point {point}"
            );
            let after = fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
            assert_eq!(after, original.replace("a - b", "a + b"));
            assert!(!execution::publication::pending(dir.path()));
            assert_eq!(server.requests().len(), 7);
            let implementer = server
                .requests()
                .into_iter()
                .find(|r| r.role == "implementer")
                .unwrap();
            let prompt = implementer.body.to_string();
            assert!(prompt.contains("exact edits"));
            assert!(!prompt.contains("Preserve unrelated bytes."));
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn rehashing_an_edit_original_cannot_change_the_approved_reconstruction() {
        let (dir, engine, _server) = interrupted_mode(1, false, true).await;
        let path = dir.path().join(execution::publication::INTENT);
        let original = fs::read(&path).unwrap();
        let mut intent: Value = serde_json::from_slice(&original).unwrap();
        let changed = intent["body"]["edit_originals"]["src/lib.rs"]
            .as_str()
            .unwrap()
            .replace("a - b", "a / b");
        intent["body"]["edit_originals"]["src/lib.rs"] = json!(changed);
        intent["sha256"] = json!(crate::hash::sha256_hex(
            &serde_json::to_vec(&intent["body"]).unwrap()
        ));
        let changed = serde_json::to_vec(&intent).unwrap();
        fs::write(&path, &changed).unwrap();
        let source = fs::read(dir.path().join("src/lib.rs")).unwrap();
        drop(engine);
        assert!(Engine::open(dir.path(), false).is_err());
        assert_eq!(fs::read(&path).unwrap(), changed);
        assert_eq!(fs::read(dir.path().join("src/lib.rs")).unwrap(), source);
        fs::write(path, original).unwrap();
        let _restored = Engine::open(dir.path(), false).unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn recovery_preserves_outside_source_metadata_and_payload_edits() {
        for target in ["source", "metadata", "payload"] {
            let (dir, engine, _server) = interrupted(1).await;
            let intent_path = dir.path().join(execution::publication::INTENT);
            let intent = fs::read(&intent_path).unwrap();
            let path = match target {
                "source" => dir.path().join("src/addition.txt"),
                "metadata" => dir.path().join(crate::project::STATE),
                _ => {
                    let json: Value = serde_json::from_slice(&intent).unwrap();
                    dir.path()
                        .join(json["body"]["writes"][1]["payload"].as_str().unwrap())
                }
            };
            let original = fs::read(&path).ok();
            let changed = if target == "metadata" {
                format!(
                    "{}\n# outside edit\n",
                    String::from_utf8(original.clone().unwrap()).unwrap()
                )
                .into_bytes()
            } else {
                b"outside edit\n".to_vec()
            };
            fs::write(&path, &changed).unwrap();
            let source_before = fs::read(dir.path().join("src/lib.rs")).unwrap();
            drop(engine);
            assert!(
                Engine::open(dir.path(), false).is_err(),
                "unknown {target} must stop recovery"
            );
            assert_eq!(fs::read(&path).unwrap(), changed);
            assert_eq!(
                fs::read(dir.path().join("src/lib.rs")).unwrap(),
                source_before
            );
            assert_eq!(fs::read(&intent_path).unwrap(), intent);
            match original {
                Some(bytes) => fs::write(&path, bytes).unwrap(),
                None => fs::remove_file(&path).unwrap(),
            }
            let _recovered = Engine::open(dir.path(), false).unwrap();
            assert!(!execution::publication::pending(dir.path()));
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn recovery_can_reconstruct_a_missing_private_payload_from_the_recorded_intent() {
        let (dir, engine, _server) = interrupted(1).await;
        let bytes = fs::read(dir.path().join(execution::publication::INTENT)).unwrap();
        let json: Value = serde_json::from_slice(&bytes).unwrap();
        let path = dir
            .path()
            .join(json["body"]["writes"][1]["payload"].as_str().unwrap());
        fs::remove_file(path).unwrap();
        drop(engine);
        let _recovered = Engine::open(dir.path(), false).unwrap();
        assert!(!execution::publication::pending(dir.path()));
        assert!(code_loop::accepted(
            &Project::load(dir.path()).unwrap(),
            &code_loop::load(&Project::load(dir.path()).unwrap(), "TASK-001")
        ));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn preparing_an_intent_cannot_adopt_metadata_changed_after_its_final_payload_was_computed()
     {
        let (dir, engine, _server) = interrupted(0).await;
        let path = dir.path().join(execution::publication::INTENT);
        let json: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let body = &json["body"];
        let mut sources = BTreeSet::new();
        let mut metadata = std::collections::BTreeMap::new();
        let mut files = Vec::new();
        for write in body["writes"].as_array().unwrap() {
            let path = write["path"].as_str().unwrap().to_string();
            files.push(file(
                path.clone(),
                write["content"].as_str().unwrap().to_string(),
            ));
            if write["source"] == true {
                sources.insert(path);
            } else {
                let token = if write["before"].is_null() {
                    "absent".into()
                } else {
                    format!(
                        "{}:{:o}",
                        write["before"]["sha256"].as_str().unwrap(),
                        write["before"]["mode"].as_u64().unwrap()
                    )
                };
                metadata.insert(path, token);
            }
        }
        // Simulate the window after final payload calculation, before prepare.
        fs::remove_file(path).unwrap();
        let state_path = dir.path().join(crate::project::STATE);
        let changed = format!(
            "{}\n# preserve this external metadata edit\n",
            fs::read_to_string(&state_path).unwrap()
        );
        fs::write(&state_path, &changed).unwrap();
        let source = fs::read(dir.path().join("src/lib.rs")).unwrap();
        let result = Intent::prepare(
            dir.path(),
            (
                serde_json::from_value(body["before"].clone()).unwrap(),
                serde_json::from_value(body["after"].clone()).unwrap(),
            ),
            body["run"].as_str().unwrap(),
            serde_json::from_value(body["history"].clone()).unwrap(),
            files,
            &sources,
            &metadata,
        );
        assert!(result.is_err());
        assert!(!execution::publication::pending(dir.path()));
        assert_eq!(fs::read_to_string(&state_path).unwrap(), changed);
        assert_eq!(fs::read(dir.path().join("src/lib.rs")).unwrap(), source);
        drop(engine);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn watcher_resume_recovers_pending_publication_before_starting_any_review() {
        let (dir, engine, server) = interrupted(1).await;
        let json: Value = serde_json::from_slice(
            &fs::read(dir.path().join(execution::publication::INTENT)).unwrap(),
        )
        .unwrap();
        let run = json["body"]["run"].as_str().unwrap();
        let fix =
            crate::engine::PendingFix::new(Some(tokio::runtime::Handle::current()), String::new());
        let registration = fix.registration.clone();
        engine.inner.fixing.lock().unwrap().insert(run.into(), fix);
        assert_eq!(
            engine
                .resume_edited_artifact(run, &registration)
                .await
                .unwrap(),
            Outcome::Done
        );
        assert!(!execution::publication::pending(dir.path()));
        let project = Project::load(dir.path()).unwrap();
        assert!(code_loop::accepted(
            &project,
            &code_loop::load(&project, "TASK-001")
        ));
        assert_eq!(server.requests().len(), 7);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn damaged_oversized_or_foreign_destination_intents_do_not_write_project_files() {
        let (dir, engine, server) = interrupted(0).await;
        let path = dir.path().join(execution::publication::INTENT);
        let original = fs::read(&path).unwrap();
        let source = fs::read(dir.path().join("src/lib.rs")).unwrap();
        let state = fs::read(dir.path().join(crate::project::STATE)).unwrap();
        drop(engine);
        for fault in ["checksum", "foreign_destination", "oversized"] {
            fs::write(&path, &original).unwrap();
            if fault == "oversized" {
                fs::OpenOptions::new()
                    .write(true)
                    .open(&path)
                    .unwrap()
                    .set_len(32 * 1024 * 1024 + 1)
                    .unwrap();
            } else {
                let mut json: Value = serde_json::from_slice(&original).unwrap();
                if fault == "checksum" {
                    json["body"]["writes"][0]["content"] = json!("changed");
                } else {
                    json["body"]["writes"][0]["path"] = json!("src/unapproved.rs");
                    // An integrity hash is not authorization. Even a rehashed
                    // envelope must still obey the reviewed task's file scope.
                    let intent: Intent = serde_json::from_value(json["body"].clone()).unwrap();
                    json["sha256"] = json!(crate::hash::sha256_hex(
                        &serde_json::to_vec(&intent).unwrap()
                    ));
                }
                fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
            }
            assert!(Engine::open(dir.path(), false).is_err(), "{fault}");
            assert_eq!(fs::read(dir.path().join("src/lib.rs")).unwrap(), source);
            assert_eq!(
                fs::read(dir.path().join(crate::project::STATE)).unwrap(),
                state
            );
            assert!(!dir.path().join("src/unapproved.rs").exists());
        }
        fs::write(&path, original).unwrap();
        let _recovered = Engine::open(dir.path(), false).unwrap();
        assert!(!execution::publication::pending(dir.path()));
        assert_eq!(server.requests().len(), 7);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn recovery_pins_context_metadata_even_when_it_does_not_write_that_file() {
        let (dir, engine, server) = interrupted_with_pending_task(1, true).await;
        let state = crate::code_loop::TaskState {
            task: "TASK-002".into(),
            phase: "not_started".into(),
            ..Default::default()
        };
        let path = dir.path().join(crate::code_loop::state_path("TASK-002"));
        let bytes = toml::to_string(&state).unwrap();
        fs::write(&path, &bytes).unwrap();
        drop(engine);
        assert!(
            Engine::open(dir.path(), false).is_err(),
            "the second task's previously absent state is a pinned input"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), bytes);
        assert!(
            !dir.path().join("src/addition.txt").exists(),
            "recovery must stop before the remaining source rename"
        );
        fs::remove_file(path).unwrap();
        let _recovered = Engine::open(dir.path(), false).unwrap();
        assert!(!execution::publication::pending(dir.path()));
        assert_eq!(server.requests().len(), 7);
    }
}
