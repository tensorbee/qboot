//! Recoverable publication of reviewed questions and their complete metadata.

use super::*;
use crate::execution::publication::round::Intent;

impl Engine {
    pub(super) fn publish_reviewed_round(
        &self,
        value: Value,
        ledger: Ledger,
        reason: Option<String>,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        let project = Project::load(self.root())?;
        if let Some(outcome) = crate::knowledge::store::generations::committed_question_outcome(
            &project, &ledger, &value,
        )? {
            return Ok(outcome);
        }
        crate::execution::require_current(&ledger, self.root())?;
        let scope = ledger.scope.clone();
        let batch: QuestionBatch =
            serde_json::from_value(value.clone()).map_err(|e| refused(e.to_string()))?;
        let round = interview::last_round(&project, &scope).map_or(1, |(n, _)| n + 1);
        let created = now_rfc3339();
        let (changes, questions) = interview::apply_batch(&project, &scope, &batch, &created);
        let intent = Intent::prepare(
            &project, value, ledger, changes, round, created, reason, None,
        )?;
        let outputs: Vec<_> = intent.outputs().collect();
        let result = intent.apply(self.root(), |point| {
            if point > 0 && point <= outputs.len() {
                let (path, content) = outputs[point - 1];
                self.inner
                    .tags
                    .record(&self.root().join(path), content.as_bytes());
            }
            self.publication_checkpoint(&scope, point)
        });
        self.question_publication_changed(&intent);
        if let Err(error) = result {
            if crate::execution::publication::pending(self.root()) {
                self.emit(Event::Notice {level:NoticeLevel::Warning,text:"Saving the reviewed interview was interrupted. Reload or reopen to recover; outside edits will be preserved.".into()});
            }
            return Err(error);
        }
        Ok(Outcome::Round { round, questions })
    }

    pub(super) fn publish_reviewed_analysis(
        &self,
        value: Value,
        ledger: Ledger,
        reason: Option<String>,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        let project = Project::load(self.root())?;
        if let Some(outcome) = crate::knowledge::store::generations::committed_question_outcome(
            &project, &ledger, &value,
        )? {
            return Ok(outcome);
        }
        crate::execution::require_current(&ledger, self.root())?;
        let analysis: AnswerAnalysis =
            serde_json::from_value(value.clone()).map_err(|e| refused(e.to_string()))?;
        let scope = ledger.scope.clone();
        let created = now_rfc3339();
        let (changes, summary) = interview::apply_analysis(&project, &scope, &analysis, &created);
        let intent = Intent::prepare(
            &project,
            value,
            ledger,
            changes,
            summary.round,
            created,
            reason,
            Some(summary.clone()),
        )?;
        let outputs: Vec<_> = intent.outputs().collect();
        let result = intent.apply(self.root(), |point| {
            if point > 0 && point <= outputs.len() {
                let (path, content) = outputs[point - 1];
                self.inner
                    .tags
                    .record(&self.root().join(path), content.as_bytes());
            }
            self.publication_checkpoint(&scope, point)
        });
        self.question_publication_changed(&intent);
        if let Err(error) = result {
            if crate::execution::publication::pending(self.root()) {
                self.emit(Event::Notice {level:NoticeLevel::Warning,text:"Saving the reviewed analysis was interrupted. Reload or reopen to recover; outside edits will be preserved.".into()});
            }
            return Err(error);
        }
        self.push_activity(format!(
            "{} round {} analysed: {} new requirement{}",
            layer_of(&scope)?,
            summary.round,
            summary.requirements.len(),
            if summary.requirements.len() == 1 {
                ""
            } else {
                "s"
            }
        ));
        Ok(Outcome::Analysed { summary })
    }

    pub(super) fn publish_reviewed_diagrams(
        &self,
        value: Value,
        ledger: Ledger,
        reason: Option<String>,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        let project = Project::load(self.root())?;
        if let Some(outcome) = crate::knowledge::store::generations::committed_question_outcome(
            &project, &ledger, &value,
        )? {
            return Ok(outcome);
        }
        crate::execution::require_current(&ledger, self.root())?;
        let set: crate::playback::DiagramSet =
            serde_json::from_value(value.clone()).map_err(|e| refused(e.to_string()))?;
        let scope = ledger.scope.clone();
        let call = ledger
            .attempts
            .last()
            .map(|a| a.call_id.as_str())
            .unwrap_or_default();
        let created = now_rfc3339();
        let (mut changes, questions) =
            crate::playback::apply(&project, layer_of(&scope)?, &set, call, &created);
        if !changes
            .files
            .iter()
            .any(|(p, _)| p == crate::project::QUESTIONS)
        {
            let original = crate::fsio::read_project_text(self.root(), crate::project::QUESTIONS)?
                .ok_or_else(|| {
                    refused("diagram publication requires its canonical question snapshot")
                })?;
            changes
                .files
                .push((crate::project::QUESTIONS.into(), original));
        }
        let intent = Intent::prepare(&project, value, ledger, changes, 0, created, reason, None)?;
        let result = intent.apply(self.root(), |point| {
            if let Some((path, content)) = intent.write_at_checkpoint(point) {
                self.inner
                    .tags
                    .record(&self.root().join(path), content.as_bytes());
            }
            self.publication_checkpoint(&scope, point)
        });
        self.question_publication_changed(&intent);
        result?;
        Ok(Outcome::Drawn {
            diagrams: set.diagrams.iter().map(|d| d.name.clone()).collect(),
            questions,
        })
    }

    pub(super) fn publish_reviewed_documents(
        &self,
        value: Value,
        ledger: Ledger,
        reason: Option<String>,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        let project = Project::load(self.root())?;
        if let Some(outcome) = crate::knowledge::store::generations::committed_question_outcome(
            &project, &ledger, &value,
        )? {
            return Ok(outcome);
        }
        crate::execution::require_current(&ledger, self.root())?;
        let draft: crate::docs::SpecDraft =
            serde_json::from_value(value.clone()).map_err(|e| refused(e.to_string()))?;
        let scope = ledger.scope.clone();
        let layer = layer_of(&scope)?;
        let from = project.layer_state(layer);
        let created = now_rfc3339();
        let review_questions = reviewed_questions(&ledger, reason.as_deref())?;
        let before_ids = crate::fsio::read_project_text(self.root(), crate::project::IDS)?
            .ok_or_else(|| refused("document allocator is missing"))?;
        let (mut changes, documents, questions) = crate::drafting::apply_with_review_questions(
            &project,
            layer,
            &draft,
            &review_questions,
            &created,
        );
        for path in [crate::project::QUESTIONS, crate::project::IDS] {
            if !changes.files.iter().any(|(p, _)| p == path) {
                changes.files.push((
                    path.into(),
                    crate::fsio::read_project_text(self.root(), path)?.ok_or_else(|| {
                        refused("document publication lost a required canonical snapshot")
                    })?,
                ));
            }
        }
        let pending = review::pending_path(&ledger.run_id);
        let existing = crate::fsio::read_project_text(self.root(), &pending)?;
        let candidate = existing
            .filter(|s| serde_json::from_str::<Value>(s).ok().as_ref() == Some(&value))
            .map(Ok)
            .unwrap_or_else(|| serde_json::to_string_pretty(&value).map(|s| s + "\n"))
            .map_err(|e| refused(e.to_string()))?;
        changes.files.push((pending, candidate));
        let document = crate::execution::publication::round::DraftPublication {
            documents: documents.clone(),
            questions: questions.clone(),
            before_ids,
        };
        let intent =
            Intent::prepare_document(&project, value, ledger, changes, created, reason, document)?;
        let result = intent.apply(self.root(), |point| {
            if let Some((path, content)) = intent.write_at_checkpoint(point) {
                self.inner
                    .tags
                    .record(&self.root().join(path), content.as_bytes());
            }
            self.publication_checkpoint(&scope, point)
        });
        self.question_publication_changed(&intent);
        result?;
        let to = self.project().layer_state(layer);
        if from != to {
            self.emit(Event::StateChanged { layer, from, to });
        }
        self.push_activity(format!(
            "{layer} documents drafted: {}",
            documents.join(", ")
        ));
        Ok(Outcome::Drafted {
            documents,
            questions,
        })
    }

    pub(super) fn publish_reviewed_wireframes(
        &self,
        value: Value,
        ledger: Ledger,
        reason: Option<String>,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        let project = Project::load(self.root())?;
        if let Some(outcome) = crate::knowledge::store::generations::committed_question_outcome(
            &project, &ledger, &value,
        )? {
            return Ok(outcome);
        }
        crate::execution::require_current(&ledger, self.root())?;
        let scope = ledger.scope.clone();
        let story = crate::planning::scope_story(&scope)
            .ok_or_else(|| refused("wireframe publication needs its actual story scope"))?;
        let set: crate::playback::DiagramSet =
            serde_json::from_value(value.clone()).map_err(|e| refused(e.to_string()))?;
        let created = now_rfc3339();
        let review_questions = reviewed_questions(&ledger, reason.as_deref())?;
        let before_ids = crate::fsio::read_project_text(self.root(), crate::project::IDS)?
            .ok_or_else(|| refused("wireframe allocator is missing"))?;
        let (mut changes, questions) = crate::playback::apply_scoped_with_review_questions(
            &project,
            &scope,
            &crate::planning::wireframe_dir(story),
            &set,
            &ledger.run_id,
            &created,
            &review_questions,
        );
        // Match the planning outcome's author-owned list. Critic-only question
        // buffers are in the transaction, but were never author outcome entries.
        let documents: Vec<_> = changes
            .files
            .iter()
            .filter(|(path, _)| {
                (path.ends_with(".md") || path.ends_with(".json"))
                    && (!set.new_questions.is_empty()
                        || (path != "docs/questions.md" && path != &interview::adhoc_path(&scope)))
            })
            .map(|(path, _)| path.clone())
            .collect();
        for path in [crate::project::QUESTIONS, crate::project::IDS] {
            if !changes.files.iter().any(|(p, _)| p == path) {
                changes.files.push((
                    path.into(),
                    crate::fsio::read_project_text(self.root(), path)?
                        .ok_or_else(|| refused("wireframe canonical snapshot is missing"))?,
                ));
            }
        }
        let pending = review::pending_path(&ledger.run_id);
        let candidate = crate::fsio::read_project_text(self.root(), &pending)?
            .filter(|s| serde_json::from_str::<Value>(s).ok().as_ref() == Some(&value))
            .map(Ok)
            .unwrap_or_else(|| serde_json::to_string_pretty(&value).map(|s| s + "\n"))
            .map_err(|e| refused(e.to_string()))?;
        changes.files.push((pending, candidate));
        let document = crate::execution::publication::round::DraftPublication {
            documents: documents.clone(),
            questions: questions.clone(),
            before_ids,
        };
        let from = project.layer_state(Layer::Backlog);
        let intent =
            Intent::prepare_document(&project, value, ledger, changes, created, reason, document)?;
        let result = intent.apply(self.root(), |point| {
            if let Some((path, content)) = intent.write_at_checkpoint(point) {
                self.inner
                    .tags
                    .record(&self.root().join(path), content.as_bytes());
            }
            self.publication_checkpoint(&scope, point)
        });
        self.question_publication_changed(&intent);
        result?;
        let to = self.project().layer_state(Layer::Backlog);
        if from != to {
            self.emit(Event::StateChanged {
                layer: Layer::Backlog,
                from,
                to,
            });
        }
        Ok(Outcome::Drafted {
            documents,
            questions,
        })
    }

    pub(super) fn publish_reviewed_stories(
        &self,
        value: Value,
        ledger: Ledger,
        reason: Option<String>,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        let project = Project::load(self.root())?;
        if let Some(outcome) = crate::knowledge::store::generations::committed_question_outcome(
            &project, &ledger, &value,
        )? {
            return Ok(outcome);
        }
        crate::execution::require_current(&ledger, self.root())?;
        let scope = ledger.scope.clone();
        let set: crate::planning::artifacts::StorySet =
            serde_json::from_value(value.clone()).map_err(|e| refused(e.to_string()))?;
        let created = now_rfc3339();
        let review_questions = reviewed_questions(&ledger, reason.as_deref())?;
        let before_ids = crate::fsio::read_project_text(self.root(), crate::project::IDS)?
            .ok_or_else(|| refused("The story ID allocator is missing."))?;
        let (mut changes, questions) =
            crate::planning::artifacts::apply_stories_with_review_questions(
                &project,
                &set,
                &created,
                &review_questions,
            );
        let documents: Vec<_> = changes
            .files
            .iter()
            .filter(|(path, _)| {
                (path.ends_with(".md") || path == crate::planning::STORE)
                    && (!set.new_questions.is_empty()
                        || (path != "docs/questions.md" && path != &interview::adhoc_path(&scope)))
            })
            .map(|(path, _)| path.clone())
            .collect();
        if !changes
            .files
            .iter()
            .any(|(path, _)| path == crate::project::QUESTIONS)
        {
            changes.files.push((
                crate::project::QUESTIONS.into(),
                crate::fsio::read_project_text(self.root(), crate::project::QUESTIONS)?
                    .ok_or_else(|| refused("The canonical question store is missing."))?,
            ));
        }
        let pending = review::pending_path(&ledger.run_id);
        let candidate = crate::fsio::read_project_text(self.root(), &pending)?
            .filter(|s| serde_json::from_str::<Value>(s).ok().as_ref() == Some(&value))
            .map(Ok)
            .unwrap_or_else(|| serde_json::to_string_pretty(&value).map(|s| s + "\n"))
            .map_err(|e| refused(e.to_string()))?;
        changes.files.push((pending, candidate));
        let document = crate::execution::publication::round::DraftPublication {
            documents: documents.clone(),
            questions: questions.clone(),
            before_ids,
        };
        let from = project.layer_state(Layer::Backlog);
        let intent =
            Intent::prepare_document(&project, value, ledger, changes, created, reason, document)?;
        let result = intent.apply(self.root(), |point| {
            if let Some((path, content)) = intent.write_at_checkpoint(point) {
                self.inner
                    .tags
                    .record(&self.root().join(path), content.as_bytes());
            }
            self.publication_checkpoint(&scope, point)
        });
        self.question_publication_changed(&intent);
        result?;
        let to = self.project().layer_state(Layer::Backlog);
        if from != to {
            self.emit(Event::StateChanged {
                layer: Layer::Backlog,
                from,
                to,
            });
        }
        Ok(Outcome::Drafted {
            documents,
            questions,
        })
    }

    pub(super) fn publish_reviewed_refinement(
        &self,
        value: Value,
        ledger: Ledger,
        reason: Option<String>,
    ) -> Result<Outcome, CoreError> {
        self.writable()?;
        let project = Project::load(self.root())?;
        if let Some(outcome) = crate::knowledge::store::generations::committed_question_outcome(
            &project, &ledger, &value,
        )? {
            return Ok(outcome);
        }
        crate::execution::require_current(&ledger, self.root())?;
        let scope = ledger.scope.clone();
        let created = now_rfc3339();
        let before_ids = crate::fsio::read_project_text(self.root(), crate::project::IDS)?
            .ok_or_else(|| refused("The task and question allocator is missing."))?;
        let (inputs, _) = crate::planning::refinement_inputs::RefinementInputs::capture(
            &project,
            &scope,
            &ledger.kind,
            &mut crate::execution::publication::batch::ReadBudget::new(128 * 1024 * 1024),
        )?;
        let mut ids = project.ids.clone();
        let mut changes = inputs.documents(&value, &mut ids)?;
        let documents: Vec<_> = changes
            .files
            .iter()
            .filter(|(path, _)| path.ends_with(".md") || path.ends_with(".json"))
            .map(|(path, _)| path.clone())
            .collect();
        changes
            .files
            .retain(|(path, _)| path != crate::project::IDS);
        let review_questions = reviewed_questions(&ledger, reason.as_deref())?;
        let prompts: Vec<_> = review_questions.iter().map(|(q, _)| q.clone()).collect();
        let mut p = project.clone();
        let mut builder = crate::playback::QuestionBuilder::new(&mut p, &mut ids, &scope);
        builder.add(&prompts, "review", |index| {
            review_questions[index].1.clone()
        });
        builder.finish(&created, &mut changes);
        for path in [crate::project::QUESTIONS, crate::project::IDS] {
            if !changes.files.iter().any(|(p, _)| p == path) {
                let content = if path == crate::project::IDS && ids != project.ids {
                    ids.write()
                } else {
                    crate::fsio::read_project_text(self.root(), path)?.ok_or_else(|| {
                        refused("A canonical question or allocator snapshot is missing.")
                    })?
                };
                changes.files.push((path.into(), content));
            }
        }
        let pending = review::pending_path(&ledger.run_id);
        let candidate = crate::fsio::read_project_text(self.root(), &pending)?
            .filter(|s| serde_json::from_str::<Value>(s).ok().as_ref() == Some(&value))
            .map(Ok)
            .unwrap_or_else(|| serde_json::to_string_pretty(&value).map(|s| s + "\n"))
            .map_err(|e| refused(e.to_string()))?;
        changes.files.push((pending, candidate));
        let document = crate::execution::publication::round::DraftPublication {
            documents: documents.clone(),
            questions: Vec::new(),
            before_ids,
        };
        let from = project.layer_state(Layer::Backlog);
        let intent =
            Intent::prepare_document(&project, value, ledger, changes, created, reason, document)?;
        let result = intent.apply(self.root(), |point| {
            if let Some((path, content)) = intent.write_at_checkpoint(point) {
                self.inner
                    .tags
                    .record(&self.root().join(path), content.as_bytes());
            }
            self.publication_checkpoint(&scope, point)
        });
        self.question_publication_changed(&intent);
        result?;
        let to = self.project().layer_state(Layer::Backlog);
        if from != to {
            self.emit(Event::StateChanged {
                layer: Layer::Backlog,
                from,
                to,
            });
        }
        Ok(Outcome::Drafted {
            documents,
            questions: Vec::new(),
        })
    }

    pub(super) fn question_publication_changed(&self, intent: &Intent) {
        if let Ok(project) = Project::load(self.root()) {
            *self
                .inner
                .project
                .write()
                .unwrap_or_else(|e| e.into_inner()) = project;
        }
        self.bump();
        for path in intent.removed_paths() {
            if crate::fsio::confined::ordinary_exists(self.root(), path).is_ok_and(|exists| !exists)
            {
                self.emit(Event::FileChanged {
                    path: path.into(),
                    origin: crate::engine::ChangeOrigin::Qboot,
                });
            }
        }
        for (path, content) in intent.outputs() {
            if crate::fsio::read_project(self.root(), path, 16 * 1024 * 1024)
                .is_ok_and(|b| b.as_deref() == Some(content.as_bytes()))
            {
                self.emit(Event::FileChanged {
                    path: path.into(),
                    origin: crate::engine::ChangeOrigin::Qboot,
                });
            }
        }
    }
}

fn reviewed_questions(
    ledger: &Ledger,
    reason: Option<&str>,
) -> Result<
    Vec<(
        crate::playback::DiagramNewQuestion,
        crate::formats::stores::Extra,
    )>,
    CoreError,
> {
    let mut review_questions = Vec::new();
    if reason.is_none()
        && let Some(attempt) = ledger.attempts.last()
    {
        for finding in attempt.findings.iter().filter(|f| f.asks()) {
            let prompt = finding
                .question_prompt
                .as_ref()
                .ok_or_else(|| refused("document finding needs complete question framing"))?;
            if !crate::operator_question::check(
                &serde_json::to_value(prompt).map_err(|e| refused(e.to_string()))?,
                "",
            )
            .is_empty()
            {
                return Err(refused("document finding question framing is incomplete"));
            }
            let mut extra = crate::formats::stores::Extra::new();
            extra.insert(
                "review_finding".into(),
                super::question_framing::finding_key(
                    &ledger.artifact,
                    &ledger.run_id,
                    &attempt.artifact_hash,
                    finding,
                )?
                .into(),
            );
            extra.insert("review_source_run".into(), ledger.run_id.clone().into());
            review_questions.push((
                crate::playback::DiagramNewQuestion {
                    key: format!("tmp:{}", review_questions.len() + 1),
                    category: finding.lens.clone(),
                    question: prompt.question.clone(),
                    why: prompt.why.clone(),
                    recommendation_reason: prompt.recommendation_reason.clone(),
                    proposed_default: prompt.proposed_default.clone(),
                    options: prompt.options.clone(),
                },
                extra,
            ));
        }
    }
    Ok(review_questions)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use crate::{
        Layer,
        engine::{Command, Engine},
        init::{InitOptions, init},
        intake::{IntakeAnswers, IntakeDefaults, resolve},
        project::{Project, QUESTIONS},
    };
    use qboot_model::{Capabilities, Client, ModelConfig, SchemaStore, ServerProfile};
    use qboot_testkit::mock::{MockServer, Scenario, ScriptedCall};
    use serde_json::json;
    use std::{fs, sync::Arc};

    fn batch() -> serde_json::Value {
        json!({"questions":[{"key":"tmp:1","category":"actors","question":"Who sends invitations?","why":"This determines responsibility.","recommendation_reason":"Coordinators manage invitations.","proposed_default":"Coordinator","options":["Coordinator","Pilot user"],"priority":1,"blocks":[]}],"contradictions":[],"coverage_view":[]})
    }
    async fn setup(
        calls: Vec<ScriptedCall>,
        lenses: &str,
    ) -> (tempfile::TempDir, Engine, MockServer) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("project");
        let intake = resolve(
            &IntakeAnswers {
                purpose: Some("Track onboarding progress.".into()),
                users: vec!["Coordinator: sends invitations".into()],
                project_type: Some("cli".into()),
                ..Default::default()
            },
            &IntakeDefaults::for_folder("project"),
        )
        .unwrap();
        if lenses == "generation-fixture" {
            crate::init::init_generation_fixture(&root, &intake).unwrap();
        } else {
            init(&root, &intake, &InitOptions::default()).unwrap();
        }
        let lenses = if lenses == "generation-fixture" {
            "[]"
        } else {
            lenses
        };
        let config = root.join("qboot.toml");
        fs::write(
            &config,
            format!(
                "{}\n[review.lenses]\noperator_questions={lenses}\n",
                fs::read_to_string(&config).unwrap()
            ),
        )
        .unwrap();
        let server = MockServer::start(Scenario::new(calls)).await.unwrap();
        let engine = Engine::open(&root, false).unwrap();
        let client = Client::new(
            ModelConfig {
                base_url: server.base_url(),
                ..Default::default()
            },
            Capabilities::for_profile(ServerProfile::LlamaCpp),
            Arc::new(SchemaStore::builtin().unwrap()),
        )
        .unwrap();
        engine.set_model(Some(Arc::new(client)));
        engine
            .run(Command::StartLayer {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        (temp, engine, server)
    }
    async fn interrupted(point: usize) -> (tempfile::TempDir, Engine, MockServer) {
        let (temp, engine, server) = setup(
            vec![ScriptedCall::new("interviewer", &batch().to_string())],
            "[]",
        )
        .await;
        let root = temp.path().join("project");
        let before = fs::read(root.join(QUESTIONS)).unwrap();
        *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), point));
        let result = engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await;
        assert!(
            result.is_err(),
            "a publication interruption must not report a completed round: {result:?}"
        );
        if point == 0 {
            assert_eq!(fs::read(root.join(QUESTIONS)).unwrap(), before);
        }
        assert!(crate::execution::publication::pending(&root));
        (temp, engine, server)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_interrupted_reviewed_round_recovers_without_repeating_the_model() {
        // Ten producer files plus the ledger, report and final STATE.
        for point in 0..=14 {
            let (temp, engine, server) = interrupted(point).await;
            let root = temp.path().join("project");
            let pending = fs::read(root.join(".qboot/execution/publication.json")).unwrap();
            let intent: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            let outputs = intent["body"]["writes"].as_array().unwrap();
            assert_eq!(outputs.len(), 13);
            let readonly = Engine::open(&root, true).unwrap();
            assert_eq!(
                fs::read(root.join(".qboot/execution/publication.json")).unwrap(),
                pending
            );
            drop(readonly);
            drop(engine);
            let reopened = Engine::open(&root, false).unwrap();
            assert!(!crate::execution::publication::pending(&root));
            for output in outputs {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                    output["content"].as_str().unwrap().as_bytes()
                );
            }
            let project = Project::load(&root).unwrap();
            assert_eq!(project.questions.items.len(), 1);
            assert_eq!(project.state.get(Layer::Vision).rounds, 1);
            assert!(project.registered_artifact("docs/interview/vision/round-01.md"));
            drop(reopened);
            drop(Engine::open(&root, false).unwrap());
            assert_eq!(server.requests().len(), 1);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
            assert_eq!(server.remaining(), 0);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_round_cannot_adopt_an_after_target_before_installing_its_intent() {
        let (temp, _engine, _server) = interrupted(0).await;
        let root = temp.path().join("project");
        let path = root.join(".qboot/execution/publication.json");
        let bytes = fs::read(&path).unwrap();
        let frozen: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let intent = crate::execution::publication::round::Intent::load(&root)
            .unwrap()
            .unwrap();
        fs::remove_file(&path).unwrap();
        let output = frozen["body"]["writes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["before"].is_null())
            .unwrap();
        let target = root.join(output["path"].as_str().unwrap());
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, output["content"].as_str().unwrap()).unwrap();
        let before_questions = fs::read(root.join(QUESTIONS)).unwrap();
        assert!(
            intent.apply(&root, |_| Ok(())).is_err(),
            "a foreign matching output must not be adopted as an unpublished baseline"
        );
        assert!(!path.exists());
        assert_eq!(fs::read(root.join(QUESTIONS)).unwrap(), before_questions);
        assert_eq!(
            fs::read(target).unwrap(),
            output["content"].as_str().unwrap().as_bytes()
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_missing_later_payload_blocks_all_further_round_writes() {
        let (temp, _engine, _server) = interrupted(0).await;
        let root = temp.path().join("project");
        let path = root.join(".qboot/execution/publication.json");
        let bytes = fs::read(&path).unwrap();
        let frozen: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let outputs = frozen["body"]["writes"].as_array().unwrap();
        let before: Vec<_> = outputs
            .iter()
            .map(|w| fs::read(root.join(w["path"].as_str().unwrap())).ok())
            .collect();
        fs::remove_file(root.join(outputs.last().unwrap()["payload"].as_str().unwrap())).unwrap();
        let intent = crate::execution::publication::round::Intent::load(&root)
            .unwrap()
            .unwrap();
        assert!(intent.apply(&root, |_| Ok(())).is_err());
        for (output, original) in outputs.iter().zip(before) {
            assert_eq!(
                fs::read(root.join(output["path"].as_str().unwrap())).ok(),
                original,
                "no writes before all required payloads are verified"
            );
        }
        assert_eq!(fs::read(path).unwrap(), bytes);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_explicit_question_review_override_keeps_its_real_authority() {
        let original = batch();
        let mut repaired = original.clone();
        repaired["questions"][0]["why"] = json!("This assigns invitation responsibility.");
        let critique = json!({"lens":"prose","findings":[{"severity":"blocking","claim":"Use a more specific invitation label.","evidence":{"kind":"excerpt","doc":"questions","excerpt":"Who sends invitations?"},"fix":"Use the project invitation label."}]}).to_string();
        let (temp, engine, server) = setup(
            vec![
                ScriptedCall::new("interviewer", &original.to_string()),
                ScriptedCall::new("reviewer", &critique),
                ScriptedCall::new("repairer", &repaired.to_string()),
                ScriptedCall::new("reviewer", &critique),
            ],
            "[\"prose\"]",
        )
        .await;
        let result = engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        let crate::engine::Outcome::Escalated { run_id, .. } = result else {
            panic!("expected a real critique-only escalation: {result:?}")
        };
        let result = engine
            .run(Command::ResolveEscalation {
                run_id: run_id.clone(),
                action: crate::conduct::EscalationAction::AcceptOverride {
                    reason: "The invitation label is already suitable for the pilot.".into(),
                },
            })
            .await;
        assert!(
            matches!(result, Ok(crate::engine::Outcome::Round { .. })),
            "explicit override must publish its reviewed candidate: {result:?}"
        );
        let project = Project::load(&temp.path().join("project")).unwrap();
        assert_eq!(project.questions.items.len(), 1);
        assert_eq!(
            project.state.review["docs/interview/vision/round-01.md"].status,
            crate::review::ReviewStatus::Overridden
        );
        assert_eq!(server.requests().len(), 4);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_reviewed_round_records_the_actual_generated_pair() {
        let (temp, engine, server) = setup(
            vec![ScriptedCall::new("interviewer", &batch().to_string())],
            "generation-fixture",
        )
        .await;
        engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        let root = temp.path().join("project");
        let project = Project::load(&root).unwrap();
        let row = &project.questions.items[0];
        assert!(
            row.extra
                .get("generation_operation")
                .and_then(toml::Value::as_str)
                .is_some(),
            "an anchored reviewed round must record its real generation operation"
        );
        assert!(
            row.extra
                .get("generation_pair")
                .and_then(toml::Value::as_str)
                .is_some(),
            "an anchored reviewed round must bind the actual displayed question block"
        );
        assert_eq!(server.requests().len(), 1);
    }

    async fn generated() -> (tempfile::TempDir, Engine, MockServer) {
        let fixture = setup(
            vec![ScriptedCall::new("interviewer", &batch().to_string())],
            "generation-fixture",
        )
        .await;
        fixture
            .1
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        fixture
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn generated_membership_is_required_even_for_registered_rows_and_retained_pairs() {
        let (temp, engine, _server) = generated().await;
        let root = temp.path().join("project");
        let original = fs::read(root.join(QUESTIONS)).unwrap();
        let project = Project::load(&root).unwrap();
        let qid = &project.questions.items[0].id;
        let store = crate::knowledge::store::Store::open_read(&root).unwrap();
        let pair = store.generated_question_pair(qid, "vision").unwrap();
        assert_eq!(pair.question().why, project.questions.items[0].why);
        assert!(
            pair.block()
                .contains("Why this is recommended: Coordinators manage invitations.")
        );
        assert!(store.generated_question_pair(qid, "contracts").is_err());
        for mutation in ["operation", "meaning", "duplicate"] {
            let mut questions = project.questions.clone();
            match mutation {
                "operation" => {
                    questions.items[0].extra.insert(
                        "generation_operation".into(),
                        "copied-uncommitted-operation".into(),
                    );
                }
                "meaning" => {
                    questions.items[0].proposed_default = "Pilot user".into();
                }
                _ => {
                    questions.items.push(questions.items[0].clone());
                }
            }
            engine
                .write(
                    QUESTIONS,
                    crate::formats::stores::write(&questions).as_bytes(),
                )
                .unwrap();
            assert!(
                store.generated_question_pair(qid, "vision").is_err(),
                "{mutation} must not gain authority from registration or retained pair bytes"
            );
            engine.write(QUESTIONS, &original).unwrap();
            assert_eq!(store.generated_question_pair(qid, "vision").unwrap(), pair);
        }
        engine
            .run(Command::SetAnswer {
                scope: "vision".into(),
                qid: qid.clone(),
                answer: "1".into(),
            })
            .await
            .unwrap();
        assert_eq!(
            store.generated_question_pair(qid, "vision").unwrap(),
            pair,
            "answer/status-only writes preserve generation"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn retrying_a_committed_generation_acknowledges_without_restoring_old_answers() {
        let (temp, engine, server) = generated().await;
        let root = temp.path().join("project");
        let project = Project::load(&root).unwrap();
        let row = &project.questions.items[0];
        let run = row.extra["generation_operation"].as_str().unwrap();
        let ledger: crate::review::Ledger = toml::from_str(
            &fs::read_to_string(root.join(crate::review::ledger_path(run))).unwrap(),
        )
        .unwrap();
        engine
            .run(Command::SetAnswer {
                scope: "vision".into(),
                qid: row.id.clone(),
                answer: "1".into(),
            })
            .await
            .unwrap();
        let paths = [
            QUESTIONS,
            crate::project::IDS,
            crate::project::STATE,
            "docs/interview/vision/round-01.md",
            ".qboot/knowledge/generations.jsonl",
            ".qboot/knowledge/generations.json",
        ];
        let before: Vec<_> = paths
            .iter()
            .map(|p| fs::read(root.join(p)).unwrap())
            .collect();
        let outcome = engine.publish_reviewed_round(batch(), ledger, None);
        assert!(
            matches!(outcome, Ok(crate::engine::Outcome::Round { round: 1, .. })),
            "committed generation retries must precede stale source checks: {outcome:?}"
        );
        for (path, bytes) in paths.iter().zip(before) {
            assert_eq!(fs::read(root.join(path)).unwrap(), bytes);
        }
        assert_eq!(server.requests().len(), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn generation_and_complete_round_recover_at_every_output_boundary() {
        for point in 0..=16 {
            let (temp, engine, server) = setup(
                vec![ScriptedCall::new("interviewer", &batch().to_string())],
                "generation-fixture",
            )
            .await;
            let root = temp.path().join("project");
            *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), point));
            assert!(
                engine
                    .run(Command::RunRound {
                        scope: "vision".into()
                    })
                    .await
                    .is_err()
            );
            let pending = fs::read(root.join(".qboot/execution/publication.json")).unwrap();
            let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            let outputs = frozen["body"]["writes"].as_array().unwrap();
            assert_eq!(outputs.len(), 15);
            let store = crate::knowledge::store::Store::open_read(&root).unwrap();
            assert!(
                store
                    .generated_question_pair("Q-VIS-001", "vision")
                    .is_err()
            );
            drop(store);
            drop(Engine::open(&root, true).unwrap());
            assert_eq!(
                fs::read(root.join(".qboot/execution/publication.json")).unwrap(),
                pending
            );
            drop(engine);
            drop(Engine::open(&root, false).unwrap());
            assert!(!crate::execution::publication::pending(&root));
            for output in outputs {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                    output["content"].as_str().unwrap().as_bytes()
                );
            }
            let store = crate::knowledge::store::Store::open_read(&root).unwrap();
            let pair = store
                .generated_question_pair("Q-VIS-001", "vision")
                .unwrap();
            assert_eq!(pair.question().text, "Who sends invitations?");
            assert_eq!(server.requests().len(), 1);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn damaged_generation_evidence_stops_before_any_additional_output() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        for damage in [
            "object",
            "object_mode",
            "payload",
            "payload_link",
            "journal_tail",
            "early_checkpoint",
        ] {
            let (temp, engine, server) = setup(
                vec![ScriptedCall::new("interviewer", &batch().to_string())],
                "generation-fixture",
            )
            .await;
            let root = temp.path().join("project");
            *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), 0));
            assert!(
                engine
                    .run(Command::RunRound {
                        scope: "vision".into()
                    })
                    .await
                    .is_err()
            );
            let pending = fs::read(root.join(".qboot/execution/publication.json")).unwrap();
            let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            let outputs = frozen["body"]["writes"].as_array().unwrap();
            let object = root.join(".qboot/knowledge/objects").join(
                frozen["body"]["generation"]["receipt"]["id"]
                    .as_str()
                    .unwrap(),
            );
            let payload = root.join(outputs[outputs.len() - 2]["payload"].as_str().unwrap());
            match damage {
                "object" => {
                    fs::remove_file(&object).unwrap();
                }
                "object_mode" => {
                    fs::set_permissions(&object, fs::Permissions::from_mode(0o644)).unwrap();
                }
                "payload" => {
                    fs::remove_file(&payload).unwrap();
                }
                "payload_link" => {
                    fs::remove_file(&payload).unwrap();
                    symlink(&object, &payload).unwrap();
                }
                "journal_tail" => {
                    fs::write(
                        root.join(".qboot/knowledge/generations.jsonl"),
                        b"foreign tail\n",
                    )
                    .unwrap();
                }
                _ => {
                    let cp = outputs.last().unwrap();
                    fs::write(
                        root.join(cp["path"].as_str().unwrap()),
                        cp["content"].as_str().unwrap(),
                    )
                    .unwrap();
                }
            }
            let before: Vec<_> = outputs
                .iter()
                .map(|w| fs::read(root.join(w["path"].as_str().unwrap())).ok())
                .collect();
            let intent = crate::execution::publication::round::Intent::load(&root)
                .unwrap()
                .unwrap();
            assert!(intent.apply(&root, |_| Ok(())).is_err(), "{damage}");
            for (output, original) in outputs.iter().zip(before) {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).ok(),
                    original,
                    "{damage} must preserve every destination"
                );
            }
            assert_eq!(
                fs::read(root.join(".qboot/execution/publication.json")).unwrap(),
                pending
            );
            assert_eq!(server.requests().len(), 1);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_empty_generation_and_a_decorated_contradiction_preserve_actual_producer_bytes() {
        let mut contradiction = batch();
        contradiction["contradictions"] = json!([{"between":["A-INTAKE-I6","A-INTAKE-I7"],"explanation":"The intake defaults need confirmation.","question":"Which deployment should the pilot use?","why":"Deployment determines the integration boundary.","proposed_default":"Local pilot","options":["Local pilot","Hosted pilot"],"recommendation_reason":"A local pilot keeps the initial deployment simple."}]);
        for batch in [
            json!({"questions":[],"contradictions":[],"coverage_view":[]}),
            contradiction,
        ] {
            let (temp, engine, server) = setup(
                vec![ScriptedCall::new("interviewer", &batch.to_string())],
                "generation-fixture",
            )
            .await;
            engine
                .run(Command::RunRound {
                    scope: "vision".into(),
                })
                .await
                .unwrap();
            let root = temp.path().join("project");
            let project = Project::load(&root).unwrap();
            let count = if batch["questions"].as_array().unwrap().is_empty() {
                0
            } else {
                2
            };
            assert_eq!(project.questions.items.len(), count);
            let journal =
                fs::read_to_string(root.join(".qboot/knowledge/generations.jsonl")).unwrap();
            let receipt: serde_json::Value = serde_json::from_str(journal.trim_end()).unwrap();
            assert_eq!(receipt["body"]["pairs"].as_object().unwrap().len(), count);
            if count > 0 {
                let row = project
                    .questions
                    .items
                    .iter()
                    .find(|q| q.origin == "contradiction")
                    .unwrap();
                let store = crate::knowledge::store::Store::open_read(&root).unwrap();
                let pair = store.generated_question_pair(&row.id, "vision").unwrap();
                assert!(pair.block().contains("(A-INTAKE-I6, A-INTAKE-I7)"));
                assert!(!pair.question().why.contains("(A-INTAKE-I6, A-INTAKE-I7)"));
                let round =
                    fs::read_to_string(root.join("docs/interview/vision/adhoc.md")).unwrap();
                assert_eq!(
                    crate::knowledge::generation::question_block_fragment(&round, &row.id).unwrap(),
                    pair.block()
                );
            }
            assert_eq!(server.requests().len(), 1);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn ordinary_projects_are_not_activated_and_copied_pairs_do_not_create_membership() {
        let (source, _engine, _) = generated().await;
        let source_root = source.path().join("project");
        let source_store = crate::knowledge::store::Store::open_read(&source_root).unwrap();
        let pair = source_store
            .generated_question_pair("Q-VIS-001", "vision")
            .unwrap();
        let (target, engine, _) = setup(vec![], "generation-fixture").await;
        let root = target.path().join("project");
        let mut store = crate::knowledge::store::Store::open_write(&root).unwrap();
        store.capture_question_pair(&pair).unwrap();
        drop(store);
        let source_project = Project::load(&source_root).unwrap();
        engine
            .write(
                QUESTIONS,
                crate::formats::stores::write(&source_project.questions).as_bytes(),
            )
            .unwrap();
        engine
            .write(
                "docs/interview/vision/round-01.md",
                &fs::read(source_root.join("docs/interview/vision/round-01.md")).unwrap(),
            )
            .unwrap();
        let store = crate::knowledge::store::Store::open_read(&root).unwrap();
        assert!(
            store
                .generated_question_pair("Q-VIS-001", "vision")
                .is_err(),
            "a copied immutable pair and registered row are not a committed operation"
        );
        assert_eq!(
            fs::read(root.join(".qboot/knowledge/generations.jsonl")).unwrap(),
            b""
        );
        let (ordinary, engine, server) = setup(
            vec![ScriptedCall::new("interviewer", &batch().to_string())],
            "[]",
        )
        .await;
        engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        let root = ordinary.path().join("project");
        assert!(!root.join(".qboot/knowledge/generations.json").exists());
        let project = Project::load(&root).unwrap();
        assert!(
            !project.questions.items[0]
                .extra
                .contains_key("generation_operation")
        );
        assert_eq!(server.requests().len(), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_valid_replacement_pair_cannot_borrow_an_older_operation() {
        let (temp, engine, _) = generated().await;
        let root = temp.path().join("project");
        let project = Project::load(&root).unwrap();
        let qid = &project.questions.items[0].id;
        let original = crate::knowledge::store::Store::open_read(&root)
            .unwrap()
            .generated_question_pair(qid, "vision")
            .unwrap();
        let round_path = "docs/interview/vision/round-01.md";
        let changed_round = fs::read_to_string(root.join(round_path))
            .unwrap()
            .replace("Why: This", "Why:  This");
        let replacement = crate::knowledge::generation::QuestionPairEvidence::from_round(
            original.question().clone(),
            original.answer_ref(),
            &changed_round,
        )
        .unwrap();
        assert_ne!(replacement.id(), original.id());
        let mut store = crate::knowledge::store::Store::open_write(&root).unwrap();
        store.capture_question_pair(&replacement).unwrap();
        drop(store);
        let mut questions = project.questions.clone();
        questions.items[0]
            .extra
            .insert("generation_pair".into(), replacement.id().into());
        engine
            .write(
                QUESTIONS,
                crate::formats::stores::write(&questions).as_bytes(),
            )
            .unwrap();
        engine.write(round_path, changed_round.as_bytes()).unwrap();
        let store = crate::knowledge::store::Store::open_read(&root).unwrap();
        assert!(
            store.generated_question_pair(qid, "vision").is_err(),
            "a valid pair with the same meaning and registered current block still needs membership in its own committed operation"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn resetting_a_journal_and_checkpoint_cannot_reinitialize_known_generation_history() {
        let (temp, _engine, _) = generated().await;
        let root = temp.path().join("project");
        let checkpoint = root.join(".qboot/knowledge/generations.json");
        let journal = root.join(".qboot/knowledge/generations.jsonl");
        fs::write(
            &checkpoint,
            crate::knowledge::store::generations::initial().unwrap(),
        )
        .unwrap();
        fs::write(&journal, "").unwrap();
        let before_state = fs::read(root.join(crate::project::STATE)).unwrap();
        let project = Project::load(&root).unwrap();
        assert!(
            crate::execution::publication::round::inputs(
                &project,
                "next-generation",
                "question_batch",
                "vision"
            )
            .is_err(),
            "reset private files must not create a new empty generation baseline before the next model call"
        );
        assert_eq!(
            fs::read(root.join(crate::project::STATE)).unwrap(),
            before_state
        );
        assert_eq!(fs::read(journal).unwrap(), b"");
        assert_eq!(
            fs::read(checkpoint).unwrap(),
            crate::knowledge::store::generations::initial()
                .unwrap()
                .as_bytes()
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn known_generation_head_is_required_and_reads_stay_on_the_held_project_root() {
        let (temp, engine, _) = generated().await;
        let root = temp.path().join("project");
        let state_path = root.join(crate::project::STATE);
        let original_state = fs::read(&state_path).unwrap();
        let project = Project::load(&root).unwrap();
        for key in ["question_generation_sequence", "question_generation_head"] {
            let mut state = project.state.clone();
            state.project.extra.remove(key);
            fs::write(&state_path, state.write()).unwrap();
            let current = Project::load(&root).unwrap();
            assert!(
                crate::execution::publication::round::inputs(
                    &current,
                    "another-generation",
                    "question_batch",
                    "vision"
                )
                .is_err(),
                "missing {key} must fail before author admission"
            );
            let store = crate::knowledge::store::Store::open_read(&root).unwrap();
            assert!(
                store
                    .generated_question_pair("Q-VIS-001", "vision")
                    .is_err()
            );
            fs::write(&state_path, &original_state).unwrap();
        }
        drop(engine);
        let store = crate::knowledge::store::Store::open_read(&root).unwrap();
        let original_pair = store
            .generated_question_pair("Q-VIS-001", "vision")
            .unwrap();
        fs::rename(&root, temp.path().join("retained-project")).unwrap();
        fs::create_dir_all(root.join("docs")).unwrap();
        fs::write(root.join(QUESTIONS), "foreign replacement root").unwrap();
        assert_eq!(
            store
                .generated_question_pair("Q-VIS-001", "vision")
                .unwrap(),
            original_pair
        );
        assert_eq!(
            fs::read_to_string(root.join(QUESTIONS)).unwrap(),
            "foreign replacement root"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn adding_a_contradiction_cannot_adopt_foreign_notes_in_an_existing_adhoc_round() {
        let mut question_batch = batch();
        question_batch["questions"] = json!([]);
        question_batch["contradictions"] = json!([{"between":["A-INTAKE-I6","A-INTAKE-I7"],"explanation":"The intake defaults need confirmation.","question":"Which deployment should the pilot use?","why":"Deployment determines the integration boundary.","proposed_default":"Local pilot","options":["Local pilot","Hosted pilot"],"recommendation_reason":"A local pilot keeps the initial deployment simple."}]);
        let (temp, engine, server) = setup(
            vec![ScriptedCall::new(
                "interviewer",
                &question_batch.to_string(),
            )],
            "generation-fixture",
        )
        .await;
        let root = temp.path().join("project");
        let adhoc = "docs/interview/vision/adhoc.md";
        let original =
            crate::formats::round::render("Vision", "vision", 0, "2026-11-07T12:00:00Z", &[]);
        engine.write(adhoc, original.as_bytes()).unwrap();
        let foreign = original + "\nOutside meeting note: awaiting operator clarification.\n";
        fs::write(root.join(adhoc), &foreign).unwrap();
        engine.run(Command::Reload).await.unwrap();
        let before = fs::read(root.join(QUESTIONS)).unwrap();
        let outcome = engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await;
        assert_eq!(server.requests().len(), 1);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
        assert!(
            outcome.is_err(),
            "question generation must not register outside whole-round bytes as a reviewed framework output: {outcome:?}"
        );
        assert_eq!(fs::read_to_string(root.join(adhoc)).unwrap(), foreign);
        assert_eq!(fs::read(root.join(QUESTIONS)).unwrap(), before);
        assert!(!crate::execution::publication::pending(&root));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_oversized_read_population_cannot_leave_a_round_permanently_pending() {
        let (temp, engine, server) = setup(
            vec![ScriptedCall::new("interviewer", &batch().to_string())],
            "[]",
        )
        .await;
        let root = temp.path().join("project");
        let filler = "Existing retained framework reference.\n".repeat(14_000);
        for n in 0..24 {
            engine
                .write(&format!("docs/budget-reference-{n}.md"), filler.as_bytes())
                .unwrap();
        }
        engine.run(Command::Reload).await.unwrap();
        let project = Project::load(&root).unwrap();
        assert_eq!(
            project
                .hashes
                .keys()
                .filter(|p| p.starts_with("docs/budget-reference-"))
                .count(),
            24
        );
        let before = fs::read(root.join(QUESTIONS)).unwrap();
        let outcome = engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await;
        assert_eq!(server.requests().len(), 1);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
        assert!(
            !crate::execution::publication::pending(&root),
            "an operation that cannot finish within its read budget must be refused before installing recovery or writing any canonical output: {outcome:?}"
        );
        if outcome.is_err() {
            assert_eq!(fs::read(root.join(QUESTIONS)).unwrap(), before);
            assert!(!root.join("docs/interview/vision/round-01.md").exists());
        }
    }

    #[test]
    fn a_real_legacy_over_budget_intent_recovers_without_repeating_completed_writes() {
        let archive = include_bytes!(
            "../../../../handover/work-in-progress/question-publication-budget-continuation/portable-legacy-over-budget-round.tar.gz"
        );
        assert_eq!(
            crate::hash::sha256_hex(archive),
            "41bd5e0e9924d993aee8b3cc67b6117ef0cecbc15cc5f013af923545a8d2d071"
        );
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("legacy.tar.gz");
        fs::write(&path, archive).unwrap();
        assert!(
            std::process::Command::new("tar")
                .arg("-xzf")
                .arg(&path)
                .arg("-C")
                .arg(temp.path())
                .status()
                .unwrap()
                .success()
        );
        let root = temp.path().join("project");
        let pending = fs::read(root.join(".qboot/execution/publication.json")).unwrap();
        let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
        assert!(crate::execution::publication::pending(&root));
        // No model is attached: only the recorded transition may be resumed.
        drop(Engine::open(&root, false).unwrap());
        assert!(!crate::execution::publication::pending(&root));
        for output in frozen["body"]["writes"].as_array().unwrap() {
            assert_eq!(
                fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                output["content"].as_str().unwrap().as_bytes()
            );
        }
        let project = Project::load(&root).unwrap();
        assert_eq!(project.state.get(Layer::Vision).rounds, 1);
        assert_eq!(project.questions.items.len(), 1);
    }

    fn analysis_value() -> serde_json::Value {
        json!({"new_requirements":[{"key":"tmp:1","text":"The coordinator sends invitations.","sources":["Q-VIS-001"]}],"superseded":[],"assumptions":[],"retired":[],"category_updates":[{"category":"actors","status":"confirmed","evidence":["tmp:1"]}],"contradictions":[{"between":["A-INTAKE-I6","A-INTAKE-I7"],"explanation":"The intake defaults need confirmation.","question":"Which deployment should the pilot use?","why":"Deployment determines the integration boundary.","proposed_default":"Local pilot","options":["Local pilot","Hosted pilot"],"recommendation_reason":"A local pilot keeps the initial deployment simple."}]})
    }
    async fn ready_analysis(
        analysis: serde_json::Value,
    ) -> (tempfile::TempDir, Engine, MockServer) {
        let (temp, engine, server) = setup(
            vec![
                ScriptedCall::new("interviewer", &batch().to_string()),
                ScriptedCall::new("answer-analyst", &analysis.to_string()),
            ],
            "generation-fixture",
        )
        .await;
        let root = temp.path().join("project");
        let config = fs::read_to_string(root.join("qboot.toml")).unwrap() + "\nanalysis=[]\n";
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        engine
            .run(Command::SetAnswer {
                scope: "vision".into(),
                qid: "Q-VIS-001".into(),
                answer: "1".into(),
            })
            .await
            .unwrap();
        (temp, engine, server)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_analysis_contradiction_records_its_actual_reviewed_generation() {
        let (temp, engine, server) = ready_analysis(analysis_value()).await;
        let root = temp.path().join("project");
        let original_pair = crate::knowledge::store::Store::open_read(&root)
            .unwrap()
            .generated_question_pair("Q-VIS-001", "vision")
            .unwrap();
        let outcome = engine
            .run(Command::IngestAnswers {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        assert!(matches!(outcome, crate::engine::Outcome::Analysed { .. }));
        assert_eq!(server.requests().len(), 2);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
        let project = Project::load(&root).unwrap();
        let q = project
            .questions
            .items
            .iter()
            .find(|q| q.id == "Q-VIS-002")
            .unwrap();
        assert!(
            q.extra
                .get("generation_operation")
                .and_then(toml::Value::as_str)
                .is_some(),
            "a genuine analysis-produced question must bind its actual accepted review operation"
        );
        let store = crate::knowledge::store::Store::open_read(&root).unwrap();
        assert_eq!(
            store
                .generated_question_pair("Q-VIS-001", "vision")
                .unwrap(),
            original_pair
        );
        let new_pair = store
            .generated_question_pair("Q-VIS-002", "vision")
            .unwrap();
        assert_eq!(
            new_pair.question().text,
            "Which deployment should the pilot use?"
        );
        assert!(new_pair.block().contains("(A-INTAKE-I6, A-INTAKE-I7)"));
        let checkpoint: serde_json::Value = serde_json::from_slice(
            &fs::read(root.join(".qboot/knowledge/generations.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(checkpoint["sequence"], 2);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn analysis_question_publication_recovers_every_output_with_its_real_review() {
        for point in 0..=16 {
            let (temp, engine, server) = ready_analysis(analysis_value()).await;
            let root = temp.path().join("project");
            let original_pair = crate::knowledge::store::Store::open_read(&root)
                .unwrap()
                .generated_question_pair("Q-VIS-001", "vision")
                .unwrap();
            *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), point));
            assert!(
                engine
                    .run(Command::IngestAnswers {
                        scope: "vision".into()
                    })
                    .await
                    .is_err()
            );
            let pending = fs::read(root.join(".qboot/execution/publication.json")).unwrap();
            let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            let outputs = frozen["body"]["writes"].as_array().unwrap();
            assert_eq!(outputs.len(), 15);
            assert_eq!(frozen["body"]["review"]["kind"], "answer_analysis");
            drop(Engine::open(&root, true).unwrap());
            assert_eq!(
                fs::read(root.join(".qboot/execution/publication.json")).unwrap(),
                pending
            );
            drop(engine);
            drop(Engine::open(&root, false).unwrap());
            assert!(!crate::execution::publication::pending(&root));
            for output in outputs {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                    output["content"].as_str().unwrap().as_bytes()
                );
            }
            let store = crate::knowledge::store::Store::open_read(&root).unwrap();
            assert_eq!(
                store
                    .generated_question_pair("Q-VIS-001", "vision")
                    .unwrap(),
                original_pair
            );
            let new_pair = store
                .generated_question_pair("Q-VIS-002", "vision")
                .unwrap();
            assert_eq!(
                new_pair.question().text,
                "Which deployment should the pilot use?"
            );
            assert_eq!(server.requests().len(), 2);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_historical_analysis_retry_preserves_later_answers_and_its_original_summary() {
        let value = analysis_value();
        let (temp, engine, server) = ready_analysis(value.clone()).await;
        let root = temp.path().join("project");
        let original = engine
            .run(Command::IngestAnswers {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        let project = Project::load(&root).unwrap();
        let row = project
            .questions
            .items
            .iter()
            .find(|q| q.id == "Q-VIS-002")
            .unwrap();
        let run = row.extra["generation_operation"].as_str().unwrap();
        let ledger: crate::review::Ledger = toml::from_str(
            &fs::read_to_string(root.join(crate::review::ledger_path(run))).unwrap(),
        )
        .unwrap();
        engine
            .run(Command::SetAnswer {
                scope: "vision".into(),
                qid: row.id.clone(),
                answer: "2".into(),
            })
            .await
            .unwrap();
        let paths = [
            QUESTIONS,
            crate::project::IDS,
            crate::project::STATE,
            "docs/interview/vision/adhoc.md",
            "docs/requirements.toml",
            ".qboot/knowledge/generations.jsonl",
            ".qboot/knowledge/generations.json",
        ];
        let before: Vec<_> = paths
            .iter()
            .map(|p| fs::read(root.join(p)).unwrap())
            .collect();
        let retried = engine
            .publish_reviewed_analysis(value, ledger, None)
            .unwrap();
        assert_eq!(
            serde_json::to_value(retried).unwrap(),
            serde_json::to_value(original).unwrap()
        );
        for (path, bytes) in paths.iter().zip(before) {
            assert_eq!(fs::read(root.join(path)).unwrap(), bytes);
        }
        assert_eq!(server.requests().len(), 2);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_analysis_with_no_new_questions_commits_no_placeholder_pairs() {
        let mut value = analysis_value();
        value["contradictions"] = json!([]);
        let (temp, engine, server) = ready_analysis(value).await;
        let root = temp.path().join("project");
        let original = crate::knowledge::store::Store::open_read(&root)
            .unwrap()
            .generated_question_pair("Q-VIS-001", "vision")
            .unwrap();
        let outcome = engine
            .run(Command::IngestAnswers {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        assert!(
            matches!(outcome,crate::engine::Outcome::Analysed {summary} if summary.contradictions.is_empty() && summary.requirements.len()==1)
        );
        let project = Project::load(&root).unwrap();
        assert_eq!(project.questions.items.len(), 1);
        assert_eq!(project.state.get(Layer::Vision).rounds, 1);
        let journal = fs::read_to_string(root.join(".qboot/knowledge/generations.jsonl")).unwrap();
        let receipt: serde_json::Value =
            serde_json::from_str(journal.lines().last().unwrap()).unwrap();
        assert_eq!(receipt["body"]["review_kind"], "answer_analysis");
        assert!(receipt["body"]["pairs"].as_object().unwrap().is_empty());
        assert_eq!(
            crate::knowledge::store::Store::open_read(&root)
                .unwrap()
                .generated_question_pair("Q-VIS-001", "vision")
                .unwrap(),
            original
        );
        assert_eq!(server.requests().len(), 2);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn analysis_of_a_real_adhoc_question_does_not_invent_a_numbered_round() {
        let mut value = analysis_value();
        value["contradictions"] = json!([]);
        let (temp, engine, server) = setup(
            vec![ScriptedCall::new("answer-analyst", &value.to_string())],
            "generation-fixture",
        )
        .await;
        let root = temp.path().join("project");
        let config = fs::read_to_string(root.join("qboot.toml")).unwrap() + "\nanalysis=[]\n";
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        // Use the existing genuine playback producer. It has not yet been
        // routed through generation publication: its old row must remain
        // unbound, rather than receive a fabricated generation receipt.
        let mut project = Project::load(&root).unwrap();
        let mut ids = project.ids.clone();
        let mut changes = crate::interview::Changes::default();
        crate::playback::add_questions(
            &mut project,
            &mut ids,
            "vision",
            &[crate::playback::DiagramNewQuestion {
                key: "tmp:1".into(),
                category: "actors".into(),
                question: "Who sends invitations?".into(),
                why: "This determines responsibility.".into(),
                recommendation_reason: "Coordinators manage invitations.".into(),
                proposed_default: "Coordinator".into(),
                options: vec!["Coordinator".into(), "Pilot user".into()],
            }],
            "playback",
            "2026-11-07T12:00:00Z",
            &mut changes,
        );
        engine.apply(&changes).unwrap();
        engine.run(Command::Reload).await.unwrap();
        engine
            .run(Command::SetAnswer {
                scope: "vision".into(),
                qid: "Q-VIS-001".into(),
                answer: "1".into(),
            })
            .await
            .unwrap();
        let outcome = engine
            .run(Command::IngestAnswers {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        assert!(
            matches!(outcome,crate::engine::Outcome::Analysed {summary} if summary.round==0 && summary.requirements.len()==1)
        );
        let project = Project::load(&root).unwrap();
        assert_eq!(project.state.get(Layer::Vision).rounds, 0);
        assert!(!root.join("docs/interview/vision/round-00.md").exists());
        assert!(!root.join("docs/interview/vision/round-01.md").exists());
        assert!(
            !project.questions.items[0]
                .extra
                .contains_key("generation_operation")
        );
        let store = crate::knowledge::store::Store::open_read(&root).unwrap();
        assert!(
            store
                .generated_question_pair("Q-VIS-001", "vision")
                .is_err()
        );
        assert_eq!(server.requests().len(), 1);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_explicit_analysis_override_publishes_its_actual_review_and_repaired_summary() {
        let value = analysis_value();
        let mut repaired = value.clone();
        repaired["new_requirements"][0]["text"] =
            json!("The coordinator sends invitations for the pilot.");
        let critique=json!({"lens":"contradiction","findings":[{"severity":"blocking","claim":"Responsibility needs another wording review.","evidence":{"kind":"contradiction","excerpt":"The coordinator sends invitations","against":"Which deployment should the pilot use?"},"fix":"Settle the invitation wording."}]}).to_string();
        let (temp, engine, server) = setup(
            vec![
                ScriptedCall::new("interviewer", &batch().to_string()),
                ScriptedCall::new("answer-analyst", &value.to_string()),
                ScriptedCall::new("reviewer", &critique),
                ScriptedCall::new("repairer", &repaired.to_string()),
                ScriptedCall::new("reviewer", &critique),
            ],
            "generation-fixture",
        )
        .await;
        let root = temp.path().join("project");
        let config = fs::read_to_string(root.join("qboot.toml")).unwrap()
            + "\nanalysis=[\"contradiction\"]\n";
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        engine
            .run(Command::SetAnswer {
                scope: "vision".into(),
                qid: "Q-VIS-001".into(),
                answer: "1".into(),
            })
            .await
            .unwrap();
        let result = engine
            .run(Command::IngestAnswers {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        let crate::engine::Outcome::Escalated { run_id, .. } = result else {
            panic!("expected an actual critique-only escalation: {result:?}")
        };
        let result = engine
            .run(Command::ResolveEscalation {
                run_id: run_id.clone(),
                action: crate::conduct::EscalationAction::AcceptOverride {
                    reason: "The invitation wording is sufficient for the pilot.".into(),
                },
            })
            .await
            .unwrap();
        assert!(
            matches!(result,crate::engine::Outcome::Analysed {summary} if summary.requirements[0].text=="The coordinator sends invitations for the pilot.")
        );
        let project = Project::load(&root).unwrap();
        assert_eq!(
            project.state.review["docs/interview/vision/round-01.md#analysis"].status,
            crate::review::ReviewStatus::Overridden
        );
        let row = project
            .questions
            .items
            .iter()
            .find(|q| q.id == "Q-VIS-002")
            .unwrap();
        assert_eq!(
            row.extra["generation_operation"].as_str(),
            Some(run_id.as_str())
        );
        assert!(
            crate::knowledge::store::Store::open_read(&root)
                .unwrap()
                .generated_question_pair(&row.id, "vision")
                .is_ok()
        );
        assert_eq!(server.requests().len(), 5);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    fn framed_value() -> serde_json::Value {
        json!({"question":"What should invitations do while offline?","why":"This decides offline invitation behaviour.","recommendation_reason":"Waiting keeps delivery within the pilot's existing email boundary.","proposed_default":"Wait for a connection","options":["Wait for a connection","Refuse invitations while offline"]})
    }

    async fn ready_framing() -> (tempfile::TempDir, Engine, MockServer, Command) {
        let critique=json!({"lens":"contradiction","findings":[{"severity":"major","claim":"Invitation behaviour needs clarification.","evidence":{"kind":"contradiction","excerpt":"The coordinator sends invitations","against":"Which deployment should the pilot use?"},"fix":"Clarify offline invitations."}]}).to_string();
        let (temp, engine, server) = setup(
            vec![
                ScriptedCall::new("interviewer", &batch().to_string()),
                ScriptedCall::new("answer-analyst", &analysis_value().to_string()),
                ScriptedCall::new("reviewer", &critique),
                ScriptedCall::new("question-framer", &framed_value().to_string()),
                ScriptedCall::new(
                    "reviewer",
                    &json!({"lens":"faithfulness","findings":[]}).to_string(),
                ),
                ScriptedCall::new(
                    "reviewer",
                    &json!({"lens":"prose","findings":[]}).to_string(),
                ),
            ],
            "generation-fixture",
        )
        .await;
        let root = temp.path().join("project");
        let config = fs::read_to_string(root.join("qboot.toml")).unwrap()
            + "\nanalysis=[\"contradiction\"]\n";
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        engine
            .run(Command::SetAnswer {
                scope: "vision".into(),
                qid: "Q-VIS-001".into(),
                answer: "1".into(),
            })
            .await
            .unwrap();
        engine
            .run(Command::IngestAnswers {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        let artifact = "docs/interview/vision/round-01.md#analysis";
        let panel = crate::review::panel(&Project::load(&root).unwrap(), artifact).unwrap();
        assert_eq!(panel.findings.len(), 1);
        assert!(panel.findings[0].verified());
        let command = Command::AskFinding {
            layer: Layer::Vision,
            finding: 0,
            artifact: Some(artifact.into()),
            expected_run_id: panel.run_id,
            expected_finding: Box::new(panel.findings[0].clone()),
        };
        (temp, engine, server, command)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_framed_finding_records_its_actual_reviewed_generation() {
        let (temp, engine, server, command) = ready_framing().await;
        engine.run(command).await.unwrap();
        let root = temp.path().join("project");
        let project = Project::load(&root).unwrap();
        let q = project
            .questions
            .items
            .iter()
            .find(|q| q.origin == "review")
            .unwrap();
        assert!(
            q.extra.contains_key("generation_operation"),
            "a reviewed finding question needs its genuine framing operation, not only a copied pair"
        );
        let pair = crate::knowledge::store::Store::open_read(&root)
            .unwrap()
            .generated_question_pair(&q.id, "vision")
            .unwrap();
        assert_eq!(
            pair.question().text,
            "What should invitations do while offline?"
        );
        assert_eq!(project.state.get(Layer::Vision).rounds, 1);
        assert_eq!(server.requests().len(), 6);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn framed_question_publication_recovers_every_output_and_retained_candidate() {
        for point in 0..=11 {
            let (temp, engine, server, command) = ready_framing().await;
            let root = temp.path().join("project");
            let source=Project::load(&root).unwrap().state.review["docs/interview/vision/round-01.md#analysis"].run_id.clone();
            let source_path = crate::review::ledger_path(&source);
            let source_bytes = fs::read(root.join(&source_path)).unwrap();
            let store = crate::knowledge::store::Store::open_read(&root).unwrap();
            let previous = store
                .generated_question_pair("Q-VIS-002", "vision")
                .unwrap();
            *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), point));
            assert!(
                engine.run(command).await.is_err(),
                "point {point} must interrupt"
            );
            let pending = fs::read(root.join(".qboot/execution/publication.json")).unwrap();
            let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            assert_eq!(frozen["body"]["review"]["kind"], "question_framing");
            let outputs = frozen["body"]["writes"].as_array().unwrap();
            assert_eq!(outputs.len(), 10);
            let readonly = Engine::open(&root, true).unwrap();
            assert_eq!(
                fs::read(root.join(".qboot/execution/publication.json")).unwrap(),
                pending
            );
            drop(readonly);
            drop(engine);
            let reopened = Engine::open(&root, false).unwrap();
            assert!(!crate::execution::publication::pending(&root));
            for output in outputs {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                    output["content"].as_str().unwrap().as_bytes(),
                    "point {point}"
                );
            }
            assert_eq!(fs::read(root.join(&source_path)).unwrap(), source_bytes);
            assert_eq!(
                store
                    .generated_question_pair("Q-VIS-002", "vision")
                    .unwrap(),
                previous
            );
            let project = Project::load(&root).unwrap();
            let q = project
                .questions
                .items
                .iter()
                .find(|q| q.origin == "review")
                .unwrap();
            assert!(store.generated_question_pair(&q.id, "vision").is_ok());
            let run = q.extra["generation_operation"].as_str().unwrap();
            let ledger: crate::review::Ledger = toml::from_str(
                &fs::read_to_string(root.join(crate::review::ledger_path(run))).unwrap(),
            )
            .unwrap();
            let candidate = crate::review::pending_path(run);
            let actual = crate::fsio::confined::inspect(&root, &candidate, 1024 * 1024)
                .unwrap()
                .unwrap();
            assert_eq!(
                ledger.metadata_inputs[&candidate],
                crate::execution::publication::metadata_token(&actual)
            );
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&actual.bytes).unwrap(),
                framed_value()
            );
            assert_eq!(server.requests().len(), 6);
            assert_eq!(server.remaining(), 0);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
            drop(reopened);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_historical_framing_retry_preserves_later_answers_and_does_not_reframe() {
        let (temp, engine, server, command) = ready_framing().await;
        engine.run(command).await.unwrap();
        let root = temp.path().join("project");
        let project = Project::load(&root).unwrap();
        let q = project
            .questions
            .items
            .iter()
            .find(|q| q.origin == "review")
            .unwrap();
        let run = q.extra["generation_operation"].as_str().unwrap();
        let ledger: crate::review::Ledger = toml::from_str(
            &fs::read_to_string(root.join(crate::review::ledger_path(run))).unwrap(),
        )
        .unwrap();
        engine
            .run(Command::SetAnswer {
                scope: "vision".into(),
                qid: q.id.clone(),
                answer: "2".into(),
            })
            .await
            .unwrap();
        let paths = [
            QUESTIONS.to_string(),
            crate::project::IDS.to_string(),
            crate::project::STATE.to_string(),
            crate::interview::adhoc_path("vision"),
            crate::review::ledger_path(run),
            crate::knowledge::store::generations::JOURNAL.to_string(),
        ];
        let before: Vec<_> = paths
            .iter()
            .map(|p| fs::read(root.join(p)).unwrap())
            .collect();
        let outcome = engine
            .accepted(
                crate::conduct::Kind::QuestionFraming,
                "vision",
                framed_value(),
                ledger,
                None,
            )
            .unwrap();
        assert!(matches!(outcome, crate::engine::Outcome::Done));
        for (path, bytes) in paths.iter().zip(before) {
            assert_eq!(fs::read(root.join(path)).unwrap(), bytes, "{path}");
        }
        assert_eq!(server.requests().len(), 6);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn changed_framing_source_evidence_blocks_every_remaining_publication_write() {
        let (temp, engine, server, command) = ready_framing().await;
        let root = temp.path().join("project");
        *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), 0));
        assert!(engine.run(command).await.is_err());
        let pending_path = root.join(".qboot/execution/publication.json");
        let bytes = fs::read(&pending_path).unwrap();
        let frozen: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let outputs = frozen["body"]["writes"].as_array().unwrap();
        let before: Vec<_> = outputs
            .iter()
            .map(|w| fs::read(root.join(w["path"].as_str().unwrap())).ok())
            .collect();
        let project = Project::load(&root).unwrap();
        let run = &project.state.review["docs/interview/vision/round-01.md#analysis"].run_id;
        let path = root.join(crate::review::ledger_path(run));
        let changed = fs::read_to_string(&path).unwrap() + "\n# Outside evidence change\n";
        fs::write(&path, &changed).unwrap();
        let intent = crate::execution::publication::round::Intent::load(&root)
            .unwrap()
            .unwrap();
        assert!(intent.apply(&root, |_| Ok(())).is_err());
        for (output, original) in outputs.iter().zip(before) {
            assert_eq!(
                fs::read(root.join(output["path"].as_str().unwrap())).ok(),
                original
            );
        }
        assert_eq!(fs::read(&pending_path).unwrap(), bytes);
        assert_eq!(fs::read_to_string(path).unwrap(), changed);
        assert_eq!(server.requests().len(), 6);
    }

    fn playback_value() -> serde_json::Value {
        json!({"diagrams":[{"name":"context","kind":"graph","title":"Invitation context","graph":{"direction":"LR","nodes":[{"id":"coordinator","label":"Coordinator","kind":"actor","tags":["R-VIS-001"]},{"id":"application","label":"Pilot application","kind":"system","tags":["R-VIS-001","?tmp:1"]}],"edges":[{"id":"invites","from":"coordinator","to":"application","label":"sends invitations","tags":["R-VIS-001"]}]}}],"new_questions":[{"key":"tmp:1","category":"actors","question":"Who can cancel an invitation?","why":"Cancellation requires a clear owner.","recommendation_reason":"The coordinator already manages invitations.","proposed_default":"Coordinator","options":["Coordinator","Pilot user"]}],"not_drawn":[]})
    }

    async fn ready_playback(
        value: serde_json::Value,
        more: Vec<ScriptedCall>,
    ) -> (tempfile::TempDir, Engine, MockServer) {
        let mut analysis = analysis_value();
        analysis["contradictions"] = json!([]);
        let mut calls = vec![
            ScriptedCall::new("interviewer", &batch().to_string()),
            ScriptedCall::new("answer-analyst", &analysis.to_string()),
            ScriptedCall::new("playback", &value.to_string()),
        ];
        calls.extend(more);
        let (temp, engine, server) = setup(calls, "generation-fixture").await;
        let root = temp.path().join("project");
        let config =
            fs::read_to_string(root.join("qboot.toml")).unwrap() + "\nanalysis=[]\ndiagrams=[]\n";
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        engine
            .run(Command::SetAnswer {
                scope: "vision".into(),
                qid: "Q-VIS-001".into(),
                answer: "1".into(),
            })
            .await
            .unwrap();
        engine
            .run(Command::IngestAnswers {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        engine
            .run(Command::CloseInterview {
                layer: Layer::Vision,
                reason: Some("Architecture will settle the remaining category details.".into()),
            })
            .await
            .unwrap();
        (temp, engine, server)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_playback_question_records_its_actual_reviewed_generation() {
        let (temp, engine, server) = ready_playback(playback_value(), vec![]).await;
        let root = temp.path().join("project");
        let outcome = engine
            .run(Command::Playback {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        assert!(matches!(outcome, crate::engine::Outcome::Drawn { .. }));
        assert_eq!(server.requests().len(), 3);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
        let project = Project::load(&root).unwrap();
        let q = project
            .questions
            .items
            .iter()
            .find(|q| q.origin == "playback")
            .unwrap();
        assert!(
            q.extra.contains_key("generation_operation"),
            "a genuine playback question must bind its actual reviewed diagram operation"
        );
        assert!(
            crate::knowledge::store::Store::open_read(&root)
                .unwrap()
                .generated_question_pair(&q.id, "vision")
                .is_ok()
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn playback_generation_recovers_every_output_without_redrawing() {
        for point in 0..=13 {
            let (temp, engine, server) = ready_playback(playback_value(), vec![]).await;
            let root = temp.path().join("project");
            let store = crate::knowledge::store::Store::open_read(&root).unwrap();
            let old = store
                .generated_question_pair("Q-VIS-001", "vision")
                .unwrap();
            *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), point));
            assert!(
                engine
                    .run(Command::Playback {
                        layer: Layer::Vision
                    })
                    .await
                    .is_err()
            );
            let pending = fs::read(root.join(".qboot/execution/publication.json")).unwrap();
            let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            let outputs = frozen["body"]["writes"].as_array().unwrap();
            assert_eq!(outputs.len(), 12);
            let readonly = Engine::open(&root, true).unwrap();
            assert_eq!(
                fs::read(root.join(".qboot/execution/publication.json")).unwrap(),
                pending
            );
            drop(readonly);
            drop(engine);
            let recovered = Engine::open(&root, false).unwrap();
            for output in outputs {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                    output["content"].as_str().unwrap().as_bytes()
                );
            }
            assert!(!crate::execution::publication::pending(&root));
            assert_eq!(
                store
                    .generated_question_pair("Q-VIS-001", "vision")
                    .unwrap(),
                old
            );
            assert!(store.generated_question_pair("Q-VIS-002", "vision").is_ok());
            assert_eq!(server.requests().len(), 3);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
            drop(recovered);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn playback_with_no_questions_commits_no_placeholder_pairs() {
        let mut value = playback_value();
        value["new_questions"] = json!([]);
        value["diagrams"][0]["graph"]["nodes"][1]["tags"] = json!(["R-VIS-001"]);
        let (temp, engine, server) = ready_playback(value, vec![]).await;
        let outcome = engine
            .run(Command::Playback {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        assert!(
            matches!(outcome,crate::engine::Outcome::Drawn{questions,..} if questions.is_empty())
        );
        let root = temp.path().join("project");
        assert_eq!(Project::load(&root).unwrap().questions.items.len(), 1);
        assert!(
            crate::knowledge::store::Store::open_read(&root)
                .unwrap()
                .generated_question_pair("Q-VIS-001", "vision")
                .is_ok()
        );
        assert_eq!(server.requests().len(), 3);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn playback_retry_preserves_later_answers_and_its_original_outcome() {
        let value = playback_value();
        let (temp, engine, server) = ready_playback(value.clone(), vec![]).await;
        engine
            .run(Command::Playback {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        let root = temp.path().join("project");
        let project = Project::load(&root).unwrap();
        let run = &project.state.review["docs/diagrams/vision"].run_id;
        let ledger: crate::review::Ledger = toml::from_str(
            &fs::read_to_string(root.join(crate::review::ledger_path(run))).unwrap(),
        )
        .unwrap();
        engine
            .run(Command::SetAnswer {
                scope: "vision".into(),
                qid: "Q-VIS-002".into(),
                answer: "2".into(),
            })
            .await
            .unwrap();
        let paths = [
            QUESTIONS.to_string(),
            crate::project::IDS.to_string(),
            crate::project::STATE.to_string(),
            crate::interview::adhoc_path("vision"),
            "docs/diagrams/vision/context.json".into(),
        ];
        let before: Vec<_> = paths
            .iter()
            .map(|p| fs::read(root.join(p)).unwrap())
            .collect();
        let outcome = engine
            .accepted(
                crate::conduct::Kind::DiagramSet,
                "vision",
                value,
                ledger,
                None,
            )
            .unwrap();
        assert!(
            matches!(outcome,crate::engine::Outcome::Drawn{diagrams,questions} if diagrams==vec!["context"] && questions==vec!["Q-VIS-002"])
        );
        for (path, original) in paths.iter().zip(before) {
            assert_eq!(fs::read(root.join(path)).unwrap(), original);
        }
        assert_eq!(server.requests().len(), 3);
    }

    fn redraw_value() -> serde_json::Value {
        let mut value = playback_value();
        value["new_questions"] = json!([]);
        value["diagrams"][0]["graph"]["nodes"][1]["tags"] = json!(["R-VIS-001"]);
        value["diagrams"][0]["graph"]["nodes"][1]["label"] = json!("Pilot invitation application");
        value
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_retained_diagram_redraw_recovers_its_history_and_notes() {
        for point in 0..=12 {
            let next = redraw_value();
            let (temp, engine, server) = ready_playback(
                playback_value(),
                vec![ScriptedCall::new("playback", &next.to_string())],
            )
            .await;
            engine
                .run(Command::Playback {
                    layer: Layer::Vision,
                })
                .await
                .unwrap();
            engine
                .run(Command::MarkDiagram {
                    layer: Layer::Vision,
                    diagram: "context".into(),
                    element: "node:application".into(),
                    note: "Use the invitation application name.".into(),
                })
                .await
                .unwrap();
            let root = temp.path().join("project");
            let original = fs::read(root.join("docs/diagrams/vision/context.json")).unwrap();
            let store = crate::knowledge::store::Store::open_read(&root).unwrap();
            let pair = store
                .generated_question_pair("Q-VIS-002", "vision")
                .unwrap();
            *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), point));
            assert!(
                engine
                    .run(Command::Redraw {
                        layer: Layer::Vision
                    })
                    .await
                    .is_err()
            );
            let pending = fs::read(root.join(".qboot/execution/publication.json")).unwrap();
            let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            let outputs = frozen["body"]["writes"].as_array().unwrap();
            assert_eq!(outputs.len(), 11);
            drop(engine);
            let recovered = Engine::open(&root, false).unwrap();
            for output in outputs {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                    output["content"].as_str().unwrap().as_bytes()
                );
            }
            assert_eq!(
                fs::read(root.join(".qboot/diagrams/vision/context.v1.json")).unwrap(),
                original
            );
            let notes: crate::formats::stores::Notes = toml::from_str(
                &fs::read_to_string(root.join("docs/diagrams/vision/context.notes.toml")).unwrap(),
            )
            .unwrap();
            assert_eq!(notes.items[0].resolved_in_version, 2);
            assert_eq!(
                store
                    .generated_question_pair("Q-VIS-002", "vision")
                    .unwrap(),
                pair
            );
            assert_eq!(server.requests().len(), 4);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
            drop(recovered);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn dropped_diagrams_commit_with_their_exact_retained_predecessors() {
        let next = redraw_value();
        let mut first = playback_value();
        let mut optional = first["diagrams"][0].clone();
        optional["name"] = json!("invitation");
        first["diagrams"].as_array_mut().unwrap().push(optional);
        let (temp, engine, server) = ready_playback(
            first,
            vec![ScriptedCall::new("playback", &next.to_string())],
        )
        .await;
        engine
            .run(Command::Playback {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        let root = temp.path().join("project");
        let originals: Vec<_> = ["context", "invitation"]
            .iter()
            .map(|name| fs::read(root.join(format!("docs/diagrams/vision/{name}.json"))).unwrap())
            .collect();
        let outcome = engine
            .run(Command::Redraw {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        assert!(
            matches!(outcome,crate::engine::Outcome::Drawn{diagrams,..} if diagrams==vec!["context"])
        );
        for (name, original) in ["context", "invitation"].iter().zip(originals) {
            assert_eq!(
                fs::read(root.join(format!(".qboot/diagrams/vision/{name}.v1.json"))).unwrap(),
                original
            );
        }
        assert!(!root.join("docs/diagrams/vision/invitation.json").exists());
        assert!(!root.join("docs/diagrams/vision/invitation.txt").exists());
        assert!(!crate::execution::publication::pending(&root));
        let project = Project::load(&root).unwrap();
        assert!(
            project
                .state
                .project
                .artifact_removals
                .contains("docs/diagrams/vision/invitation.json")
        );
        assert!(
            !project
                .state
                .project
                .artifact_writes
                .contains_key("docs/diagrams/vision/invitation.json")
        );
        let run = &project.state.review["docs/diagrams/vision"].run_id;
        let ledger: crate::review::Ledger = toml::from_str(
            &fs::read_to_string(root.join(crate::review::ledger_path(run))).unwrap(),
        )
        .unwrap();
        assert_eq!(
            ledger.removed_outputs,
            vec![
                "docs/diagrams/vision/invitation.json",
                "docs/diagrams/vision/invitation.txt"
            ]
        );
        assert_eq!(server.requests().len(), 4);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn existing_foreign_diagram_history_refuses_before_the_redraw_model_call() {
        let next = redraw_value();
        let (temp, engine, server) = ready_playback(
            playback_value(),
            vec![ScriptedCall::new("playback", &next.to_string())],
        )
        .await;
        engine
            .run(Command::Playback {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        let root = temp.path().join("project");
        let path = root.join(".qboot/diagrams/vision/context.v1.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let foreign = b"outside retained history\n";
        fs::write(&path, foreign).unwrap();
        let original = fs::read(root.join("docs/diagrams/vision/context.json")).unwrap();
        let error = engine
            .run(Command::Redraw {
                layer: Layer::Vision,
            })
            .await
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("history destination already exists"),
            "{error}"
        );
        assert_eq!(server.requests().len(), 3);
        assert_eq!(server.remaining(), 1);
        assert_eq!(fs::read(path).unwrap(), foreign);
        assert_eq!(
            fs::read(root.join("docs/diagrams/vision/context.json")).unwrap(),
            original
        );
        assert!(!crate::execution::publication::pending(&root));
    }

    async fn ready_dropped_playback() -> (tempfile::TempDir, Engine, MockServer) {
        let next = redraw_value();
        let mut first = playback_value();
        let mut optional = first["diagrams"][0].clone();
        optional["name"] = json!("invitation");
        first["diagrams"].as_array_mut().unwrap().push(optional);
        let (temp, engine, server) = ready_playback(
            first,
            vec![ScriptedCall::new("playback", &next.to_string())],
        )
        .await;
        engine
            .run(Command::Playback {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        (temp, engine, server)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn diagram_removals_recover_every_write_delete_and_checkpoint_boundary() {
        for point in 0..=14 {
            let (temp, engine, server) = ready_dropped_playback().await;
            let root = temp.path().join("project");
            let store = crate::knowledge::store::Store::open_read(&root).unwrap();
            let pair = store
                .generated_question_pair("Q-VIS-002", "vision")
                .unwrap();
            *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), point));
            assert!(
                engine
                    .run(Command::Redraw {
                        layer: Layer::Vision
                    })
                    .await
                    .is_err(),
                "point {point}"
            );
            let pending = fs::read(root.join(".qboot/execution/publication.json")).unwrap();
            let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            let outputs = frozen["body"]["writes"].as_array().unwrap();
            let removals = frozen["body"]["removals"].as_array().unwrap();
            assert_eq!(outputs.len(), 11);
            assert_eq!(removals.len(), 2);
            let readonly = Engine::open(&root, true).unwrap();
            assert_eq!(
                fs::read(root.join(".qboot/execution/publication.json")).unwrap(),
                pending
            );
            drop(readonly);
            drop(engine);
            let recovered = Engine::open(&root, false).unwrap();
            for output in outputs {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                    output["content"].as_str().unwrap().as_bytes(),
                    "point {point}"
                );
            }
            for removal in removals {
                assert!(!root.join(removal["path"].as_str().unwrap()).exists());
                let object = root.join(format!(
                    ".qboot/knowledge/objects/{}",
                    removal["before"]["sha256"].as_str().unwrap()
                ));
                assert_eq!(
                    fs::read(object).unwrap(),
                    removal["content"].as_str().unwrap().as_bytes()
                );
            }
            assert_eq!(
                store
                    .generated_question_pair("Q-VIS-002", "vision")
                    .unwrap(),
                pair
            );
            assert!(!crate::execution::publication::pending(&root));
            assert_eq!(server.requests().len(), 4);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
            drop(recovered);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_foreign_diagram_edit_blocks_all_further_removal_publication() {
        let (temp, engine, server) = ready_dropped_playback().await;
        let root = temp.path().join("project");
        *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), 0));
        assert!(
            engine
                .run(Command::Redraw {
                    layer: Layer::Vision
                })
                .await
                .is_err()
        );
        let path = root.join(".qboot/execution/publication.json");
        let pending = fs::read(&path).unwrap();
        let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
        let outputs = frozen["body"]["writes"].as_array().unwrap();
        let before: Vec<_> = outputs
            .iter()
            .map(|w| fs::read(root.join(w["path"].as_str().unwrap())).ok())
            .collect();
        let foreign = root.join("docs/diagrams/vision/invitation.json");
        let changed = fs::read_to_string(&foreign).unwrap() + "\n";
        fs::write(&foreign, &changed).unwrap();
        let intent = crate::execution::publication::round::Intent::load(&root)
            .unwrap()
            .unwrap();
        assert!(intent.apply(&root, |_| Ok(())).is_err());
        for (output, original) in outputs.iter().zip(before) {
            assert_eq!(
                fs::read(root.join(output["path"].as_str().unwrap())).ok(),
                original
            );
        }
        assert_eq!(fs::read_to_string(foreign).unwrap(), changed);
        assert!(root.join("docs/diagrams/vision/invitation.txt").exists());
        assert_eq!(fs::read(path).unwrap(), pending);
        assert_eq!(server.requests().len(), 4);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_missing_retained_removal_original_blocks_all_further_writes() {
        let (temp, engine, server) = ready_dropped_playback().await;
        let root = temp.path().join("project");
        *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), 0));
        assert!(
            engine
                .run(Command::Redraw {
                    layer: Layer::Vision
                })
                .await
                .is_err()
        );
        let path = root.join(".qboot/execution/publication.json");
        let pending = fs::read(&path).unwrap();
        let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
        let outputs = frozen["body"]["writes"].as_array().unwrap();
        let before: Vec<_> = outputs
            .iter()
            .map(|w| fs::read(root.join(w["path"].as_str().unwrap())).ok())
            .collect();
        let removed = &frozen["body"]["removals"][1];
        fs::remove_file(root.join(format!(
            ".qboot/knowledge/objects/{}",
            removed["before"]["sha256"].as_str().unwrap()
        )))
        .unwrap();
        let intent = crate::execution::publication::round::Intent::load(&root)
            .unwrap()
            .unwrap();
        assert!(intent.apply(&root, |_| Ok(())).is_err());
        for (output, original) in outputs.iter().zip(before) {
            assert_eq!(
                fs::read(root.join(output["path"].as_str().unwrap())).ok(),
                original
            );
        }
        assert!(root.join("docs/diagrams/vision/invitation.json").exists());
        assert!(root.join("docs/diagrams/vision/invitation.txt").exists());
        assert_eq!(fs::read(path).unwrap(), pending);
        assert_eq!(server.requests().len(), 4);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_missing_intent_cannot_adopt_a_previously_absent_removal_target() {
        let (temp, engine, server) = ready_dropped_playback().await;
        let root = temp.path().join("project");
        *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), 0));
        assert!(
            engine
                .run(Command::Redraw {
                    layer: Layer::Vision
                })
                .await
                .is_err()
        );
        let path = root.join(".qboot/execution/publication.json");
        let pending = fs::read(&path).unwrap();
        let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
        let outputs = frozen["body"]["writes"].as_array().unwrap();
        let before: Vec<_> = outputs
            .iter()
            .map(|w| fs::read(root.join(w["path"].as_str().unwrap())).ok())
            .collect();
        let intent = crate::execution::publication::round::Intent::load(&root)
            .unwrap()
            .unwrap();
        fs::remove_file(&path).unwrap();
        fs::remove_file(root.join("docs/diagrams/vision/invitation.json")).unwrap();
        assert!(intent.apply(&root, |_| Ok(())).is_err());
        assert!(!path.exists());
        for (output, original) in outputs.iter().zip(before) {
            assert_eq!(
                fs::read(root.join(output["path"].as_str().unwrap())).ok(),
                original
            );
        }
        assert!(root.join("docs/diagrams/vision/invitation.txt").exists());
        assert_eq!(server.requests().len(), 4);
    }

    async fn dropped_glob_intent() -> (tempfile::TempDir, Engine, MockServer, serde_json::Value) {
        let (temp, engine, server) = ready_dropped_playback().await;
        let root = temp.path().join("project");
        let template = crate::prompts::default_text("playback").unwrap();
        let end = template[3..].find("+++").unwrap() + 3;
        let source = format!(
            "{}\n[[slot]]\nname = \"Reviewed diagram source set\"\nsource = \"glob:docs/diagrams/vision/*.json\"\npriority = 1\n{}",
            &template[..end],
            &template[end..]
        );
        engine
            .write(".qboot/prompts/playback.md", source.as_bytes())
            .unwrap();
        engine.run(Command::Reload).await.unwrap();
        *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), 10));
        assert!(
            engine
                .run(Command::Redraw {
                    layer: Layer::Vision
                })
                .await
                .is_err()
        );
        let pending: serde_json::Value = serde_json::from_slice(
            &fs::read(root.join(".qboot/execution/publication.json")).unwrap(),
        )
        .unwrap();
        assert!(pending["body"]["metadata"]["@glob:docs/diagrams/vision/*.json"].is_string());
        assert!(
            pending["body"]["population"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p == "docs/diagrams/vision/invitation.json")
        );
        assert!(!root.join("docs/diagrams/vision/invitation.json").exists());
        assert!(root.join("docs/diagrams/vision/invitation.txt").exists());
        (temp, engine, server, pending)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_reviewed_glob_recovers_after_its_own_canonical_removal() {
        let (temp, engine, server, pending) = dropped_glob_intent().await;
        let root = temp.path().join("project");
        drop(engine);
        let recovered = Engine::open(&root, false).unwrap();
        for output in pending["body"]["writes"].as_array().unwrap() {
            assert_eq!(
                fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                output["content"].as_str().unwrap().as_bytes()
            );
        }
        assert!(!crate::execution::publication::pending(&root));
        assert!(!root.join("docs/diagrams/vision/invitation.txt").exists());
        assert_eq!(server.requests().len(), 4);
        drop(recovered);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_foreign_glob_member_blocks_recovery_after_a_diagram_removal() {
        let (temp, _engine, server, pending) = dropped_glob_intent().await;
        let root = temp.path().join("project");
        let outputs = pending["body"]["writes"].as_array().unwrap();
        let before: Vec<_> = outputs
            .iter()
            .map(|w| fs::read(root.join(w["path"].as_str().unwrap())).ok())
            .collect();
        let foreign = root.join("docs/diagrams/vision/foreign.json");
        let data = b"{\"unreviewed\":true}\n";
        fs::write(&foreign, data).unwrap();
        let intent = crate::execution::publication::round::Intent::load(&root)
            .unwrap()
            .unwrap();
        assert!(
            intent.apply(&root, |_| Ok(())).is_err(),
            "a file never in the reviewed source set must block every remaining write"
        );
        for (output, original) in outputs.iter().zip(before) {
            assert_eq!(
                fs::read(root.join(output["path"].as_str().unwrap())).ok(),
                original
            );
        }
        assert_eq!(fs::read(foreign).unwrap(), data);
        assert!(root.join("docs/diagrams/vision/invitation.txt").exists());
        assert!(crate::execution::publication::pending(&root));
        assert_eq!(server.requests().len(), 4);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_linked_removed_diagram_never_deletes_its_outside_target() {
        let (temp, engine, server) = ready_dropped_playback().await;
        let root = temp.path().join("project");
        *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), 0));
        assert!(
            engine
                .run(Command::Redraw {
                    layer: Layer::Vision
                })
                .await
                .is_err()
        );
        let path = root.join(".qboot/execution/publication.json");
        let pending = fs::read(&path).unwrap();
        let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
        let outputs = frozen["body"]["writes"].as_array().unwrap();
        let before: Vec<_> = outputs
            .iter()
            .map(|w| fs::read(root.join(w["path"].as_str().unwrap())).ok())
            .collect();
        let target = root.join("docs/diagrams/vision/invitation.json");
        let original = fs::read(&target).unwrap();
        let outside = temp.path().join("outside.json");
        fs::write(&outside, &original).unwrap();
        fs::set_permissions(&outside, fs::metadata(&target).unwrap().permissions()).unwrap();
        fs::remove_file(&target).unwrap();
        std::os::unix::fs::symlink(&outside, &target).unwrap();
        let intent = crate::execution::publication::round::Intent::load(&root)
            .unwrap()
            .unwrap();
        assert!(intent.apply(&root, |_| Ok(())).is_err());
        for (output, original) in outputs.iter().zip(before) {
            assert_eq!(
                fs::read(root.join(output["path"].as_str().unwrap())).ok(),
                original
            );
        }
        assert_eq!(fs::read(outside).unwrap(), original);
        assert!(
            fs::symlink_metadata(target)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(root.join("docs/diagrams/vision/invitation.txt").exists());
        assert_eq!(fs::read(path).unwrap(), pending);
        assert_eq!(server.requests().len(), 4);
    }

    fn document_value() -> serde_json::Value {
        let sections:Vec<_>=crate::docs::template("vision",None).unwrap().required.iter().map(|heading|json!({"heading":heading,"blocks":[{"type":"text","text":"The coordinator sends invitations.","traces":["R-VIS-001"]}]})).collect();
        let question = playback_value()["new_questions"][0].clone();
        let mut value = json!({"documents":[{"doc":"vision","title":"Pilot vision","sections":sections}],"new_questions":[question]});
        value["documents"][0]["sections"][0]["blocks"][0]["traces"] =
            json!(["R-VIS-001", "?tmp:1"]);
        value
    }

    async fn ready_draft(
        value: serde_json::Value,
        more: Vec<ScriptedCall>,
    ) -> (tempfile::TempDir, Engine, MockServer) {
        let mut playback = playback_value();
        playback["new_questions"] = json!([]);
        playback["diagrams"][0]["graph"]["nodes"][1]["tags"] = json!(["R-VIS-001"]);
        let mut calls = vec![ScriptedCall::new("spec-writer", &value.to_string())];
        calls.extend(more);
        let (temp, engine, server) = ready_playback(playback, calls).await;
        let root = temp.path().join("project");
        let config = fs::read_to_string(root.join("qboot.toml")).unwrap() + "\ndocuments=[]\n";
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        engine
            .run(Command::Playback {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        (temp, engine, server)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_document_question_records_its_actual_reviewed_generation() {
        let (temp, engine, server) = ready_draft(document_value(), vec![]).await;
        let outcome = engine
            .run(Command::Draft {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        assert!(matches!(outcome, crate::engine::Outcome::Drafted { .. }));
        assert_eq!(server.requests().len(), 4);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
        let root = temp.path().join("project");
        let project = Project::load(&root).unwrap();
        let saved: crate::formats::stores::Questions = crate::formats::stores::parse(
            QUESTIONS,
            &fs::read_to_string(root.join(QUESTIONS)).unwrap(),
        )
        .unwrap();
        let q = saved
            .items
            .iter()
            .find(|q| q.extra.get("producer").and_then(toml::Value::as_str) == Some("spec-writer"))
            .unwrap();
        assert!(
            q.extra.contains_key("generation_operation"),
            "a genuine document question must bind its actual spec_draft operation"
        );
        assert_eq!(
            project.questions, saved,
            "the loaded canonical store must admit the exact committed questions"
        );
        let pair = crate::knowledge::store::Store::open_read(&root)
            .unwrap()
            .generated_question_pair(&q.id, "vision")
            .unwrap();
        assert_eq!(pair.question().text, q.text);
        assert_eq!(
            project.layer_state(Layer::Vision),
            crate::snapshot::LayerState::Review
        );
        let line =
            fs::read_to_string(root.join(crate::knowledge::store::generations::JOURNAL)).unwrap();
        let receipt: serde_json::Value =
            serde_json::from_str(line.lines().last().unwrap()).unwrap();
        assert_eq!(
            receipt["body"]["source_run"],
            project.state.review["docs/vision.md"].run_id
        );
        assert_eq!(
            receipt["body"]["run"].as_str(),
            q.extra["generation_operation"].as_str()
        );
        assert_eq!(receipt["body"]["review_kind"], "spec_draft");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn document_questions_cannot_lose_the_same_drafts_adr_allocation() {
        let (temp, _engine, _server) = ready_draft(document_value(), vec![]).await;
        let project = Project::load(&temp.path().join("project")).unwrap();
        let mut value = document_value();
        value["documents"][0]["doc"] = json!("adr");
        value["documents"][0]["title"] = json!("Use local storage");
        value["documents"][0]["adr_key"] = json!("tmp:adr:1");
        let draft: crate::docs::SpecDraft = serde_json::from_value(value).unwrap();
        let (changes, paths, questions) = crate::drafting::apply(
            &project,
            Layer::Architecture,
            &draft,
            "2026-11-07T00:00:00Z",
        );
        assert_eq!(questions.len(), 1);
        assert!(paths[0].contains("ADR-0001"));
        let text = &changes
            .files
            .iter()
            .find(|(p, _)| p == crate::project::IDS)
            .unwrap()
            .1;
        let ids = crate::ids::Ids::parse(crate::project::IDS, text).unwrap();
        assert_eq!(
            ids.high_water.get("ADR"),
            Some(&1),
            "questions and ADRs from one draft must persist the same final allocator state"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn document_publication_recovers_every_output_candidate_review_and_layer_transition() {
        for point in 0..=12 {
            let (temp, engine, server) = ready_draft(document_value(), vec![]).await;
            let root = temp.path().join("project");
            let store = crate::knowledge::store::Store::open_read(&root).unwrap();
            let old = store
                .generated_question_pair("Q-VIS-001", "vision")
                .unwrap();
            *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), point));
            assert!(
                engine
                    .run(Command::Draft {
                        layer: Layer::Vision
                    })
                    .await
                    .is_err(),
                "point {point}"
            );
            let bytes = fs::read(root.join(".qboot/execution/publication.json")).unwrap();
            let pending: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            let outputs = pending["body"]["writes"].as_array().unwrap();
            assert_eq!(outputs.len(), 11);
            assert_eq!(pending["body"]["review"]["kind"], "spec_draft");
            assert_ne!(pending["body"]["run"], pending["body"]["review"]["run_id"]);
            let readonly = Engine::open(&root, true).unwrap();
            assert_eq!(
                fs::read(root.join(".qboot/execution/publication.json")).unwrap(),
                bytes
            );
            drop(readonly);
            drop(engine);
            let recovered = Engine::open(&root, false).unwrap();
            for output in outputs {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                    output["content"].as_str().unwrap().as_bytes(),
                    "point {point}"
                );
            }
            assert_eq!(
                store
                    .generated_question_pair("Q-VIS-001", "vision")
                    .unwrap(),
                old
            );
            assert!(store.generated_question_pair("Q-VIS-002", "vision").is_ok());
            let project = Project::load(&root).unwrap();
            assert_eq!(
                project.layer_state(Layer::Vision),
                crate::snapshot::LayerState::Review
            );
            let run = &project.state.review["docs/vision.md"].run_id;
            let ledger: crate::review::Ledger = toml::from_str(
                &fs::read_to_string(root.join(crate::review::ledger_path(run))).unwrap(),
            )
            .unwrap();
            let candidate = crate::review::pending_path(run);
            let file = crate::fsio::confined::inspect(&root, &candidate, 1024 * 1024)
                .unwrap()
                .unwrap();
            assert_eq!(
                ledger.metadata_inputs[&candidate],
                crate::execution::publication::metadata_token(&file)
            );
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&file.bytes).unwrap(),
                document_value()
            );
            assert_eq!(server.requests().len(), 4);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
            drop(recovered);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_historical_document_retry_preserves_later_answers_and_reopened_state() {
        let value = document_value();
        let (temp, engine, server) = ready_draft(value.clone(), vec![]).await;
        engine
            .run(Command::Draft {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        let root = temp.path().join("project");
        let project = Project::load(&root).unwrap();
        let run = &project.state.review["docs/vision.md"].run_id;
        let ledger: crate::review::Ledger = toml::from_str(
            &fs::read_to_string(root.join(crate::review::ledger_path(run))).unwrap(),
        )
        .unwrap();
        engine
            .run(Command::Reopen {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        engine
            .run(Command::SetAnswer {
                scope: "vision".into(),
                qid: "Q-VIS-002".into(),
                answer: "2".into(),
            })
            .await
            .unwrap();
        let paths = [
            QUESTIONS.to_string(),
            crate::project::IDS.to_string(),
            crate::project::STATE.to_string(),
            crate::interview::adhoc_path("vision"),
            "docs/vision.md".into(),
            crate::review::pending_path(run),
            crate::review::ledger_path(run),
            crate::knowledge::store::generations::JOURNAL.into(),
        ];
        let before: Vec<_> = paths
            .iter()
            .map(|p| fs::read(root.join(p)).unwrap())
            .collect();
        let outcome = engine
            .accepted(
                crate::conduct::Kind::SpecDraft,
                "vision",
                value,
                ledger,
                None,
            )
            .unwrap();
        assert!(
            matches!(outcome,crate::engine::Outcome::Drafted{documents,questions} if documents==vec!["docs/vision.md"] && questions==vec!["Q-VIS-002"])
        );
        for (path, original) in paths.iter().zip(before) {
            assert_eq!(fs::read(root.join(path)).unwrap(), original);
        }
        assert_eq!(
            Project::load(&root).unwrap().layer_state(Layer::Vision),
            crate::snapshot::LayerState::Interviewing
        );
        assert_eq!(server.requests().len(), 4);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_document_with_no_new_questions_commits_no_placeholder_pairs() {
        let mut value = document_value();
        value["new_questions"] = json!([]);
        value["documents"][0]["sections"][0]["blocks"][0]["traces"] = json!(["R-VIS-001"]);
        let (temp, engine, server) = ready_draft(value, vec![]).await;
        let outcome = engine
            .run(Command::Draft {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        assert!(
            matches!(outcome,crate::engine::Outcome::Drafted{questions,..} if questions.is_empty())
        );
        let root = temp.path().join("project");
        assert_eq!(Project::load(&root).unwrap().questions.items.len(), 1);
        assert!(
            crate::knowledge::store::Store::open_read(&root)
                .unwrap()
                .generated_question_pair("Q-VIS-001", "vision")
                .is_ok()
        );
        assert_eq!(server.requests().len(), 4);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn author_and_verified_critic_document_questions_share_one_frozen_transition() {
        let critique=json!({"lens":"contradiction","findings":[{"severity":"blocking","claim":"Invitation cancellation needs an explicit decision.","evidence":{"kind":"contradiction","excerpt":"The coordinator sends invitations.","against":"Who can cancel an invitation?"},"question_for_user":framed_value()}]}).to_string();
        let (temp, engine, server) = ready_draft(
            document_value(),
            vec![ScriptedCall::new("reviewer", &critique)],
        )
        .await;
        let root = temp.path().join("project");
        let config = fs::read_to_string(root.join("qboot.toml"))
            .unwrap()
            .replace("documents=[]", "documents=[\"contradiction\"]");
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        let outcome = engine
            .run(Command::Draft {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        assert!(
            matches!(outcome,crate::engine::Outcome::Drafted{questions,..} if questions==vec!["Q-VIS-002"])
        );
        let project = Project::load(&root).unwrap();
        assert_eq!(project.questions.items.len(), 3);
        let author = &project.questions.items[1];
        let critic = &project.questions.items[2];
        assert_eq!(author.extra["producer"].as_str(), Some("spec-writer"));
        assert!(critic.extra.contains_key("review_finding"));
        assert_eq!(
            author.extra["generation_operation"],
            critic.extra["generation_operation"]
        );
        let store = crate::knowledge::store::Store::open_read(&root).unwrap();
        assert!(store.generated_question_pair(&author.id, "vision").is_ok());
        assert!(store.generated_question_pair(&critic.id, "vision").is_ok());
        let text = fs::read_to_string(root.join("docs/vision.md")).unwrap();
        assert!(text.contains("?Q-VIS-002"));
        assert!(!text.contains("?Q-VIS-003"));
        assert_eq!(server.requests().len(), 5);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_redraft_keeps_its_real_review_run_but_commits_a_new_revision_operation() {
        let mut repaired = document_value();
        repaired["new_questions"] = json!([]);
        repaired["documents"][0]["sections"][0]["blocks"][0]["traces"] = json!(["R-VIS-001"]);
        repaired["documents"][0]["sections"][0]["blocks"][0]["text"] =
            json!("The coordinator sends invitations for the pilot.");
        let (temp, engine, server) = ready_draft(
            document_value(),
            vec![ScriptedCall::new("repairer", &repaired.to_string())],
        )
        .await;
        engine
            .run(Command::Draft {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        let root = temp.path().join("project");
        let first = Project::load(&root).unwrap();
        let run = first.state.review["docs/vision.md"].run_id.clone();
        let original = fs::read(root.join("docs/vision.md")).unwrap();
        let pair = crate::knowledge::store::Store::open_read(&root)
            .unwrap()
            .generated_question_pair("Q-VIS-002", "vision")
            .unwrap();
        let outcome = engine
            .run(Command::Redraft {
                layer: Layer::Vision,
                note: Some("Clarify that this is the pilot coordinator.".into()),
                finding: None,
            })
            .await
            .unwrap();
        assert!(
            matches!(outcome,crate::engine::Outcome::Drafted{questions,..} if questions.is_empty())
        );
        let project = Project::load(&root).unwrap();
        assert_eq!(project.state.review["docs/vision.md"].run_id, run);
        assert_eq!(
            fs::read(root.join(".qboot/docs/vision.v1.md")).unwrap(),
            original
        );
        assert_eq!(
            crate::drafting::version_of(&fs::read_to_string(root.join("docs/vision.md")).unwrap()),
            Some(2)
        );
        assert_eq!(
            crate::knowledge::store::Store::open_read(&root)
                .unwrap()
                .generated_question_pair("Q-VIS-002", "vision")
                .unwrap(),
            pair
        );
        let journal =
            fs::read_to_string(root.join(crate::knowledge::store::generations::JOURNAL)).unwrap();
        let docs: Vec<serde_json::Value> = journal
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .filter(|r: &serde_json::Value| r["body"]["review_kind"] == "spec_draft")
            .collect();
        assert_eq!(docs.len(), 2);
        assert_ne!(docs[0]["body"]["run"], docs[1]["body"]["run"]);
        assert_eq!(docs[0]["body"]["source_run"], docs[1]["body"]["source_run"]);
        assert_eq!(server.requests().len(), 5);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_foreign_document_edit_blocks_every_remaining_publication_output() {
        let (temp, engine, server) = ready_draft(document_value(), vec![]).await;
        let root = temp.path().join("project");
        *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), 0));
        assert!(
            engine
                .run(Command::Draft {
                    layer: Layer::Vision
                })
                .await
                .is_err()
        );
        let pending_path = root.join(".qboot/execution/publication.json");
        let pending = fs::read(&pending_path).unwrap();
        let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
        let outputs = frozen["body"]["writes"].as_array().unwrap();
        let before: Vec<_> = outputs
            .iter()
            .map(|w| fs::read(root.join(w["path"].as_str().unwrap())).ok())
            .collect();
        let path = root.join("docs/vision.md");
        let outside = b"Preserve the operator's unreviewed document edit.\n";
        fs::write(&path, outside).unwrap();
        let intent = crate::execution::publication::round::Intent::load(&root)
            .unwrap()
            .unwrap();
        assert!(intent.apply(&root, |_| Ok(())).is_err());
        for (output, original) in outputs.iter().zip(before) {
            if output["path"] != "docs/vision.md" {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).ok(),
                    original
                );
            }
        }
        assert_eq!(fs::read(path).unwrap(), outside);
        assert_eq!(fs::read(pending_path).unwrap(), pending);
        assert_eq!(server.requests().len(), 4);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_document_history_collision_refuses_before_another_model_call() {
        let mut next = document_value();
        next["new_questions"] = json!([]);
        next["documents"][0]["sections"][0]["blocks"][0]["traces"] = json!(["R-VIS-001"]);
        let (temp, engine, server) = ready_draft(
            document_value(),
            vec![ScriptedCall::new("repairer", &next.to_string())],
        )
        .await;
        engine
            .run(Command::Draft {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        let root = temp.path().join("project");
        let original = fs::read(root.join("docs/vision.md")).unwrap();
        let path = root.join(".qboot/docs/vision.v1.md");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let foreign = b"Operator history belongs to the operator.\n";
        fs::write(&path, foreign).unwrap();
        let error = engine
            .run(Command::Redraft {
                layer: Layer::Vision,
                note: Some("Keep the existing history.".into()),
                finding: None,
            })
            .await
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("history destination already exists"),
            "{error}"
        );
        assert_eq!(server.requests().len(), 4);
        assert_eq!(server.remaining(), 1);
        assert_eq!(fs::read(path).unwrap(), foreign);
        assert_eq!(fs::read(root.join("docs/vision.md")).unwrap(), original);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_explicit_document_override_retains_the_real_status_and_reason() {
        let value = document_value();
        let mut repaired = value.clone();
        repaired["documents"][0]["sections"][1]["blocks"][0]["text"] =
            json!("The coordinator sends invitations for the pilot.");
        let critique=json!({"lens":"contradiction","findings":[{"severity":"blocking","claim":"The invitation statement needs another wording review.","evidence":{"kind":"contradiction","excerpt":"The coordinator sends invitations.","against":"Who can cancel an invitation?"},"fix":"Clarify invitation responsibility."}]}).to_string();
        let (temp, engine, server) = ready_draft(
            value,
            vec![
                ScriptedCall::new("reviewer", &critique),
                ScriptedCall::new("repairer", &repaired.to_string()),
                ScriptedCall::new("reviewer", &critique),
            ],
        )
        .await;
        let root = temp.path().join("project");
        let config = fs::read_to_string(root.join("qboot.toml"))
            .unwrap()
            .replace("documents=[]", "documents=[\"contradiction\"]");
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        let outcome = engine
            .run(Command::Draft {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        let crate::engine::Outcome::Escalated { run_id, .. } = outcome else {
            panic!("expected real escalation: {outcome:?}")
        };
        let reason = "This wording is sufficient for the pilot.";
        let outcome = engine
            .run(Command::ResolveEscalation {
                run_id: run_id.clone(),
                action: crate::conduct::EscalationAction::AcceptOverride {
                    reason: reason.into(),
                },
            })
            .await
            .unwrap();
        assert!(matches!(outcome, crate::engine::Outcome::Drafted { .. }));
        let project = Project::load(&root).unwrap();
        let record = &project.state.review["docs/vision.md"];
        assert_eq!(record.status, crate::review::ReviewStatus::Overridden);
        assert_eq!(record.reason.as_deref(), Some(reason));
        assert_eq!(record.run_id, run_id);
        assert!(
            crate::knowledge::store::Store::open_read(&root)
                .unwrap()
                .generated_question_pair("Q-VIS-002", "vision")
                .is_ok()
        );
        assert_eq!(server.requests().len(), 7);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    async fn ready_architecture_draft() -> (tempfile::TempDir, Engine, MockServer) {
        let mut vision = document_value();
        vision["new_questions"] = json!([]);
        vision["documents"][0]["sections"][0]["blocks"][0]["traces"] = json!(["R-VIS-001"]);
        let mut questions = batch();
        questions["questions"][0]["category"] = json!("containers");
        questions["questions"][0]["question"] =
            json!("Where should application progress be stored?");
        let analysis = json!({"new_requirements":[{"key":"tmp:1","text":"The application stores progress locally.","sources":["Q-ARC-001"]}],"superseded":[],"assumptions":[],"retired":[],"category_updates":[{"category":"containers","status":"confirmed","evidence":["tmp:1"]}],"contradictions":[]});
        let graph = |name: &str| json!({"name":name,"kind":"graph","title":"Local application boundary","graph":{"direction":"LR","nodes":[{"id":"application","label":"Application","kind":"container","tags":["R-ARC-001"]},{"id":"store","label":"Local store","kind":"store","tags":["R-ARC-001"]}],"edges":[{"id":"writes","from":"application","to":"store","label":"stores progress","tags":["R-ARC-001"]}]}});
        let diagrams = json!({"diagrams":[graph("containers"),graph("deployment"),{"name":"progress","kind":"sequence","title":"Store progress","sequence":{"participants":[{"id":"application","label":"Application","tags":["R-ARC-001"]},{"id":"store","label":"Local store","tags":["R-ARC-001"]}],"messages":[{"id":"writes","from":"application","to":"store","label":"store progress","kind":"call","tags":["R-ARC-001"]}]}}],"new_questions":[],"not_drawn":[]});
        let sections = |kind: &str| {
            crate::docs::template(kind,None).unwrap().required.iter().map(|heading|json!({"heading":heading,"blocks":[{"type":"text","text":"The application stores progress locally.","traces":["R-ARC-001"]}]})).collect::<Vec<_>>()
        };
        let mut draft = json!({"documents":[{"doc":"architecture","title":"Pilot architecture","sections":sections("architecture")},{"doc":"adr","adr_key":"tmp:2","title":"Use local storage","sections":sections("adr")}],"new_questions":document_value()["new_questions"].clone()});
        draft["documents"][0]["sections"][0]["blocks"][0]["traces"] =
            json!(["R-ARC-001", "?tmp:1"]);
        let (temp, engine, server) = ready_draft(
            vision,
            vec![
                ScriptedCall::new("interviewer", &questions.to_string()),
                ScriptedCall::new("answer-analyst", &analysis.to_string()),
                ScriptedCall::new("playback", &diagrams.to_string()),
                ScriptedCall::new("spec-writer", &draft.to_string()),
            ],
        )
        .await;
        engine
            .run(Command::Draft {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        engine
            .run(Command::Approve {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        engine
            .run(Command::StartLayer {
                layer: Layer::Architecture,
            })
            .await
            .unwrap();
        engine
            .run(Command::RunRound {
                scope: "architecture".into(),
            })
            .await
            .unwrap();
        engine
            .run(Command::SetAnswer {
                scope: "architecture".into(),
                qid: "Q-ARC-001".into(),
                answer: "1".into(),
            })
            .await
            .unwrap();
        engine
            .run(Command::IngestAnswers {
                scope: "architecture".into(),
            })
            .await
            .unwrap();
        engine
            .run(Command::CloseInterview {
                layer: Layer::Architecture,
                reason: Some("Contracts will refine remaining architecture details.".into()),
            })
            .await
            .unwrap();
        engine
            .run(Command::Playback {
                layer: Layer::Architecture,
            })
            .await
            .unwrap();
        (temp, engine, server)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn architecture_documents_publish_real_adr_ids_and_complete_review_records() {
        let (temp, engine, server) = ready_architecture_draft().await;
        let outcome = engine
            .run(Command::Draft {
                layer: Layer::Architecture,
            })
            .await
            .unwrap();
        let crate::engine::Outcome::Drafted {
            documents,
            questions,
        } = outcome
        else {
            panic!("expected drafted architecture")
        };
        assert_eq!(questions, vec!["Q-ARC-002"]);
        assert_eq!(
            documents,
            vec![
                "docs/architecture.md",
                "docs/adr/ADR-0001-use-local-storage.md"
            ]
        );
        let root = temp.path().join("project");
        let project = Project::load(&root).unwrap();
        assert_eq!(project.ids.high_water.get("ADR"), Some(&1));
        assert_eq!(
            crate::ids::Ids::parse(
                crate::project::IDS,
                &fs::read_to_string(root.join(crate::project::IDS)).unwrap()
            )
            .unwrap(),
            project.ids
        );
        assert_eq!(
            project.layer_state(Layer::Architecture),
            crate::snapshot::LayerState::Review
        );
        assert_eq!(
            project.layer_state(Layer::Vision),
            crate::snapshot::LayerState::Approved
        );
        assert_eq!(
            project.state.review[&documents[0]].run_id,
            project.state.review[&documents[1]].run_id
        );
        assert!(
            crate::knowledge::store::Store::open_read(&root)
                .unwrap()
                .generated_question_pair("Q-ARC-002", "architecture")
                .is_ok()
        );
        assert_eq!(server.requests().len(), 8);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn architecture_document_recovery_preserves_adr_allocation_at_every_output() {
        for point in 0..=13 {
            let (temp, engine, server) = ready_architecture_draft().await;
            let root = temp.path().join("project");
            *engine.inner.publication_fault.lock().unwrap() = Some(("architecture".into(), point));
            assert!(
                engine
                    .run(Command::Draft {
                        layer: Layer::Architecture
                    })
                    .await
                    .is_err()
            );
            let bytes = fs::read(root.join(".qboot/execution/publication.json")).unwrap();
            let pending: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            let outputs = pending["body"]["writes"].as_array().unwrap();
            assert_eq!(outputs.len(), 12);
            let readonly = Engine::open(&root, true).unwrap();
            assert_eq!(
                fs::read(root.join(".qboot/execution/publication.json")).unwrap(),
                bytes
            );
            drop(readonly);
            drop(engine);
            let recovered = Engine::open(&root, false).unwrap();
            for output in outputs {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                    output["content"].as_str().unwrap().as_bytes()
                );
            }
            let project = Project::load(&root).unwrap();
            assert_eq!(project.ids.high_water.get("ADR"), Some(&1));
            assert_eq!(
                project.state.review["docs/architecture.md"].run_id,
                project.state.review["docs/adr/ADR-0001-use-local-storage.md"].run_id
            );
            assert_eq!(
                project.layer_state(Layer::Vision),
                crate::snapshot::LayerState::Approved
            );
            assert_eq!(
                project.layer_state(Layer::Architecture),
                crate::snapshot::LayerState::Review
            );
            assert!(
                crate::knowledge::store::Store::open_read(&root)
                    .unwrap()
                    .generated_question_pair("Q-ARC-002", "architecture")
                    .is_ok()
            );
            assert_eq!(server.requests().len(), 8);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
            drop(recovered);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn same_run_redraft_recovers_its_own_candidate_history_and_final_state() {
        for point in [0, 6, 9, 10, 11] {
            let mut next = document_value();
            next["new_questions"] = json!([]);
            next["documents"][0]["sections"][0]["blocks"][0]["traces"] = json!(["R-VIS-001"]);
            next["documents"][0]["sections"][0]["blocks"][0]["text"] =
                json!("The coordinator sends invitations for the pilot.");
            let (temp, engine, server) = ready_draft(
                document_value(),
                vec![ScriptedCall::new("repairer", &next.to_string())],
            )
            .await;
            engine
                .run(Command::Draft {
                    layer: Layer::Vision,
                })
                .await
                .unwrap();
            let root = temp.path().join("project");
            let original = fs::read(root.join("docs/vision.md")).unwrap();
            let source = Project::load(&root).unwrap().state.review["docs/vision.md"]
                .run_id
                .clone();
            *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), point));
            assert!(
                engine
                    .run(Command::Redraft {
                        layer: Layer::Vision,
                        note: Some("Clarify the pilot scope.".into()),
                        finding: None
                    })
                    .await
                    .is_err()
            );
            let pending: serde_json::Value = serde_json::from_slice(
                &fs::read(root.join(".qboot/execution/publication.json")).unwrap(),
            )
            .unwrap();
            let outputs = pending["body"]["writes"].as_array().unwrap();
            assert_eq!(outputs.len(), 10);
            drop(engine);
            let recovered = Engine::open(&root, false).unwrap();
            for output in outputs {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                    output["content"].as_str().unwrap().as_bytes()
                );
            }
            assert_eq!(
                fs::read(root.join(".qboot/docs/vision.v1.md")).unwrap(),
                original
            );
            let project = Project::load(&root).unwrap();
            assert_eq!(project.state.review["docs/vision.md"].run_id, source);
            assert_eq!(
                project.layer_state(Layer::Vision),
                crate::snapshot::LayerState::Review
            );
            assert!(
                crate::knowledge::store::Store::open_read(&root)
                    .unwrap()
                    .generated_question_pair("Q-VIS-002", "vision")
                    .is_ok()
            );
            assert_eq!(server.requests().len(), 5);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
            drop(recovered);
        }
    }

    fn wireframe_value() -> serde_json::Value {
        json!({"diagrams":[{"name":"story-001-invite","kind":"wireframe","title":"Invite pilot","wireframe":{"screen":"Invite pilot","lines":["Invite pilot","Email [____________]","[ Send invitation ]"],"annotations":[{"id":"send","line":2,"label":"queues a sign-in link","tags":["AC1","?tmp:1"]}]}}],"new_questions":playback_value()["new_questions"].clone(),"not_drawn":[]})
    }

    async fn ready_wireframes(
        value: serde_json::Value,
        more: Vec<ScriptedCall>,
    ) -> (tempfile::TempDir, Engine, MockServer) {
        ready_wireframes_inner(value, more, false).await
    }

    async fn ready_wireframes_inner(
        value: serde_json::Value,
        more: Vec<ScriptedCall>,
        planned_tests: bool,
    ) -> (tempfile::TempDir, Engine, MockServer) {
        ready_wireframes_for_backlog(value, more, planned_tests, false).await
    }

    async fn ready_wireframes_for_backlog(
        value: serde_json::Value,
        more: Vec<ScriptedCall>,
        planned_tests: bool,
        additional_story: bool,
    ) -> (tempfile::TempDir, Engine, MockServer) {
        let mut analysis = analysis_value();
        analysis["contradictions"] = json!([]);
        let mut stories = json!({"epics":[{"key":"tmp:1","title":"Onboarding","traces":["R-VIS-001"]}],"stories":[{"key":"tmp:2","epic":"tmp:1","title":"Invite a pilot","role":"Coordinator","capability":"invite a pilot","outcome":"the pilot can sign in","acceptance":[{"given":"a coordinator","when":"an invitation is sent","then":"the pilot gets a sign-in link","traces":["R-VIS-001"]}],"depends_on":[],"priority":1,"screens":["invite"],"walking_skeleton":true,"traces":["R-VIS-001"]}],"new_questions":[]});
        if additional_story {
            let mut story = stories["stories"][0].clone();
            story["key"] = json!("tmp:3");
            story["title"] = json!("Confirm a pilot invitation");
            story["screens"] = json!(["confirm"]);
            story["walking_skeleton"] = json!(false);
            story["priority"] = json!(2);
            stories["stories"].as_array_mut().unwrap().push(story);
        }
        let epics = json!({"diagrams":[{"name":"epics","kind":"graph","title":"Pilot onboarding","graph":{"direction":"LR","nodes":[{"id":"onboarding","kind":"system","label":"Pilot onboarding","tags":["R-VIS-001"]}],"edges":[]}}],"new_questions":[],"not_drawn":[]});
        let mut calls = vec![
            ScriptedCall::new("interviewer", &batch().to_string()),
            ScriptedCall::new("answer-analyst", &analysis.to_string()),
            ScriptedCall::new("story-splitter", &stories.to_string()),
            ScriptedCall::new("playback", &epics.to_string()),
            ScriptedCall::new("wireframer", &value.to_string()),
        ];
        if planned_tests {
            calls.insert(4, ScriptedCall::new("test-lister", &json!({"story":"STORY-001","tests":[{"name":"invite_sends_link","given":"a coordinator","when":"an invitation is sent","then":"a sign-in link is queued","covers":["AC1"]}]}).to_string()));
        }
        calls.extend(more);
        let (temp, engine, server) = setup(calls, "generation-fixture").await;
        let root = temp.path().join("project");
        let config = fs::read_to_string(root.join("qboot.toml")).unwrap()
            + "\nanalysis=[]\ndiagrams=[]\nstory_set=[]\ntest_list=[]\n";
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        engine
            .run(Command::SetAnswer {
                scope: "vision".into(),
                qid: "Q-VIS-001".into(),
                answer: "1".into(),
            })
            .await
            .unwrap();
        engine
            .run(Command::IngestAnswers {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        // Isolate the story producer without minting any upstream approval. This
        // fixture enters backlog interviewing; all story/diagram bytes and their
        // review authority are produced through the actual Engine operations.
        engine
            .save_state(|s| s.get_mut(Layer::Backlog).state = crate::LayerState::Interviewing)
            .unwrap();
        engine
            .run(Command::CloseInterview {
                layer: Layer::Backlog,
                reason: Some("The owner has settled the story scope.".into()),
            })
            .await
            .unwrap();
        engine
            .run(Command::Playback {
                layer: Layer::Backlog,
            })
            .await
            .unwrap();
        engine
            .run(Command::Draft {
                layer: Layer::Backlog,
            })
            .await
            .unwrap();
        engine
            .run(Command::Refine {
                story: "STORY-001".into(),
                step: crate::planning::RefineStep::Interview,
            })
            .await
            .unwrap();
        engine
            .run(Command::CloseStoryInterview {
                story: "STORY-001".into(),
                reason: Some("No remaining interview decisions.".into()),
            })
            .await
            .unwrap();
        if planned_tests {
            engine
                .run(Command::Refine {
                    story: "STORY-001".into(),
                    step: crate::planning::RefineStep::Tests,
                })
                .await
                .unwrap();
            assert_eq!(
                engine.project().layer_state(Layer::Backlog),
                crate::LayerState::Drafting,
                "the missing wireframe still blocks readiness"
            );
        }
        (temp, engine, server)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn story_wireframe_questions_record_their_actual_generation_and_draft_outcome() {
        let (temp, engine, server) = ready_wireframes(wireframe_value(), vec![]).await;
        let outcome = engine
            .run(Command::Refine {
                story: "STORY-001".into(),
                step: crate::planning::RefineStep::Wireframes,
            })
            .await
            .unwrap();
        let crate::engine::Outcome::Drafted {
            documents,
            questions,
        } = outcome
        else {
            panic!("wireframes keep their actual planning outcome")
        };
        assert_eq!(questions, vec!["Q-STY-001"]);
        assert!(
            documents
                .iter()
                .any(|p| p == "docs/diagrams/story/STORY-001/story-001-invite.json")
        );
        let root = temp.path().join("project");
        let project = Project::load(&root).unwrap();
        let q = project
            .questions
            .items
            .iter()
            .find(|q| q.id == "Q-STY-001")
            .unwrap();
        assert!(
            q.extra.contains_key("generation_operation"),
            "story wireframes must commit their actual reviewed generation"
        );
        let store = crate::knowledge::store::Store::open_read(&root).unwrap();
        let pair = store
            .generated_question_pair(&q.id, "story:STORY-001")
            .unwrap();
        assert_eq!(pair.question().text, "Who can cancel an invitation?");
        assert!(store.generated_question_pair(&q.id, "backlog").is_err());
        assert_eq!(server.requests().len(), 5);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    fn wireframe_without_questions() -> serde_json::Value {
        let mut value = wireframe_value();
        value["new_questions"] = json!([]);
        value["diagrams"][0]["wireframe"]["annotations"][0]["tags"] = json!(["AC1"]);
        value
    }

    fn refine_wireframes() -> Command {
        Command::Refine {
            story: "STORY-001".into(),
            step: crate::planning::RefineStep::Wireframes,
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn story_wireframe_publication_recovers_every_output_and_actual_backlog_transition() {
        for has_questions in [true, false] {
            let last = if has_questions { 14 } else { 12 };
            for point in 0..=last {
                let value = if has_questions {
                    wireframe_value()
                } else {
                    wireframe_without_questions()
                };
                let (temp, engine, server) = ready_wireframes_inner(value, vec![], true).await;
                let root = temp.path().join("project");
                let store = crate::knowledge::store::Store::open_read(&root).unwrap();
                let old = store
                    .generated_question_pair("Q-VIS-001", "vision")
                    .unwrap();
                drop(store);
                *engine.inner.publication_fault.lock().unwrap() =
                    Some(("story:STORY-001".into(), point));
                assert!(
                    engine.run(refine_wireframes()).await.is_err(),
                    "questions={has_questions} point={point}"
                );
                let path = root.join(".qboot/execution/publication.json");
                let pending = fs::read(&path).unwrap();
                let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
                let outputs = frozen["body"]["writes"].as_array().unwrap();
                assert_eq!(outputs.len(), last - 1);
                let readonly = Engine::open(&root, true).unwrap();
                assert_eq!(fs::read(&path).unwrap(), pending);
                drop(readonly);
                drop(engine);
                let recovered = Engine::open(&root, false).unwrap();
                assert!(!crate::execution::publication::pending(&root));
                for output in outputs {
                    assert_eq!(
                        fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                        output["content"].as_str().unwrap().as_bytes()
                    );
                }
                assert_eq!(
                    recovered.project().layer_state(Layer::Backlog),
                    if has_questions {
                        crate::LayerState::Drafting
                    } else {
                        crate::LayerState::Review
                    }
                );
                assert_eq!(
                    crate::planning::gates::backlog_ready(&recovered.project()).passed,
                    !has_questions
                );
                let project = Project::load(&root).unwrap();
                let artifact = crate::planning::wireframe_dir("STORY-001");
                let record = &project.state.review[&artifact];
                assert_eq!(record.status, crate::review::ReviewStatus::Accepted);
                for document in frozen["body"]["document"]["documents"].as_array().unwrap() {
                    assert_eq!(
                        project.state.review[document.as_str().unwrap()].run_id,
                        record.run_id
                    );
                }
                let ledger: crate::review::Ledger = toml::from_str(
                    &fs::read_to_string(root.join(crate::review::ledger_path(&record.run_id)))
                        .unwrap(),
                )
                .unwrap();
                assert_eq!(ledger.kind, "diagram_set");
                assert_eq!(ledger.scope, "story:STORY-001");
                let value = serde_json::from_str(
                    &fs::read_to_string(root.join(crate::review::pending_path(&record.run_id)))
                        .unwrap(),
                )
                .unwrap();
                assert!(matches!(
                    recovered
                        .publish_reviewed_wireframes(value, ledger, None)
                        .unwrap(),
                    crate::engine::Outcome::Drafted { .. }
                ));
                let store = crate::knowledge::store::Store::open_read(&root).unwrap();
                assert_eq!(
                    store
                        .generated_question_pair("Q-VIS-001", "vision")
                        .unwrap(),
                    old
                );
                if has_questions {
                    assert!(
                        store
                            .generated_question_pair("Q-STY-001", "story:STORY-001")
                            .is_ok()
                    );
                }
                let journal =
                    fs::read_to_string(root.join(crate::knowledge::store::generations::JOURNAL))
                        .unwrap();
                let body: serde_json::Value =
                    serde_json::from_str(journal.lines().last().unwrap()).unwrap();
                assert_eq!(
                    body["body"]["pairs"].as_object().unwrap().len(),
                    usize::from(has_questions)
                );
                assert_eq!(server.requests().len(), 6);
                assert!(server.failures().is_empty(), "{:?}", server.failures());
            }
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_historical_story_wireframe_retry_preserves_later_answers_and_its_outcome() {
        let value = wireframe_value();
        let (temp, engine, server) = ready_wireframes(value.clone(), vec![]).await;
        let outcome = engine.run(refine_wireframes()).await.unwrap();
        let root = temp.path().join("project");
        let project = Project::load(&root).unwrap();
        let record = &project.state.review[&crate::planning::wireframe_dir("STORY-001")];
        let ledger: crate::review::Ledger = toml::from_str(
            &fs::read_to_string(root.join(crate::review::ledger_path(&record.run_id))).unwrap(),
        )
        .unwrap();
        // Reopening the story allows an actual answer to its new adhoc question.
        engine
            .run(Command::Refine {
                story: "STORY-001".into(),
                step: crate::planning::RefineStep::Interview,
            })
            .await
            .unwrap();
        engine
            .run(Command::SetAnswer {
                scope: "story:STORY-001".into(),
                qid: "Q-STY-001".into(),
                answer: "Pilot user".into(),
            })
            .await
            .unwrap();
        let paths = [
            QUESTIONS,
            crate::project::IDS,
            crate::project::STATE,
            "docs/interview/story/STORY-001/adhoc.md",
            crate::knowledge::store::generations::JOURNAL,
            crate::knowledge::store::generations::CHECKPOINT,
        ];
        let before: Vec<_> = paths
            .iter()
            .map(|p| fs::read(root.join(p)).unwrap())
            .collect();
        let retry = engine
            .publish_reviewed_wireframes(value, ledger, None)
            .unwrap();
        assert_eq!(
            serde_json::to_value(retry).unwrap(),
            serde_json::to_value(outcome).unwrap()
        );
        for (path, bytes) in paths.iter().zip(before) {
            assert_eq!(fs::read(root.join(path)).unwrap(), bytes);
        }
        assert_eq!(server.requests().len(), 5);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn authored_and_verified_critic_story_questions_share_their_real_parent() {
        let critique=json!({"lens":"faithfulness","findings":[{"severity":"blocking","claim":"Invitation cancellation needs an explicit decision.","evidence":{"kind":"contradiction","excerpt":"queues a sign-in link","against":"AC1"},"question_for_user":framed_value()}]}).to_string();
        for authored in [true, false] {
            let value = if authored {
                wireframe_value()
            } else {
                wireframe_without_questions()
            };
            let (temp, engine, server) =
                ready_wireframes_inner(value, vec![ScriptedCall::new("reviewer", &critique)], true)
                    .await;
            let root = temp.path().join("project");
            let config = fs::read_to_string(root.join("qboot.toml"))
                .unwrap()
                .replace("diagrams=[]", "diagrams=[\"faithfulness\"]");
            engine.write("qboot.toml", config.as_bytes()).unwrap();
            engine.run(Command::Reload).await.unwrap();
            let outcome = engine.run(refine_wireframes()).await.unwrap();
            let crate::engine::Outcome::Drafted { questions, .. } = outcome else {
                panic!("actual planning outcome")
            };
            assert_eq!(questions.len(), usize::from(authored));
            let project = Project::load(&root).unwrap();
            assert_eq!(
                project.layer_state(Layer::Backlog),
                crate::LayerState::Drafting,
                "critic decisions must block the readiness postlude"
            );
            let rows: Vec<_> = project
                .questions
                .items
                .iter()
                .filter(|q| q.story == "STORY-001")
                .collect();
            assert_eq!(rows.len(), usize::from(authored) + 1);
            let critic = rows.last().unwrap();
            assert_eq!(critic.origin, "review");
            assert!(critic.extra.contains_key("review_finding"));
            let store = crate::knowledge::store::Store::open_read(&root).unwrap();
            for q in &rows {
                assert!(
                    store
                        .generated_question_pair(&q.id, "story:STORY-001")
                        .is_ok()
                );
            }
            if authored {
                assert_eq!(
                    rows[0].extra["generation_operation"],
                    critic.extra["generation_operation"]
                );
                let text = fs::read_to_string(
                    root.join("docs/diagrams/story/STORY-001/story-001-invite.json"),
                )
                .unwrap();
                assert!(text.contains("?Q-STY-001"));
                assert!(!text.contains("?Q-STY-002"));
            }
            assert_eq!(server.requests().len(), 7);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn changed_story_readiness_evidence_blocks_all_remaining_wireframe_writes() {
        for target in [
            "backlog/stories/STORY-001.md",
            "qboot.toml",
            "docs/diagrams/story/STORY-001/story-001-invite.json",
        ] {
            let (temp, engine, server) = ready_wireframes(wireframe_value(), vec![]).await;
            let root = temp.path().join("project");
            *engine.inner.publication_fault.lock().unwrap() = Some(("story:STORY-001".into(), 0));
            assert!(engine.run(refine_wireframes()).await.is_err());
            let path = root.join(".qboot/execution/publication.json");
            let pending = fs::read(&path).unwrap();
            let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            let outputs = frozen["body"]["writes"].as_array().unwrap();
            let foreign =
                fs::read_to_string(root.join(target)).unwrap_or_default() + "\nOutside edit\n";
            fs::write(root.join(target), &foreign).unwrap();
            let before: Vec<_> = outputs
                .iter()
                .map(|o| fs::read(root.join(o["path"].as_str().unwrap())).ok())
                .collect();
            let intent = crate::execution::publication::round::Intent::load(&root)
                .unwrap()
                .unwrap();
            assert!(intent.apply(&root, |_| Ok(())).is_err());
            for (output, bytes) in outputs.iter().zip(before) {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).ok(),
                    bytes
                );
            }
            assert_eq!(fs::read(&path).unwrap(), pending);
            assert_eq!(fs::read_to_string(root.join(target)).unwrap(), foreign);
            assert_eq!(server.requests().len(), 5);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn story_wireframe_redraw_and_removal_recover_every_scoped_history_boundary() {
        let mut first = wireframe_without_questions();
        let mut variant = first["diagrams"][0].clone();
        variant["name"] = json!("story-001-invite-empty");
        variant["title"] = json!("No invitations yet");
        variant["wireframe"]["lines"][0] = json!("No invitations yet");
        first["diagrams"].as_array_mut().unwrap().push(variant);
        let mut next = wireframe_without_questions();
        next["diagrams"][0]["title"] = json!("Invite a pilot user");
        for point in 0..=16 {
            let (temp, engine, server) = ready_wireframes_inner(
                first.clone(),
                vec![ScriptedCall::new("wireframer", &next.to_string())],
                true,
            )
            .await;
            engine.run(refine_wireframes()).await.unwrap();
            let root = temp.path().join("project");
            let directory = crate::planning::wireframe_dir("STORY-001");
            let originals: Vec<_> = ["story-001-invite", "story-001-invite-empty"]
                .iter()
                .map(|name| fs::read(root.join(format!("{directory}/{name}.json"))).unwrap())
                .collect();
            *engine.inner.publication_fault.lock().unwrap() =
                Some(("story:STORY-001".into(), point));
            assert!(
                engine.run(refine_wireframes()).await.is_err(),
                "point={point}"
            );
            let pending = fs::read(root.join(".qboot/execution/publication.json")).unwrap();
            let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            let outputs = frozen["body"]["writes"].as_array().unwrap();
            assert_eq!(outputs.len(), 13);
            assert_eq!(frozen["body"]["removals"].as_array().unwrap().len(), 2);
            drop(engine);
            let recovered = Engine::open(&root, false).unwrap();
            for output in outputs {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                    output["content"].as_str().unwrap().as_bytes()
                );
            }
            for (name, bytes) in ["story-001-invite", "story-001-invite-empty"]
                .iter()
                .zip(originals)
            {
                assert_eq!(
                    fs::read(root.join(crate::playback::scoped_history_path(
                        "story:STORY-001",
                        name,
                        1
                    )))
                    .unwrap(),
                    bytes
                );
                assert!(
                    !root
                        .join(crate::playback::history_path(Layer::Backlog, name, 1))
                        .exists(),
                    "a story cannot borrow layer history"
                );
            }
            assert!(
                !root
                    .join(format!("{directory}/story-001-invite-empty.json"))
                    .exists()
            );
            assert!(
                !root
                    .join(format!("{directory}/story-001-invite-empty.txt"))
                    .exists()
            );
            assert_eq!(
                recovered.project().layer_state(Layer::Backlog),
                crate::LayerState::Review
            );
            assert_eq!(
                recovered.story("STORY-001").unwrap().wireframes[0].version,
                2
            );
            assert_eq!(server.requests().len(), 7);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn foreign_story_wireframe_history_is_preserved_before_another_model_call() {
        let value = wireframe_without_questions();
        let (temp, engine, server) = ready_wireframes(
            value.clone(),
            vec![ScriptedCall::new("wireframer", &value.to_string())],
        )
        .await;
        engine.run(refine_wireframes()).await.unwrap();
        let root = temp.path().join("project");
        let path = root.join(crate::playback::scoped_history_path(
            "story:STORY-001",
            "story-001-invite",
            1,
        ));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let foreign = b"Outside history must not become a predecessor";
        fs::write(&path, foreign).unwrap();
        let error = engine.run(refine_wireframes()).await.unwrap_err();
        assert!(
            error
                .to_string()
                .contains("history destination already exists"),
            "{error}"
        );
        assert_eq!(fs::read(path).unwrap(), foreign);
        assert_eq!(server.requests().len(), 5);
        assert_eq!(server.remaining(), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn wireframe_readiness_freezes_other_required_stories_and_refuses_missing_subjects() {
        for missing in [false, true] {
            let (temp, engine, server) =
                ready_wireframes_for_backlog(wireframe_without_questions(), vec![], true, true)
                    .await;
            let root = temp.path().join("project");
            *engine.inner.publication_fault.lock().unwrap() = Some(("story:STORY-001".into(), 0));
            assert!(engine.run(refine_wireframes()).await.is_err());
            let path = root.join(".qboot/execution/publication.json");
            let pending = fs::read(&path).unwrap();
            let mut frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            let other = "backlog/stories/STORY-002.md";
            assert!(frozen["body"]["readiness"]["files"].get(other).is_some());
            assert!(
                frozen["body"]["readiness"]["files"]
                    .get("docs/diagrams/story/STORY-002/story-002-confirm.json")
                    .unwrap()
                    .is_null()
            );
            let outputs = frozen["body"]["writes"].as_array().unwrap().clone();
            let before: Vec<_> = outputs
                .iter()
                .map(|o| fs::read(root.join(o["path"].as_str().unwrap())).ok())
                .collect();
            if missing {
                frozen["body"]["readiness"]["files"]
                    .as_object_mut()
                    .unwrap()
                    .remove(other);
                let body: crate::execution::publication::round::Intent =
                    serde_json::from_value(frozen["body"].clone()).unwrap();
                frozen["sha256"] =
                    json!(crate::hash::sha256_hex(&serde_json::to_vec(&body).unwrap()));
                fs::write(&path, serde_json::to_vec(&frozen).unwrap()).unwrap();
                let result = crate::execution::publication::round::Intent::load(&root);
                assert!(
                    matches!(result,Err(ref e) if e.to_string().contains("input population differs")),
                    "a self-consistent envelope checksum cannot hide a missing gate subject"
                );
            } else {
                let foreign =
                    fs::read_to_string(root.join(other)).unwrap() + "\nOperator refinement\n";
                fs::write(root.join(other), &foreign).unwrap();
                let intent = crate::execution::publication::round::Intent::load(&root)
                    .unwrap()
                    .unwrap();
                assert!(intent.apply(&root, |_| Ok(())).is_err());
                assert_eq!(fs::read_to_string(root.join(other)).unwrap(), foreign);
                assert_eq!(fs::read(&path).unwrap(), pending);
            }
            for (output, bytes) in outputs.iter().zip(before) {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).ok(),
                    bytes
                );
            }
            assert_eq!(server.requests().len(), 6);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_explicit_story_wireframe_override_preserves_the_real_review_and_reason() {
        let value = wireframe_value();
        let mut repaired = value.clone();
        repaired["diagrams"][0]["title"] = json!("Pilot invitation form");
        let critique=json!({"lens":"faithfulness","findings":[{"severity":"blocking","claim":"The invitation action label needs owner review.","evidence":{"kind":"contradiction","excerpt":"[ Send invitation ]","against":"AC1"},"fix":"Use the owner's agreed invitation action label."}]}).to_string();
        let (temp, engine, server) = ready_wireframes(
            value,
            vec![
                ScriptedCall::new("reviewer", &critique),
                ScriptedCall::new("repairer", &repaired.to_string()),
                ScriptedCall::new("reviewer", &critique),
            ],
        )
        .await;
        let root = temp.path().join("project");
        let config = fs::read_to_string(root.join("qboot.toml"))
            .unwrap()
            .replace("diagrams=[]", "diagrams=[\"faithfulness\"]");
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        let outcome = engine.run(refine_wireframes()).await.unwrap();
        let crate::engine::Outcome::Escalated { run_id, .. } = outcome else {
            panic!("expected the genuine critique-only escalation")
        };
        let reason = "The pilot owner confirms this invitation label.";
        let outcome = engine
            .run(Command::ResolveEscalation {
                run_id: run_id.clone(),
                action: crate::conduct::EscalationAction::AcceptOverride {
                    reason: reason.into(),
                },
            })
            .await
            .unwrap();
        assert!(matches!(outcome, crate::engine::Outcome::Drafted { .. }));
        let project = Project::load(&root).unwrap();
        let record = &project.state.review[&crate::planning::wireframe_dir("STORY-001")];
        assert_eq!(record.status, crate::review::ReviewStatus::Overridden);
        assert_eq!(record.reason.as_deref(), Some(reason));
        assert_eq!(record.run_id, run_id);
        assert!(
            crate::knowledge::store::Store::open_read(&root)
                .unwrap()
                .generated_question_pair("Q-STY-001", "story:STORY-001")
                .is_ok()
        );
        assert_eq!(server.requests().len(), 8);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    fn story_set_value() -> serde_json::Value {
        json!({"epics":[{"key":"tmp:1","title":"Onboarding","traces":["R-VIS-001"]}],"stories":[{"key":"tmp:2","epic":"tmp:1","title":"Invite a pilot","role":"Coordinator","capability":"invite a pilot","outcome":"the pilot can sign in","acceptance":[{"given":"a coordinator","when":"an invitation is sent","then":"the pilot gets a sign-in link","traces":["R-VIS-001"]}],"depends_on":[],"priority":1,"screens":["invite"],"walking_skeleton":true,"traces":["R-VIS-001"]}],"new_questions":playback_value()["new_questions"].clone()})
    }

    async fn ready_story_split(
        value: serde_json::Value,
        more: Vec<ScriptedCall>,
    ) -> (tempfile::TempDir, Engine, MockServer) {
        let mut analysis = analysis_value();
        analysis["contradictions"] = json!([]);
        let mut calls = vec![
            ScriptedCall::new("interviewer", &batch().to_string()),
            ScriptedCall::new("answer-analyst", &analysis.to_string()),
            ScriptedCall::new("story-splitter", &value.to_string()),
        ];
        calls.extend(more);
        let (temp, engine, server) = setup(calls, "generation-fixture").await;
        let root = temp.path().join("project");
        let config =
            fs::read_to_string(root.join("qboot.toml")).unwrap() + "\nanalysis=[]\nstory_set=[]\n";
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        engine
            .run(Command::SetAnswer {
                scope: "vision".into(),
                qid: "Q-VIS-001".into(),
                answer: "1".into(),
            })
            .await
            .unwrap();
        engine
            .run(Command::IngestAnswers {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        // Isolate backlog production without manufacturing any Approved record.
        engine
            .save_state(|s| s.get_mut(Layer::Backlog).state = crate::LayerState::Interviewing)
            .unwrap();
        (temp, engine, server)
    }

    fn close_backlog() -> Command {
        Command::CloseInterview {
            layer: Layer::Backlog,
            reason: Some("The owner has settled the story scope.".into()),
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_story_split_question_records_its_actual_parent_and_allocated_identities() {
        let (temp, engine, server) = ready_story_split(story_set_value(), vec![]).await;
        let outcome = engine.run(close_backlog()).await.unwrap();
        let crate::engine::Outcome::Drafted {
            documents,
            questions,
        } = outcome
        else {
            panic!("actual story split outcome")
        };
        assert_eq!(questions, vec!["Q-BLG-001"]);
        assert!(documents.contains(&"backlog/stories/STORY-001.md".into()));
        let root = temp.path().join("project");
        let project = Project::load(&root).unwrap();
        assert_eq!(project.backlog.epics[0].id, "E-001");
        assert_eq!(project.backlog.stories[0].id, "STORY-001");
        assert_eq!(
            project.layer_state(Layer::Backlog),
            crate::LayerState::Playback
        );
        let row = project
            .questions
            .items
            .iter()
            .find(|q| q.id == "Q-BLG-001")
            .unwrap();
        assert!(
            row.extra.contains_key("generation_operation"),
            "story split questions need their actual committed planning parent"
        );
        assert!(
            crate::knowledge::store::Store::open_read(&root)
                .unwrap()
                .generated_question_pair(&row.id, "backlog")
                .is_ok()
        );
        let raw = fs::read_to_string(root.join(crate::project::IDS)).unwrap();
        let stored = crate::ids::Ids::parse(crate::project::IDS, &raw).unwrap();
        assert_eq!(
            stored, project.ids,
            "the saved allocator includes every epic, story and question"
        );
        assert_eq!(server.requests().len(), 3);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    fn story_set_without_questions() -> serde_json::Value {
        let mut value = story_set_value();
        value["new_questions"] = json!([]);
        value
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn story_split_publication_recovers_every_file_candidate_id_and_layer_boundary() {
        for has_questions in [true, false] {
            let last = if has_questions { 14 } else { 12 };
            for point in 0..=last {
                let value = if has_questions {
                    story_set_value()
                } else {
                    story_set_without_questions()
                };
                let (temp, engine, server) = ready_story_split(value.clone(), vec![]).await;
                let root = temp.path().join("project");
                let store = crate::knowledge::store::Store::open_read(&root).unwrap();
                let old = store
                    .generated_question_pair("Q-VIS-001", "vision")
                    .unwrap();
                drop(store);
                *engine.inner.publication_fault.lock().unwrap() = Some(("backlog".into(), point));
                assert!(
                    engine.run(close_backlog()).await.is_err(),
                    "questions={has_questions} point={point}"
                );
                let path = root.join(".qboot/execution/publication.json");
                let pending = fs::read(&path).unwrap();
                let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
                let outputs = frozen["body"]["writes"].as_array().unwrap();
                assert_eq!(outputs.len(), last - 1);
                let readonly = Engine::open(&root, true).unwrap();
                assert_eq!(fs::read(&path).unwrap(), pending);
                drop(readonly);
                drop(engine);
                let recovered = Engine::open(&root, false).unwrap();
                assert!(!crate::execution::publication::pending(&root));
                for output in outputs {
                    assert_eq!(
                        fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                        output["content"].as_str().unwrap().as_bytes()
                    );
                }
                let project = Project::load(&root).unwrap();
                assert_eq!(
                    project.layer_state(Layer::Backlog),
                    crate::LayerState::Playback
                );
                assert_eq!(project.backlog.stories[0].id, "STORY-001");
                assert_eq!(project.backlog.epics[0].id, "E-001");
                assert_eq!(
                    project.state.get(Layer::Backlog).overrides.len(),
                    1,
                    "the genuine forced-close reason is retained"
                );
                let rec = &project.state.review[crate::planning::STORE];
                assert_eq!(rec.status, crate::review::ReviewStatus::Accepted);
                let ledger: crate::review::Ledger = toml::from_str(
                    &fs::read_to_string(root.join(crate::review::ledger_path(&rec.run_id)))
                        .unwrap(),
                )
                .unwrap();
                assert_eq!(ledger.kind, "story_set");
                assert_eq!(ledger.scope, "backlog");
                for document in frozen["body"]["document"]["documents"].as_array().unwrap() {
                    assert_eq!(
                        project.state.review[document.as_str().unwrap()].run_id,
                        rec.run_id
                    );
                }
                assert!(matches!(
                    recovered
                        .publish_reviewed_stories(value, ledger, None)
                        .unwrap(),
                    crate::engine::Outcome::Drafted { .. }
                ));
                let store = crate::knowledge::store::Store::open_read(&root).unwrap();
                assert_eq!(
                    store
                        .generated_question_pair("Q-VIS-001", "vision")
                        .unwrap(),
                    old
                );
                if has_questions {
                    assert!(
                        store
                            .generated_question_pair("Q-BLG-001", "backlog")
                            .is_ok()
                    );
                }
                let journal =
                    fs::read_to_string(root.join(crate::knowledge::store::generations::JOURNAL))
                        .unwrap();
                let receipt: serde_json::Value =
                    serde_json::from_str(journal.lines().last().unwrap()).unwrap();
                assert_eq!(
                    receipt["body"]["pairs"].as_object().unwrap().len(),
                    usize::from(has_questions)
                );
                assert_eq!(server.requests().len(), 3);
                assert!(server.failures().is_empty(), "{:?}", server.failures());
            }
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_historical_story_split_retry_preserves_later_answers_and_reopened_state() {
        let value = story_set_value();
        let (temp, engine, server) = ready_story_split(value.clone(), vec![]).await;
        let outcome = engine.run(close_backlog()).await.unwrap();
        let root = temp.path().join("project");
        let project = Project::load(&root).unwrap();
        let rec = &project.state.review[crate::planning::STORE];
        let ledger: crate::review::Ledger = toml::from_str(
            &fs::read_to_string(root.join(crate::review::ledger_path(&rec.run_id))).unwrap(),
        )
        .unwrap();
        engine
            .run(Command::Reopen {
                layer: Layer::Backlog,
            })
            .await
            .unwrap();
        engine
            .run(Command::SetAnswer {
                scope: "backlog".into(),
                qid: "Q-BLG-001".into(),
                answer: "Pilot user".into(),
            })
            .await
            .unwrap();
        let paths = [
            QUESTIONS,
            crate::project::IDS,
            crate::project::STATE,
            "docs/interview/backlog/adhoc.md",
            crate::planning::STORE,
            "backlog/stories/STORY-001.md",
            crate::knowledge::store::generations::JOURNAL,
            crate::knowledge::store::generations::CHECKPOINT,
        ];
        let before: Vec<_> = paths
            .iter()
            .map(|p| fs::read(root.join(p)).unwrap())
            .collect();
        let retry = engine
            .publish_reviewed_stories(value, ledger, None)
            .unwrap();
        assert_eq!(
            serde_json::to_value(retry).unwrap(),
            serde_json::to_value(outcome).unwrap()
        );
        for (path, bytes) in paths.iter().zip(before) {
            assert_eq!(fs::read(root.join(path)).unwrap(), bytes);
        }
        assert_eq!(server.requests().len(), 3);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn authored_and_verified_critic_split_questions_keep_their_shared_real_parent() {
        let critique=json!({"lens":"scope","findings":[{"severity":"blocking","claim":"Invitation cancellation needs an explicit decision.","evidence":{"kind":"excerpt","doc":"backlog/stories/STORY-001.md","excerpt":"Invite a pilot"},"question_for_user":framed_value()}]}).to_string();
        for authored in [true, false] {
            let value = if authored {
                story_set_value()
            } else {
                story_set_without_questions()
            };
            let (temp, engine, server) =
                ready_story_split(value, vec![ScriptedCall::new("reviewer", &critique)]).await;
            let root = temp.path().join("project");
            let config = fs::read_to_string(root.join("qboot.toml"))
                .unwrap()
                .replace("story_set=[]", "story_set=[\"scope\"]");
            engine.write("qboot.toml", config.as_bytes()).unwrap();
            engine.run(Command::Reload).await.unwrap();
            let outcome = engine.run(close_backlog()).await.unwrap();
            let crate::engine::Outcome::Drafted { questions, .. } = outcome else {
                panic!("actual planning outcome")
            };
            assert_eq!(questions.len(), usize::from(authored));
            let project = Project::load(&root).unwrap();
            let rows: Vec<_> = project
                .questions
                .items
                .iter()
                .filter(|q| q.layer == "backlog")
                .collect();
            assert_eq!(rows.len(), usize::from(authored) + 1);
            let critic = rows.last().unwrap();
            assert!(critic.extra.contains_key("review_finding"));
            assert!(critic.extra.contains_key("review_source_run"));
            let store = crate::knowledge::store::Store::open_read(&root).unwrap();
            for row in &rows {
                assert!(store.generated_question_pair(&row.id, "backlog").is_ok());
            }
            if authored {
                assert_eq!(
                    rows[0].extra["generation_operation"],
                    critic.extra["generation_operation"]
                );
            }
            assert_eq!(server.requests().len(), 4);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
        }
    }

    fn split_replacement_values() -> (serde_json::Value, serde_json::Value) {
        let mut first = story_set_value();
        let mut other = first["stories"][0].clone();
        other["key"] = json!("tmp:3");
        other["title"] = json!("Confirm a pilot invitation");
        other["walking_skeleton"] = json!(false);
        other["screens"] = json!(["confirm"]);
        first["stories"].as_array_mut().unwrap().push(other);
        let mut next = story_set_without_questions();
        let mut added = next["stories"][0].clone();
        added["key"] = json!("tmp:3");
        added["title"] = json!("Resend a pilot invitation");
        added["walking_skeleton"] = json!(false);
        added["screens"] = json!(["resend"]);
        added["depends_on"] = json!(["tmp:2"]);
        next["stories"].as_array_mut().unwrap().push(added);
        (first, next)
    }

    async fn ready_story_replacement() -> (tempfile::TempDir, Engine, MockServer) {
        let (first, next) = split_replacement_values();
        let fixture = ready_story_split(
            first,
            vec![ScriptedCall::new("story-splitter", &next.to_string())],
        )
        .await;
        fixture.1.run(close_backlog()).await.unwrap();
        let root = fixture.0.path().join("project");
        let path = crate::planning::story_path("STORY-001");
        let text = fs::read_to_string(root.join(&path)).unwrap();
        let text = crate::planning::replace_section(
            &text,
            "Out of scope",
            "Keep existing pilot accounts.",
        );
        fs::write(root.join(path), text).unwrap();
        fixture.1.run(Command::Reload).await.unwrap();
        fixture
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_story_resplit_recovers_every_removal_boundary_without_losing_human_sections_or_reusing_ids()
     {
        for point in 0..=14 {
            let (temp, engine, server) = ready_story_replacement().await;
            let root = temp.path().join("project");
            let removed = "backlog/stories/STORY-002.md";
            let original = fs::read(root.join(removed)).unwrap();
            let store = crate::knowledge::store::Store::open_read(&root).unwrap();
            let pair = store
                .generated_question_pair("Q-BLG-001", "backlog")
                .unwrap();
            drop(store);
            *engine.inner.publication_fault.lock().unwrap() = Some(("backlog".into(), point));
            assert!(engine.run(Command::Split).await.is_err(), "point={point}");
            let pending = fs::read(root.join(".qboot/execution/publication.json")).unwrap();
            let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            let outputs = frozen["body"]["writes"].as_array().unwrap();
            assert_eq!(outputs.len(), 12);
            assert_eq!(frozen["body"]["removals"].as_array().unwrap().len(), 1);
            drop(engine);
            let recovered = Engine::open(&root, false).unwrap();
            for output in outputs {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                    output["content"].as_str().unwrap().as_bytes()
                );
            }
            assert!(!root.join(removed).exists());
            let project = Project::load(&root).unwrap();
            assert_eq!(
                project
                    .backlog
                    .stories
                    .iter()
                    .map(|s| s.id.as_str())
                    .collect::<Vec<_>>(),
                vec!["STORY-001", "STORY-003"]
            );
            assert_eq!(project.backlog.stories[1].depends_on, vec!["STORY-001"]);
            assert_eq!(project.backlog.epics[0].id, "E-001");
            let kept = crate::planning::StoryDoc::read(&project, "STORY-001").unwrap();
            assert!(kept.text.contains("Keep existing pilot accounts."));
            let hash = crate::hash::sha256_hex(&original);
            assert_eq!(
                fs::read(root.join(format!(".qboot/knowledge/objects/{hash}"))).unwrap(),
                original
            );
            assert!(project.state.project.artifact_removals.contains(removed));
            assert!(!project.state.project.artifact_writes.contains_key(removed));
            assert_eq!(
                crate::knowledge::store::Store::open_read(&root)
                    .unwrap()
                    .generated_question_pair("Q-BLG-001", "backlog")
                    .unwrap(),
                pair
            );
            assert_eq!(
                recovered.project().layer_state(Layer::Backlog),
                crate::LayerState::Playback
            );
            assert_eq!(server.requests().len(), 4);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn foreign_story_edits_and_missing_originals_block_all_remaining_split_writes() {
        for damage in [
            "removed_story",
            "kept_story",
            "retained_original",
            "payload",
        ] {
            let (temp, engine, server) = ready_story_replacement().await;
            let root = temp.path().join("project");
            *engine.inner.publication_fault.lock().unwrap() = Some(("backlog".into(), 0));
            assert!(engine.run(Command::Split).await.is_err());
            let path = root.join(".qboot/execution/publication.json");
            let pending = fs::read(&path).unwrap();
            let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            let outputs = frozen["body"]["writes"].as_array().unwrap();
            match damage {
                "removed_story" | "kept_story" => {
                    let target = if damage == "removed_story" {
                        "backlog/stories/STORY-002.md"
                    } else {
                        "backlog/stories/STORY-001.md"
                    };
                    let text =
                        fs::read_to_string(root.join(target)).unwrap() + "\nLater operator edits\n";
                    fs::write(root.join(target), text).unwrap();
                }
                "retained_original" => {
                    let hash = frozen["body"]["removals"][0]["before"]["sha256"]
                        .as_str()
                        .unwrap();
                    fs::remove_file(root.join(format!(".qboot/knowledge/objects/{hash}"))).unwrap();
                }
                _ => {
                    fs::remove_file(
                        root.join(outputs.last().unwrap()["payload"].as_str().unwrap()),
                    )
                    .unwrap();
                }
            }
            let before: Vec<_> = outputs
                .iter()
                .map(|o| fs::read(root.join(o["path"].as_str().unwrap())).ok())
                .collect();
            let removed_before = fs::read(root.join("backlog/stories/STORY-002.md")).unwrap();
            let intent = crate::execution::publication::round::Intent::load(&root)
                .unwrap()
                .unwrap();
            assert!(intent.apply(&root, |_| Ok(())).is_err(), "{damage}");
            for (output, bytes) in outputs.iter().zip(before) {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).ok(),
                    bytes,
                    "{damage}"
                );
            }
            assert_eq!(
                fs::read(root.join("backlog/stories/STORY-002.md")).unwrap(),
                removed_before
            );
            assert_eq!(fs::read(path).unwrap(), pending);
            assert_eq!(server.requests().len(), 4);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_story_split_cannot_adopt_an_uploaded_file_as_backlog_write_authority() {
        let (temp, engine, server) = ready_story_split(story_set_without_questions(), vec![]).await;
        let root = temp.path().join("project");
        let path = root.join(crate::planning::STORE);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let original = b"# Operator reference, not an adopted backlog\n";
        fs::write(&path, original).unwrap();
        engine.run(Command::Reload).await.unwrap();
        let result = engine.run(close_backlog()).await;
        assert!(
            result.is_err(),
            "An observed upload cannot grant canonical backlog write authority: {result:?}"
        );
        assert_eq!(fs::read(path).unwrap(), original);
        assert_eq!(
            server.requests().len(),
            2,
            "refuse before the story-splitter call"
        );
        assert_eq!(server.remaining(), 1);
        assert!(!root.join("backlog/stories/STORY-001.md").exists());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_explicit_story_split_override_preserves_its_actual_review_and_close_reason() {
        let value = story_set_value();
        let mut repaired = value.clone();
        repaired["stories"][0]["outcome"] = json!("the pilot can sign in to the application");
        let critique=json!({"lens":"scope","findings":[{"severity":"blocking","claim":"The invitation wording needs owner review.","evidence":{"kind":"excerpt","doc":"backlog/stories/STORY-001.md","excerpt":"Invite a pilot"},"fix":"Confirm the pilot invitation label with the owner."}]}).to_string();
        let (temp, engine, server) = ready_story_split(
            value,
            vec![
                ScriptedCall::new("reviewer", &critique),
                ScriptedCall::new("repairer", &repaired.to_string()),
                ScriptedCall::new("reviewer", &critique),
            ],
        )
        .await;
        let root = temp.path().join("project");
        let config = fs::read_to_string(root.join("qboot.toml"))
            .unwrap()
            .replace("story_set=[]", "story_set=[\"scope\"]");
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        let outcome = engine.run(close_backlog()).await.unwrap();
        let crate::engine::Outcome::Escalated { run_id, .. } = outcome else {
            panic!("expected an actual critique-only escalation")
        };
        let reason = "The pilot owner confirms this invitation label.";
        let outcome = engine
            .run(Command::ResolveEscalation {
                run_id: run_id.clone(),
                action: crate::conduct::EscalationAction::AcceptOverride {
                    reason: reason.into(),
                },
            })
            .await
            .unwrap();
        assert!(matches!(outcome, crate::engine::Outcome::Drafted { .. }));
        let project = Project::load(&root).unwrap();
        let rec = &project.state.review[crate::planning::STORE];
        assert_eq!(rec.status, crate::review::ReviewStatus::Overridden);
        assert_eq!(rec.reason.as_deref(), Some(reason));
        assert_eq!(rec.run_id, run_id);
        assert_eq!(
            project.layer_state(Layer::Backlog),
            crate::LayerState::Playback
        );
        assert_eq!(
            project.state.get(Layer::Backlog).overrides[0].reason,
            "The owner has settled the story scope."
        );
        assert!(
            crate::knowledge::store::Store::open_read(&root)
                .unwrap()
                .generated_question_pair("Q-BLG-001", "backlog")
                .is_ok()
        );
        assert_eq!(server.requests().len(), 6);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_split_with_missing_original_story_subjects_fails_even_with_a_consistent_envelope_checksum()
     {
        let (temp, engine, server) = ready_story_replacement().await;
        let root = temp.path().join("project");
        *engine.inner.publication_fault.lock().unwrap() = Some(("backlog".into(), 0));
        assert!(engine.run(Command::Split).await.is_err());
        let path = root.join(".qboot/execution/publication.json");
        let mut frozen: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let outputs = frozen["body"]["writes"].as_array().unwrap().clone();
        let before: Vec<_> = outputs
            .iter()
            .map(|o| fs::read(root.join(o["path"].as_str().unwrap())).ok())
            .collect();
        frozen["body"]["split"]["files"]
            .as_object_mut()
            .unwrap()
            .remove("backlog/stories/STORY-001.md");
        let body: crate::execution::publication::round::Intent =
            serde_json::from_value(frozen["body"].clone()).unwrap();
        frozen["sha256"] = json!(crate::hash::sha256_hex(&serde_json::to_vec(&body).unwrap()));
        fs::write(&path, serde_json::to_vec(&frozen).unwrap()).unwrap();
        let result = crate::execution::publication::round::Intent::load(&root);
        assert!(
            matches!(result,Err(ref e) if e.to_string().contains("every original story file")),
            "a checksum cannot confer a complete source population"
        );
        for (output, bytes) in outputs.iter().zip(before) {
            assert_eq!(
                fs::read(root.join(output["path"].as_str().unwrap())).ok(),
                bytes
            );
        }
        assert_eq!(server.requests().len(), 4);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn retained_story_rendering_refuses_unknown_links_without_allocating_ids_or_panicking() {
        let (temp, engine, server) = ready_story_split(story_set_without_questions(), vec![]).await;
        let root = temp.path().join("project");
        let (inputs, _) = crate::planning::split_inputs::SplitInputs::capture(
            &engine.project(),
            &mut crate::execution::publication::batch::ReadBudget::new(128 * 1024 * 1024),
        )
        .unwrap();
        for link in ["epic", "depends_on", "duplicate"] {
            let mut value = story_set_without_questions();
            match link {
                "epic" => value["stories"][0]["epic"] = json!("tmp:99"),
                "depends_on" => value["stories"][0]["depends_on"] = json!(["tmp:99"]),
                _ => value["stories"][0]["key"] = json!("tmp:1"),
            };
            let set = serde_json::from_value(value).unwrap();
            let mut ids = engine.project().ids.clone();
            let before = ids.clone();
            assert!(inputs.documents(&set, &mut ids).is_err(), "{link}");
            assert_eq!(ids, before);
            assert!(!root.join("backlog/stories/STORY-001.md").exists());
        }
        assert_eq!(server.requests().len(), 2);
        assert_eq!(server.remaining(), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn observing_an_uploaded_document_does_not_grant_publication_write_authority() {
        let (temp, engine, server) = ready_draft(document_value(), vec![]).await;
        let root = temp.path().join("project");
        let mut reference = document_value();
        reference["new_questions"] = json!([]);
        reference["documents"][0]["sections"][0]["blocks"][0]["traces"] = json!(["R-VIS-001"]);
        let reference: crate::docs::SpecDraft = serde_json::from_value(reference).unwrap();
        let original = crate::docs::render("vision", &reference.documents[0], 1);
        let path = root.join("docs/vision.md");
        fs::write(&path, &original).unwrap();
        let prompt = root.join(".qboot/prompts/spec-writer.md");
        let text = fs::read_to_string(&prompt).unwrap();
        let text=text.replacen("\n+++\n","\n[[slot]]\nname='Uploaded reference'\nsource='file:docs/vision.md'\npriority=1\n+++\n",1);
        fs::write(prompt, text).unwrap();
        engine.run(Command::Reload).await.unwrap();
        assert!(!engine.project().registered_artifact("docs/vision.md"));
        let result = engine
            .run(Command::Draft {
                layer: Layer::Vision,
            })
            .await;
        assert!(
            matches!(result,Err(ref e) if e.to_string().contains("uploaded source")),
            "An observed reference cannot grant write authority: {result:?}"
        );
        assert_eq!(fs::read_to_string(path).unwrap(), original);
        assert!(!crate::execution::publication::pending(&root));
        let requests = server.requests();
        assert_eq!(requests.len(), 4);
        assert!(
            requests
                .last()
                .unwrap()
                .messages()
                .iter()
                .any(|(_, text)| text.contains("Uploaded reference") && text.contains(&original)),
            "the reference must actually have been read and witnessed in the model call"
        );
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    fn refinement_test_list() -> serde_json::Value {
        json!({"story":"STORY-001","tests":[{"name":"invite_sends_link","given":"a coordinator","when":"an invitation is sent","then":"a sign-in link is queued","covers":["AC1"]}]})
    }

    fn refinement_task_cards() -> serde_json::Value {
        json!({"tasks":[{"key":"tmp:1","title":"Queue invitation","story":"STORY-001","files":["new:src/invite.rs"],"contract":{"language":"rust","code":"fn invite() -> Result<(), Error>;"},"behaviour":[{"text":"Queue the sign-in link","traces":["AC1"]}],"tests":[{"name":"invite_sends_link","covers":["AC1"]}],"edge_cases":[],"depends_on":[],"est_lines":80,"context_files":["CONVENTIONS.md"]}]})
    }

    async fn ready_refinement(
        kind: &str,
        value: serde_json::Value,
        more: Vec<ScriptedCall>,
    ) -> (tempfile::TempDir, Engine, MockServer) {
        let mut calls = vec![ScriptedCall::new(
            if kind == "test_list" {
                "test-lister"
            } else {
                "task-carder"
            },
            &value.to_string(),
        )];
        calls.extend(more);
        let fixture =
            ready_wireframes_inner(wireframe_without_questions(), calls, kind == "task_cards")
                .await;
        fixture.1.run(refine_wireframes()).await.unwrap();
        fixture
    }

    fn refine_artifact(kind: &str) -> Command {
        Command::Refine {
            story: "STORY-001".into(),
            step: if kind == "test_list" {
                crate::planning::RefineStep::Tests
            } else {
                crate::planning::RefineStep::Tasks
            },
        }
    }

    async fn check_refinement_review_parent(kind: &str) {
        let (lens, doc, excerpt, value) = if kind == "test_list" {
            (
                "edge_cases",
                "backlog/stories/STORY-001.md",
                "invite_sends_link",
                refinement_test_list(),
            )
        } else {
            (
                "completeness",
                "backlog/tasks/TASK-001.md",
                "Queue invitation",
                refinement_task_cards(),
            )
        };
        let critique=json!({"lens":lens,"findings":[{"severity":"blocking","claim":"Invitation cancellation needs an explicit decision.","evidence":{"kind":"excerpt","doc":doc,"excerpt":excerpt},"question_for_user":framed_value()}]}).to_string();
        let (temp, engine, server) =
            ready_refinement(kind, value, vec![ScriptedCall::new("reviewer", &critique)]).await;
        let root = temp.path().join("project");
        let config = fs::read_to_string(root.join("qboot.toml")).unwrap();
        let config = if kind == "test_list" {
            config.replace("test_list=[]", "test_list=[\"edge_cases\"]")
        } else {
            config + "\ntask_cards=[\"completeness\"]\n"
        };
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        let outcome = engine.run(refine_artifact(kind)).await.unwrap();
        assert!(
            matches!(outcome,crate::engine::Outcome::Drafted{questions,..} if questions.is_empty()),
            "critic questions do not change the author-owned outcome"
        );
        let project = Project::load(&root).unwrap();
        let row = project
            .questions
            .items
            .iter()
            .find(|q| q.id == "Q-STY-001")
            .unwrap();
        assert!(
            row.extra.contains_key("generation_operation"),
            "{kind} decisions need their actual complete planning parent"
        );
        assert!(
            crate::knowledge::store::Store::open_read(&root)
                .unwrap()
                .generated_question_pair(&row.id, "story:STORY-001")
                .is_ok()
        );
        let key = if kind == "test_list" {
            crate::planning::tests_key("STORY-001")
        } else {
            crate::planning::tasks_key("STORY-001")
        };
        let run = &project.state.review[&key].run_id;
        let ledger: crate::review::Ledger = toml::from_str(
            &fs::read_to_string(root.join(crate::review::ledger_path(run))).unwrap(),
        )
        .unwrap();
        assert_eq!(ledger.kind, kind);
        assert_eq!(row.extra["review_source_run"].as_str(), Some(run.as_str()));
        assert_eq!(
            server.requests().len(),
            if kind == "test_list" { 7 } else { 8 }
        );
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_list_review_questions_record_the_actual_parent() {
        check_refinement_review_parent("test_list").await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn task_card_review_questions_record_the_actual_parent() {
        check_refinement_review_parent("task_cards").await;
    }

    async fn configure_refinement_lens(
        engine: &Engine,
        root: &std::path::Path,
        kind: &str,
        enabled: bool,
    ) {
        let config = fs::read_to_string(root.join("qboot.toml")).unwrap();
        let config = if kind == "test_list" {
            config.replace(
                "test_list=[]",
                if enabled {
                    "test_list=[\"edge_cases\"]"
                } else {
                    "test_list=[]"
                },
            )
        } else {
            config
                + if enabled {
                    "\ntask_cards=[\"completeness\"]\n"
                } else {
                    "\ntask_cards=[]\n"
                }
        };
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
    }

    fn refinement_critique(kind: &str) -> String {
        let (lens, doc, excerpt) = if kind == "test_list" {
            (
                "edge_cases",
                "backlog/stories/STORY-001.md",
                "invite_sends_link",
            )
        } else {
            (
                "completeness",
                "backlog/tasks/TASK-001.md",
                "Queue invitation",
            )
        };
        json!({"lens":lens,"findings":[{"severity":"blocking","claim":"Invitation cancellation needs an explicit decision.","evidence":{"kind":"excerpt","doc":doc,"excerpt":excerpt},"question_for_user":framed_value()}]}).to_string()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn refinement_publication_recovers_every_candidate_question_id_and_readiness_boundary() {
        for kind in ["test_list", "task_cards"] {
            for questions in [false, true] {
                let writes = match (kind, questions) {
                    ("test_list", false) => 9,
                    ("test_list", true) => 11,
                    ("task_cards", false) => 10,
                    _ => 12,
                };
                for point in 0..=writes + 1 {
                    let value = if kind == "test_list" {
                        refinement_test_list()
                    } else {
                        refinement_task_cards()
                    };
                    let more = if questions {
                        vec![ScriptedCall::new("reviewer", &refinement_critique(kind))]
                    } else {
                        vec![]
                    };
                    let (temp, engine, server) = ready_refinement(kind, value.clone(), more).await;
                    let root = temp.path().join("project");
                    configure_refinement_lens(&engine, &root, kind, questions).await;
                    let store = crate::knowledge::store::Store::open_read(&root).unwrap();
                    let old = store
                        .generated_question_pair("Q-VIS-001", "vision")
                        .unwrap();
                    drop(store);
                    *engine.inner.publication_fault.lock().unwrap() =
                        Some(("story:STORY-001".into(), point));
                    assert!(
                        engine.run(refine_artifact(kind)).await.is_err(),
                        "{kind} questions={questions} point={point}"
                    );
                    let path = root.join(".qboot/execution/publication.json");
                    let pending = fs::read(&path).unwrap();
                    let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
                    let outputs = frozen["body"]["writes"].as_array().unwrap();
                    assert_eq!(outputs.len(), writes);
                    let readonly = Engine::open(&root, true).unwrap();
                    assert_eq!(fs::read(&path).unwrap(), pending);
                    drop(readonly);
                    drop(engine);
                    let recovered = Engine::open(&root, false).unwrap();
                    assert!(!crate::execution::publication::pending(&root));
                    for output in outputs {
                        assert_eq!(
                            fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                            output["content"].as_str().unwrap().as_bytes()
                        );
                    }
                    let project = Project::load(&root).unwrap();
                    let expected = if kind == "test_list" && questions {
                        crate::LayerState::Drafting
                    } else {
                        crate::LayerState::Review
                    };
                    assert_eq!(project.layer_state(Layer::Backlog), expected);
                    let key = if kind == "test_list" {
                        crate::planning::tests_key("STORY-001")
                    } else {
                        crate::planning::tasks_key("STORY-001")
                    };
                    let record = &project.state.review[&key];
                    let ledger: crate::review::Ledger = toml::from_str(
                        &fs::read_to_string(root.join(crate::review::ledger_path(&record.run_id)))
                            .unwrap(),
                    )
                    .unwrap();
                    assert_eq!(ledger.kind, kind);
                    assert_eq!(ledger.scope, "story:STORY-001");
                    for document in frozen["body"]["document"]["documents"].as_array().unwrap() {
                        assert_eq!(
                            project.state.review[document.as_str().unwrap()].run_id,
                            record.run_id
                        );
                    }
                    assert!(matches!(
                        recovered
                            .publish_reviewed_refinement(value, ledger, None)
                            .unwrap(),
                        crate::engine::Outcome::Drafted { .. }
                    ));
                    let store = crate::knowledge::store::Store::open_read(&root).unwrap();
                    assert_eq!(
                        store
                            .generated_question_pair("Q-VIS-001", "vision")
                            .unwrap(),
                        old
                    );
                    if questions {
                        assert!(
                            store
                                .generated_question_pair("Q-STY-001", "story:STORY-001")
                                .is_ok()
                        );
                    }
                    if kind == "task_cards" {
                        assert!(root.join("backlog/tasks/TASK-001.md").is_file());
                        let task = crate::planning::TaskDoc::read(&project, "TASK-001").unwrap();
                        assert_eq!(task.story, "STORY-001");
                    }
                    let journal = fs::read_to_string(
                        root.join(crate::knowledge::store::generations::JOURNAL),
                    )
                    .unwrap();
                    let receipt: serde_json::Value =
                        serde_json::from_str(journal.lines().last().unwrap()).unwrap();
                    assert_eq!(
                        receipt["body"]["pairs"].as_object().unwrap().len(),
                        usize::from(questions)
                    );
                    assert_eq!(
                        server.requests().len(),
                        if kind == "test_list" { 6 } else { 7 } + usize::from(questions)
                    );
                    assert!(server.failures().is_empty(), "{:?}", server.failures());
                }
            }
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn refinement_historical_retry_preserves_later_answers_and_reopened_story_state() {
        for kind in ["test_list", "task_cards"] {
            let value = if kind == "test_list" {
                refinement_test_list()
            } else {
                refinement_task_cards()
            };
            let (temp, engine, server) = ready_refinement(
                kind,
                value.clone(),
                vec![ScriptedCall::new("reviewer", &refinement_critique(kind))],
            )
            .await;
            let root = temp.path().join("project");
            configure_refinement_lens(&engine, &root, kind, true).await;
            let outcome = engine.run(refine_artifact(kind)).await.unwrap();
            let project = Project::load(&root).unwrap();
            let key = if kind == "test_list" {
                crate::planning::tests_key("STORY-001")
            } else {
                crate::planning::tasks_key("STORY-001")
            };
            let run = &project.state.review[&key].run_id;
            let ledger: crate::review::Ledger = toml::from_str(
                &fs::read_to_string(root.join(crate::review::ledger_path(run))).unwrap(),
            )
            .unwrap();
            engine
                .run(Command::Refine {
                    story: "STORY-001".into(),
                    step: crate::planning::RefineStep::Interview,
                })
                .await
                .unwrap();
            engine
                .run(Command::SetAnswer {
                    scope: "story:STORY-001".into(),
                    qid: "Q-STY-001".into(),
                    answer: "Pilot user".into(),
                })
                .await
                .unwrap();
            let paths = [
                QUESTIONS,
                crate::project::IDS,
                crate::project::STATE,
                "docs/interview/story/STORY-001/adhoc.md",
                "backlog/stories/STORY-001.md",
                crate::planning::STORE,
                crate::knowledge::store::generations::JOURNAL,
                crate::knowledge::store::generations::CHECKPOINT,
            ];
            let before: Vec<_> = paths
                .iter()
                .map(|p| fs::read(root.join(p)).unwrap())
                .collect();
            let retry = engine
                .publish_reviewed_refinement(value, ledger, None)
                .unwrap();
            assert_eq!(
                serde_json::to_value(retry).unwrap(),
                serde_json::to_value(outcome).unwrap()
            );
            for (path, bytes) in paths.iter().zip(before) {
                assert_eq!(fs::read(root.join(path)).unwrap(), bytes);
            }
            assert_eq!(
                server.requests().len(),
                if kind == "test_list" { 7 } else { 8 }
            );
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn replacing_task_cards_recovers_every_owned_removal_and_retains_originals() {
        let value = refinement_task_cards();
        let mut next = value.clone();
        next["tasks"][0]["title"] = json!("Queue a pilot invitation");
        for point in 0..=12 {
            let (temp, engine, server) = ready_refinement(
                "task_cards",
                value.clone(),
                vec![ScriptedCall::new("task-carder", &next.to_string())],
            )
            .await;
            let root = temp.path().join("project");
            configure_refinement_lens(&engine, &root, "task_cards", false).await;
            engine.run(refine_artifact("task_cards")).await.unwrap();
            let original = fs::read(root.join("backlog/tasks/TASK-001.md")).unwrap();
            let story = fs::read_to_string(root.join("backlog/stories/STORY-001.md")).unwrap();
            let story = crate::planning::replace_section(
                &story,
                "Out of scope",
                "Keep existing pilot accounts.",
            );
            fs::write(root.join("backlog/stories/STORY-001.md"), story).unwrap();
            engine.run(Command::Reload).await.unwrap();
            *engine.inner.publication_fault.lock().unwrap() =
                Some(("story:STORY-001".into(), point));
            assert!(
                engine.run(refine_artifact("task_cards")).await.is_err(),
                "point={point}"
            );
            let frozen: serde_json::Value = serde_json::from_slice(
                &fs::read(root.join(".qboot/execution/publication.json")).unwrap(),
            )
            .unwrap();
            let outputs = frozen["body"]["writes"].as_array().unwrap();
            assert_eq!(outputs.len(), 10);
            assert_eq!(frozen["body"]["removals"].as_array().unwrap().len(), 1);
            drop(engine);
            let recovered = Engine::open(&root, false).unwrap();
            for output in outputs {
                assert_eq!(
                    fs::read(root.join(output["path"].as_str().unwrap())).unwrap(),
                    output["content"].as_str().unwrap().as_bytes()
                );
            }
            assert!(!root.join("backlog/tasks/TASK-001.md").exists());
            let project = Project::load(&root).unwrap();
            let story = crate::planning::StoryDoc::read(&project, "STORY-001").unwrap();
            assert_eq!(story.tasks, vec!["TASK-002"]);
            assert!(story.text.contains("Keep existing pilot accounts."));
            let task = crate::planning::TaskDoc::read(&project, "TASK-002").unwrap();
            assert_eq!(task.story, "STORY-001");
            assert_eq!(
                fs::read(root.join(format!(
                    ".qboot/knowledge/objects/{}",
                    crate::hash::sha256_hex(&original)
                )))
                .unwrap(),
                original
            );
            assert!(
                project
                    .state
                    .project
                    .artifact_removals
                    .contains("backlog/tasks/TASK-001.md")
            );
            assert_eq!(
                recovered.project().layer_state(Layer::Backlog),
                crate::LayerState::Review
            );
            assert_eq!(server.requests().len(), 8);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
        }
    }

    async fn ready_owned_cards_for_two_stories() -> (tempfile::TempDir, Engine, MockServer) {
        let first = refinement_task_cards();
        let mut second_tests = refinement_test_list();
        second_tests["story"] = json!("STORY-002");
        let mut second_frame = wireframe_without_questions();
        second_frame["diagrams"][0]["name"] = json!("story-002-confirm");
        let mut second_cards = first.clone();
        second_cards["tasks"][0]["story"] = json!("STORY-002");
        second_cards["tasks"][0]["files"] = json!(["new:src/confirm.rs"]);
        let calls = vec![
            ScriptedCall::new("task-carder", &first.to_string()),
            ScriptedCall::new("test-lister", &second_tests.to_string()),
            ScriptedCall::new("wireframer", &second_frame.to_string()),
            ScriptedCall::new("task-carder", &second_cards.to_string()),
            ScriptedCall::new("task-carder", &first.to_string()),
        ];
        let fixture =
            ready_wireframes_for_backlog(wireframe_without_questions(), calls, true, true).await;
        let root = fixture.0.path().join("project");
        configure_refinement_lens(&fixture.1, &root, "task_cards", false).await;
        fixture.1.run(refine_wireframes()).await.unwrap();
        fixture.1.run(refine_artifact("task_cards")).await.unwrap();
        fixture
            .1
            .run(Command::Refine {
                story: "STORY-002".into(),
                step: crate::planning::RefineStep::Interview,
            })
            .await
            .unwrap();
        fixture
            .1
            .run(Command::CloseStoryInterview {
                story: "STORY-002".into(),
                reason: Some("The owner has settled this story's scope.".into()),
            })
            .await
            .unwrap();
        for step in [
            crate::planning::RefineStep::Tests,
            crate::planning::RefineStep::Wireframes,
            crate::planning::RefineStep::Tasks,
        ] {
            fixture
                .1
                .run(Command::Refine {
                    story: "STORY-002".into(),
                    step,
                })
                .await
                .unwrap();
        }
        let project = Project::load(&root).unwrap();
        assert_eq!(
            crate::planning::TaskDoc::read(&project, "TASK-001")
                .unwrap()
                .story,
            "STORY-001"
        );
        assert_eq!(
            crate::planning::TaskDoc::read(&project, "TASK-002")
                .unwrap()
                .story,
            "STORY-002"
        );
        fixture
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_story_link_cannot_authorize_removal_of_another_storys_real_reviewed_card() {
        let (temp, engine, server) = ready_owned_cards_for_two_stories().await;
        let root = temp.path().join("project");
        let path = root.join("backlog/stories/STORY-001.md");
        let text = fs::read_to_string(&path).unwrap();
        let text = crate::planning::replace_section(&text, "Tasks", "- TASK-002");
        fs::write(&path, text).unwrap();
        engine.run(Command::Reload).await.unwrap();
        let first = fs::read(root.join("backlog/tasks/TASK-001.md")).unwrap();
        let second = fs::read(root.join("backlog/tasks/TASK-002.md")).unwrap();
        let result = engine.run(refine_artifact("task_cards")).await;
        assert!(
            matches!(result,Err(ref e) if e.to_string().contains("does not belong")),
            "a Tasks link cannot grant removal ownership: {result:?}"
        );
        assert_eq!(
            fs::read(root.join("backlog/tasks/TASK-001.md")).unwrap(),
            first
        );
        assert_eq!(
            fs::read(root.join("backlog/tasks/TASK-002.md")).unwrap(),
            second
        );
        assert!(!root.join("backlog/tasks/TASK-003.md").exists());
        assert_eq!(server.requests().len(), 10);
        assert_eq!(server.remaining(), 1);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn replacing_cards_cannot_leave_another_storys_retained_dependency_dangling() {
        let (temp, engine, server) = ready_owned_cards_for_two_stories().await;
        let root = temp.path().join("project");
        let path = root.join("backlog/tasks/TASK-002.md");
        let text = fs::read_to_string(&path).unwrap();
        let text = text.replacen("depends=\"\"", "depends=\"TASK-001\"", 1);
        fs::write(&path, &text).unwrap();
        engine.run(Command::Reload).await.unwrap();
        let project = engine.project().clone();
        assert_eq!(
            crate::planning::TaskDoc::read(&project, "TASK-002")
                .unwrap()
                .depends_on,
            vec!["TASK-001"]
        );
        let old = fs::read(root.join("backlog/tasks/TASK-001.md")).unwrap();
        let result = engine.run(refine_artifact("task_cards")).await;
        assert!(
            matches!(result, Err(ref e) if e.to_string().contains("retained task")),
            "replacement must preserve retained dependencies: {result:?}"
        );
        assert_eq!(
            fs::read(root.join("backlog/tasks/TASK-001.md")).unwrap(),
            old
        );
        assert_eq!(fs::read_to_string(path).unwrap(), text);
        assert!(!root.join("backlog/tasks/TASK-003.md").exists());
        assert_eq!(server.requests().len(), 10);
        assert_eq!(server.remaining(), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_new_card_dependency_on_a_card_being_replaced_is_repaired_before_publication() {
        let first = refinement_task_cards();
        let mut invalid = first.clone();
        invalid["tasks"][0]["depends_on"] = json!(["TASK-001"]);
        let (temp, engine, server) = ready_refinement(
            "task_cards",
            first.clone(),
            vec![
                ScriptedCall::new("task-carder", &invalid.to_string()),
                ScriptedCall::new("task-carder", &first.to_string()),
            ],
        )
        .await;
        let root = temp.path().join("project");
        configure_refinement_lens(&engine, &root, "task_cards", false).await;
        engine.run(refine_artifact("task_cards")).await.unwrap();
        let outcome = engine.run(refine_artifact("task_cards")).await.unwrap();
        assert!(matches!(outcome, crate::engine::Outcome::Drafted { .. }));
        let project = Project::load(&root).unwrap();
        let task = crate::planning::TaskDoc::read(&project, "TASK-002").unwrap();
        assert!(
            task.depends_on.is_empty(),
            "a replacement must not leave a dependency on the card it deleted"
        );
        let run = &project.state.review[&crate::planning::tasks_key("STORY-001")].run_id;
        let ledger: crate::review::Ledger = toml::from_str(
            &fs::read_to_string(root.join(crate::review::ledger_path(run))).unwrap(),
        )
        .unwrap();
        assert_eq!(ledger.attempts.len(), 2);
        assert_eq!(
            ledger.attempts[1].role, "task-carder",
            "retain the existing specialized one-revision carder role"
        );
        assert!(ledger.attempts[0].failing_checks > 0);
        assert!(
            ledger.attempts[0]
                .digest
                .iter()
                .any(|d| d.contains("retired_dependency"))
        );
        assert_eq!(server.requests().len(), 9);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn task_id_exhaustion_refuses_before_the_model_or_any_card_write() {
        let (temp, engine, server) =
            ready_refinement("task_cards", refinement_task_cards(), vec![]).await;
        let root = temp.path().join("project");
        configure_refinement_lens(&engine, &root, "task_cards", false).await;
        let mut ids = engine.project().ids.clone();
        ids.observe(["TASK-999"]);
        engine
            .write(crate::project::IDS, ids.write().as_bytes())
            .unwrap();
        engine.run(Command::Reload).await.unwrap();
        let before = fs::read(root.join(crate::project::IDS)).unwrap();
        let result = engine.run(refine_artifact("task_cards")).await;
        assert!(
            matches!(result,Err(ref e) if e.to_string().contains("Task IDs")),
            "exhausted IDs cannot become malformed canonical card names: {result:?}"
        );
        assert_eq!(fs::read(root.join(crate::project::IDS)).unwrap(), before);
        assert!(!root.join("backlog/tasks/TASK-1000.md").exists());
        assert_eq!(server.requests().len(), 6);
        assert_eq!(server.remaining(), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn task_id_headroom_is_checked_against_the_whole_candidate_before_repair_and_save() {
        let mut tests = refinement_test_list();
        let mut extra = tests["tests"][0].clone();
        extra["name"] = json!("invite_reports_failure");
        extra["then"] = json!("an invitation failure is reported");
        tests["tests"].as_array_mut().unwrap().push(extra);
        let mut invalid = refinement_task_cards();
        let mut extra = invalid["tasks"][0].clone();
        extra["key"] = json!("tmp:2");
        extra["title"] = json!("Report invitation failure");
        extra["files"] = json!(["new:src/invite_error.rs"]);
        extra["tests"][0]["name"] = json!("invite_reports_failure");
        invalid["tasks"].as_array_mut().unwrap().push(extra);
        let mut repaired = refinement_task_cards();
        let mut extra = repaired["tasks"][0]["tests"][0].clone();
        extra["name"] = json!("invite_reports_failure");
        repaired["tasks"][0]["tests"]
            .as_array_mut()
            .unwrap()
            .push(extra);
        let calls = vec![
            ScriptedCall::new("test-lister", &tests.to_string()),
            ScriptedCall::new("task-carder", &invalid.to_string()),
            ScriptedCall::new("task-carder", &repaired.to_string()),
        ];
        let (temp, engine, server) =
            ready_wireframes_inner(wireframe_without_questions(), calls, true).await;
        let root = temp.path().join("project");
        configure_refinement_lens(&engine, &root, "task_cards", false).await;
        engine.run(refine_wireframes()).await.unwrap();
        engine.run(refine_artifact("test_list")).await.unwrap();
        let mut ids = engine.project().ids.clone();
        ids.observe(["TASK-998"]);
        engine
            .write(crate::project::IDS, ids.write().as_bytes())
            .unwrap();
        engine.run(Command::Reload).await.unwrap();
        let outcome = engine.run(refine_artifact("task_cards")).await.unwrap();
        assert!(matches!(outcome, crate::engine::Outcome::Drafted { .. }));
        assert!(
            !root.join("backlog/tasks/TASK-1000.md").exists(),
            "candidate allocation must not escape the canonical three-digit ID format"
        );
        let project = Project::load(&root).unwrap();
        let task = crate::planning::TaskDoc::read(&project, "TASK-999").unwrap();
        assert_eq!(task.tests.len(), 2);
        let run = &project.state.review[&crate::planning::tasks_key("STORY-001")].run_id;
        let ledger: crate::review::Ledger = toml::from_str(
            &fs::read_to_string(root.join(crate::review::ledger_path(run))).unwrap(),
        )
        .unwrap();
        assert_eq!(ledger.attempts.len(), 2);
        assert!(
            ledger.attempts[0]
                .digest
                .iter()
                .any(|d| d.contains("ids_exhausted"))
        );
        assert_eq!(server.requests().len(), 9);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn refinement_replay_refuses_exhausted_or_imported_task_counters_without_allocating() {
        let (temp, engine, _) =
            ready_refinement("task_cards", refinement_task_cards(), vec![]).await;
        let _keep_fixture = temp;
        let (inputs, _) = crate::planning::refinement_inputs::RefinementInputs::capture(
            &engine.project(),
            "story:STORY-001",
            "task_cards",
            &mut crate::execution::publication::batch::ReadBudget::new(128 * 1024 * 1024),
        )
        .unwrap();
        for mark in [999, 1000, u32::MAX] {
            let mut ids = engine.project().ids.clone();
            ids.high_water.insert("TASK".into(), mark);
            let before = ids.clone();
            assert!(
                inputs
                    .documents(&refinement_task_cards(), &mut ids)
                    .is_err()
            );
            assert_eq!(ids, before);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn foreign_refinement_edits_or_missing_evidence_block_every_remaining_write() {
        for kind in ["test_list", "task_cards"] {
            let damages: &[&str] = if kind == "task_cards" {
                &["story", "removed_card", "original", "payload"]
            } else {
                &["story", "payload"]
            };
            for damage in damages {
                let value = if kind == "test_list" {
                    refinement_test_list()
                } else {
                    refinement_task_cards()
                };
                let more = if kind == "task_cards" {
                    vec![ScriptedCall::new("task-carder", &value.to_string())]
                } else {
                    vec![]
                };
                let (temp, engine, server) = ready_refinement(kind, value, more).await;
                let root = temp.path().join("project");
                configure_refinement_lens(&engine, &root, kind, false).await;
                if kind == "task_cards" {
                    engine.run(refine_artifact(kind)).await.unwrap();
                }
                *engine.inner.publication_fault.lock().unwrap() =
                    Some(("story:STORY-001".into(), 0));
                assert!(engine.run(refine_artifact(kind)).await.is_err());
                let path = root.join(".qboot/execution/publication.json");
                let pending = fs::read(&path).unwrap();
                let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
                let outputs = frozen["body"]["writes"].as_array().unwrap();
                match *damage {
                    "story" | "removed_card" => {
                        let target = if *damage == "story" {
                            "backlog/stories/STORY-001.md"
                        } else {
                            "backlog/tasks/TASK-001.md"
                        };
                        let text = fs::read_to_string(root.join(target)).unwrap()
                            + "\nLater operator edits\n";
                        fs::write(root.join(target), text).unwrap();
                    }
                    "original" => {
                        let hash = frozen["body"]["removals"][0]["before"]["sha256"]
                            .as_str()
                            .unwrap();
                        fs::remove_file(root.join(format!(".qboot/knowledge/objects/{hash}")))
                            .unwrap();
                    }
                    _ => fs::remove_file(
                        root.join(outputs.last().unwrap()["payload"].as_str().unwrap()),
                    )
                    .unwrap(),
                }
                let before: Vec<_> = outputs
                    .iter()
                    .map(|o| fs::read(root.join(o["path"].as_str().unwrap())).ok())
                    .collect();
                let card = fs::read(root.join("backlog/tasks/TASK-001.md")).ok();
                let intent = crate::execution::publication::round::Intent::load(&root)
                    .unwrap()
                    .unwrap();
                assert!(intent.apply(&root, |_| Ok(())).is_err(), "{kind} {damage}");
                for (output, bytes) in outputs.iter().zip(before) {
                    assert_eq!(
                        fs::read(root.join(output["path"].as_str().unwrap())).ok(),
                        bytes,
                        "{kind} {damage}"
                    );
                }
                assert_eq!(fs::read(root.join("backlog/tasks/TASK-001.md")).ok(), card);
                assert_eq!(fs::read(path).unwrap(), pending);
                assert_eq!(
                    server.requests().len(),
                    if kind == "test_list" { 6 } else { 8 }
                );
                assert!(server.failures().is_empty(), "{:?}", server.failures());
            }
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn explicit_refinement_overrides_preserve_real_reviews_and_reasons() {
        for kind in ["test_list", "task_cards"] {
            let value = if kind == "test_list" {
                refinement_test_list()
            } else {
                refinement_task_cards()
            };
            let mut critique: serde_json::Value =
                serde_json::from_str(&refinement_critique(kind)).unwrap();
            critique["findings"][0]
                .as_object_mut()
                .unwrap()
                .remove("question_for_user");
            critique["findings"][0]["fix"] =
                json!("Confirm the invitation wording with the owner.");
            let critique = critique.to_string();
            let more = vec![
                ScriptedCall::new("reviewer", &critique),
                ScriptedCall::new(
                    if kind == "task_cards" {
                        "task-carder"
                    } else {
                        "repairer"
                    },
                    &value.to_string(),
                ),
                ScriptedCall::new("reviewer", &critique),
            ];
            let (temp, engine, server) = ready_refinement(kind, value, more).await;
            let root = temp.path().join("project");
            configure_refinement_lens(&engine, &root, kind, true).await;
            let outcome = engine.run(refine_artifact(kind)).await.unwrap();
            let crate::engine::Outcome::Escalated { run_id, .. } = outcome else {
                panic!("expected a genuine {kind} critique-only escalation: {outcome:?}")
            };
            let reason = "The pilot owner confirms the invitation wording.";
            let outcome = engine
                .run(Command::ResolveEscalation {
                    run_id: run_id.clone(),
                    action: crate::conduct::EscalationAction::AcceptOverride {
                        reason: reason.into(),
                    },
                })
                .await
                .unwrap();
            assert!(matches!(outcome, crate::engine::Outcome::Drafted { .. }));
            let project = Project::load(&root).unwrap();
            let key = if kind == "test_list" {
                crate::planning::tests_key("STORY-001")
            } else {
                crate::planning::tasks_key("STORY-001")
            };
            let record = &project.state.review[&key];
            assert_eq!(record.status, crate::review::ReviewStatus::Overridden);
            assert_eq!(record.reason.as_deref(), Some(reason));
            assert_eq!(record.run_id, run_id);
            assert_eq!(
                server.requests().len(),
                if kind == "test_list" { 9 } else { 10 }
            );
            assert!(server.failures().is_empty(), "{:?}", server.failures());
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn refinement_requires_every_original_subject_even_with_a_recomputed_checksum() {
        for kind in ["test_list", "task_cards"] {
            let value = if kind == "test_list" {
                refinement_test_list()
            } else {
                refinement_task_cards()
            };
            let more = if kind == "task_cards" {
                vec![ScriptedCall::new("task-carder", &value.to_string())]
            } else {
                vec![]
            };
            let (temp, engine, server) = ready_refinement(kind, value, more).await;
            let root = temp.path().join("project");
            configure_refinement_lens(&engine, &root, kind, false).await;
            if kind == "task_cards" {
                engine.run(refine_artifact(kind)).await.unwrap();
            }
            *engine.inner.publication_fault.lock().unwrap() = Some(("story:STORY-001".into(), 0));
            assert!(engine.run(refine_artifact(kind)).await.is_err());
            let path = root.join(".qboot/execution/publication.json");
            let original: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let outputs = original["body"]["writes"].as_array().unwrap();
            let before: Vec<_> = outputs
                .iter()
                .map(|o| fs::read(root.join(o["path"].as_str().unwrap())).ok())
                .collect();
            let subjects: &[&str] = if kind == "task_cards" {
                &["backlog/stories/STORY-001.md", "backlog/tasks/TASK-001.md"]
            } else {
                &["backlog/stories/STORY-001.md"]
            };
            for subject in subjects {
                let mut frozen = original.clone();
                assert!(
                    frozen["body"]["refinement"]["files"]
                        .as_object_mut()
                        .unwrap()
                        .remove(*subject)
                        .is_some()
                );
                let body: crate::execution::publication::round::Intent =
                    serde_json::from_value(frozen["body"].clone()).unwrap();
                frozen["sha256"] =
                    json!(crate::hash::sha256_hex(&serde_json::to_vec(&body).unwrap()));
                fs::write(&path, serde_json::to_vec(&frozen).unwrap()).unwrap();
                let result = crate::execution::publication::round::Intent::load(&root);
                assert!(
                    matches!(result,Err(ref e) if e.to_string().contains("exact story and required task inputs")),
                    "{kind} {subject}: a checksum cannot grant missing source authority"
                );
                for (output, bytes) in outputs.iter().zip(&before) {
                    assert_eq!(
                        fs::read(root.join(output["path"].as_str().unwrap()))
                            .ok()
                            .as_ref(),
                        bytes.as_ref()
                    );
                }
            }
            assert_eq!(
                server.requests().len(),
                if kind == "test_list" { 6 } else { 8 }
            );
        }
    }

    async fn ready_selected_finding() -> (tempfile::TempDir, Engine, MockServer, Command) {
        ready_selected_finding_inner(false).await
    }
    async fn ready_selected_finding_inner(
        escalated: bool,
    ) -> (tempfile::TempDir, Engine, MockServer, Command) {
        let mut critique = json!({"lens":"contradiction","findings":[{"severity":"major","claim":"Invitation behaviour needs clarification.","evidence":{"kind":"contradiction","excerpt":"The coordinator sends invitations","against":"Which deployment should the pilot use?"},"question_for_user":framed_value()}]});
        if escalated {
            critique["findings"].as_array_mut().unwrap().push(json!({"severity":"blocking","claim":"Responsibility needs another wording review.","evidence":{"kind":"contradiction","excerpt":"The coordinator sends invitations","against":"Which deployment should the pilot use?"},"fix":"Settle the invitation wording."}));
        }
        let critique = critique.to_string();
        let mut calls = vec![
            ScriptedCall::new("interviewer", &batch().to_string()),
            ScriptedCall::new("answer-analyst", &analysis_value().to_string()),
            ScriptedCall::new("reviewer", &critique),
        ];
        if escalated {
            let mut repaired = analysis_value();
            repaired["new_requirements"][0]["text"] =
                json!("The coordinator sends invitations for the pilot.");
            calls.extend([
                ScriptedCall::new("repairer", &repaired.to_string()),
                ScriptedCall::new("reviewer", &critique),
            ]);
        }
        let (temp, engine, server) = setup(calls, "generation-fixture").await;
        let root = temp.path().join("project");
        let config = fs::read_to_string(root.join("qboot.toml")).unwrap()
            + "\nanalysis=[\"contradiction\"]\n";
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        engine
            .run(Command::SetAnswer {
                scope: "vision".into(),
                qid: "Q-VIS-001".into(),
                answer: "1".into(),
            })
            .await
            .unwrap();
        engine
            .run(Command::IngestAnswers {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        let artifact = "docs/interview/vision/round-01.md#analysis";
        let project = Project::load(&root).unwrap();
        let panel = crate::review::panel(&project, artifact).unwrap();
        assert_eq!(panel.findings.len(), if escalated { 2 } else { 1 });
        let selected = panel
            .findings
            .iter()
            .position(|f| f.question_prompt.is_some())
            .unwrap();
        assert!(panel.findings[selected].verified());
        assert_eq!(
            project.state.review[artifact].status,
            if escalated {
                crate::review::ReviewStatus::NeedsHuman
            } else {
                crate::review::ReviewStatus::Accepted
            }
        );
        let command = Command::AskFinding {
            layer: Layer::Vision,
            finding: selected as u32,
            artifact: Some(artifact.into()),
            expected_run_id: panel.run_id,
            expected_finding: Box::new(panel.findings[selected].clone()),
        };
        (temp, engine, server, command)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_complete_selected_finding_records_its_framework_origin_without_a_framing_call() {
        let (temp, engine, server, command) = ready_selected_finding().await;
        let root = temp.path().join("project");
        let before = Project::load(&root).unwrap();
        let source = &before.state.review["docs/interview/vision/round-01.md#analysis"];
        let ledger_path = crate::review::ledger_path(&source.run_id);
        let bytes = fs::read(root.join(&ledger_path)).unwrap();
        engine.run(command).await.unwrap();
        let project = Project::load(&root).unwrap();
        let q = project
            .questions
            .items
            .iter()
            .find(|q| q.origin == "review")
            .unwrap();
        assert!(
            q.extra.contains_key("generation_operation"),
            "copying a complete prompt needs explicit selected-finding generation provenance"
        );
        let pair = crate::knowledge::store::Store::open_read(&root)
            .unwrap()
            .generated_question_pair(&q.id, "vision")
            .unwrap();
        assert_eq!(
            pair.question().text,
            framed_value()["question"].as_str().unwrap()
        );
        assert_eq!(fs::read(root.join(ledger_path)).unwrap(), bytes);
        assert_eq!(
            project.state.review, before.state.review,
            "a framework selection creates no new model review or approval"
        );
        assert_eq!(server.requests().len(), 3);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn selected_finding_publication_recovers_every_output_without_a_model_call() {
        for point in 0..=8 {
            let (temp, engine, server, command) = ready_selected_finding().await;
            let root = temp.path().join("project");
            let before = Project::load(&root).unwrap();
            let source_path = crate::review::ledger_path(
                &before.state.review["docs/interview/vision/round-01.md#analysis"].run_id,
            );
            let source = fs::read(root.join(&source_path)).unwrap();
            *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), point));
            assert!(engine.run(command.clone()).await.is_err(), "point={point}");
            let path = root.join(".qboot/execution/publication.json");
            let pending = fs::read(&path).unwrap();
            let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            assert_eq!(frozen["publication_kind"], "selected_finding_question_v1");
            let outputs = frozen["body"]["writes"].as_array().unwrap();
            assert_eq!(outputs.len(), 7);
            let read_only = Engine::open(&root, true).unwrap();
            assert_eq!(fs::read(&path).unwrap(), pending);
            drop(read_only);
            drop(engine);
            let recovered = Engine::open(&root, false).unwrap();
            assert!(!crate::execution::publication::pending(&root));
            for o in outputs {
                assert_eq!(
                    fs::read(root.join(o["path"].as_str().unwrap())).unwrap(),
                    o["content"].as_str().unwrap().as_bytes()
                );
            }
            let project = Project::load(&root).unwrap();
            assert_eq!(project.state.review, before.state.review);
            assert_eq!(fs::read(root.join(&source_path)).unwrap(), source);
            let q = project
                .questions
                .items
                .iter()
                .find(|q| q.origin == "review")
                .unwrap();
            assert!(
                crate::knowledge::store::Store::open_read(&root)
                    .unwrap()
                    .generated_question_pair(&q.id, "vision")
                    .is_ok()
            );
            assert!(matches!(
                recovered.run(command).await.unwrap(),
                crate::engine::Outcome::Done
            ));
            assert_eq!(server.requests().len(), 3);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn selected_finding_retry_preserves_later_answers_and_rejects_a_different_index() {
        let (temp, engine, server, command) = ready_selected_finding().await;
        let root = temp.path().join("project");
        engine.run(command.clone()).await.unwrap();
        let q = engine
            .project()
            .questions
            .items
            .iter()
            .find(|q| q.origin == "review")
            .unwrap()
            .id
            .clone();
        engine
            .run(Command::SetAnswer {
                scope: "vision".into(),
                qid: q.clone(),
                answer: "Wait for a connection".into(),
            })
            .await
            .unwrap();
        let paths = [
            QUESTIONS,
            crate::project::IDS,
            crate::project::STATE,
            "docs/interview/vision/adhoc.md",
            crate::knowledge::store::generations::CHECKPOINT,
            crate::knowledge::store::generations::JOURNAL,
        ];
        let before: Vec<_> = paths
            .iter()
            .map(|p| fs::read(root.join(p)).unwrap())
            .collect();
        assert!(matches!(
            engine.run(command.clone()).await.unwrap(),
            crate::engine::Outcome::Done
        ));
        let mut wrong = command;
        if let Command::AskFinding { finding, .. } = &mut wrong {
            *finding = 1;
        } else {
            panic!("selection command");
        }
        assert!(engine.run(wrong).await.is_err());
        for (path, bytes) in paths.iter().zip(before) {
            assert_eq!(fs::read(root.join(path)).unwrap(), bytes);
        }
        assert!(
            crate::knowledge::store::Store::open_read(&root)
                .unwrap()
                .generated_question_pair(&q, "vision")
                .is_ok()
        );
        assert_eq!(server.requests().len(), 3);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn selected_finding_source_edits_and_missing_evidence_stop_all_remaining_writes() {
        for damage in [
            "ledger",
            "candidate",
            "dependency",
            "origin",
            "origin_mode",
            "payload",
        ] {
            let (temp, engine, server, command) = ready_selected_finding().await;
            let root = temp.path().join("project");
            *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), 0));
            assert!(engine.run(command).await.is_err());
            let path = root.join(".qboot/execution/publication.json");
            let pending = fs::read(&path).unwrap();
            let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            let outputs = frozen["body"]["writes"].as_array().unwrap();
            let run = frozen["body"]["binding"]["source_run"].as_str().unwrap();
            match damage {
                "ledger" => {
                    let p = root.join(crate::review::ledger_path(run));
                    let text = fs::read_to_string(&p).unwrap() + "\n# Later operator edit\n";
                    fs::write(p, text).unwrap();
                }
                "candidate" => {
                    let p = root.join(crate::review::pending_path(run));
                    assert!(
                        !p.exists(),
                        "accepted analysis has actual reviewed outputs, no separate pending candidate"
                    );
                    fs::write(p, "{}\n").unwrap();
                }
                "dependency" => {
                    assert!(frozen["body"]["metadata"].get("qboot.toml").is_some());
                    let p = root.join("qboot.toml");
                    let text = fs::read_to_string(&p).unwrap() + "\n# Later configuration edit\n";
                    fs::write(p, text).unwrap();
                }
                "origin_mode" => {
                    use std::os::unix::fs::PermissionsExt;
                    let id = frozen["body"]["origin"]["source_ledger"].as_str().unwrap();
                    fs::set_permissions(
                        root.join(format!(".qboot/knowledge/objects/{id}")),
                        fs::Permissions::from_mode(0o644),
                    )
                    .unwrap();
                }
                "origin" => {
                    let id = frozen["body"]["origin"]["binding"].as_str().unwrap();
                    fs::remove_file(root.join(format!(".qboot/knowledge/objects/{id}"))).unwrap();
                }
                _ => {
                    fs::remove_file(root.join(outputs.last().unwrap()["payload"].as_str().unwrap()))
                        .unwrap()
                }
            }
            let before: Vec<_> = outputs
                .iter()
                .map(|o| fs::read(root.join(o["path"].as_str().unwrap())).ok())
                .collect();
            let intent = crate::execution::publication::selected::Intent::load(&root)
                .unwrap()
                .unwrap();
            assert!(intent.apply(&root, |_| Ok(())).is_err(), "{damage}");
            for (o, bytes) in outputs.iter().zip(before) {
                assert_eq!(
                    fs::read(root.join(o["path"].as_str().unwrap())).ok(),
                    bytes,
                    "{damage}"
                );
            }
            assert_eq!(fs::read(path).unwrap(), pending);
            assert_eq!(server.requests().len(), 3);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn selected_finding_cannot_drop_an_original_dependency_with_a_new_envelope_checksum() {
        let (temp, engine, server, command) = ready_selected_finding().await;
        let root = temp.path().join("project");
        *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), 0));
        assert!(engine.run(command).await.is_err());
        let path = root.join(".qboot/execution/publication.json");
        let mut frozen: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let outputs = frozen["body"]["writes"].as_array().unwrap().clone();
        assert!(
            frozen["body"]["binding"]["metadata"]
                .as_object_mut()
                .unwrap()
                .remove("qboot.toml")
                .is_some()
        );
        assert!(
            frozen["body"]["metadata"]
                .as_object_mut()
                .unwrap()
                .remove("qboot.toml")
                .is_some()
        );
        let body: crate::execution::publication::selected::Intent =
            serde_json::from_value(frozen["body"].clone()).unwrap();
        frozen["sha256"] = json!(crate::hash::sha256_hex(&serde_json::to_vec(&body).unwrap()));
        fs::write(&path, serde_json::to_vec(&frozen).unwrap()).unwrap();
        let config =
            fs::read_to_string(root.join("qboot.toml")).unwrap() + "\n# An outside policy edit\n";
        fs::write(root.join("qboot.toml"), config).unwrap();
        let before: Vec<_> = outputs
            .iter()
            .map(|o| fs::read(root.join(o["path"].as_str().unwrap())).ok())
            .collect();
        let loaded = crate::execution::publication::selected::Intent::load(&root);
        let refused = match loaded {
            Err(_) => true,
            Ok(Some(intent)) => intent.apply(&root, |_| Ok(())).is_err(),
            Ok(None) => false,
        };
        assert!(
            refused,
            "a pending envelope checksum cannot erase the retained selection's original dependencies"
        );
        for (o, bytes) in outputs.iter().zip(before) {
            assert_eq!(fs::read(root.join(o["path"].as_str().unwrap())).ok(), bytes);
        }
        assert_eq!(server.requests().len(), 3);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn selected_finding_retains_a_genuine_escalated_source_without_accepting_its_candidate() {
        let (temp, engine, server, command) = ready_selected_finding_inner(true).await;
        let root = temp.path().join("project");
        let before = Project::load(&root).unwrap();
        let record = &before.state.review["docs/interview/vision/round-01.md#analysis"];
        assert_eq!(record.status, crate::review::ReviewStatus::NeedsHuman);
        let ledger = fs::read(root.join(crate::review::ledger_path(&record.run_id))).unwrap();
        let candidate_path = crate::review::pending_path(&record.run_id);
        let candidate = fs::read(root.join(&candidate_path)).unwrap();
        engine.run(command.clone()).await.unwrap();
        let after = Project::load(&root).unwrap();
        assert_eq!(after.state.review, before.state.review);
        assert_eq!(after.state.layer, before.state.layer);
        assert_eq!(
            fs::read(root.join(crate::review::ledger_path(&record.run_id))).unwrap(),
            ledger
        );
        assert_eq!(fs::read(root.join(candidate_path)).unwrap(), candidate);
        let q = after
            .questions
            .items
            .iter()
            .find(|q| q.origin == "review")
            .unwrap();
        let store = crate::knowledge::store::Store::open_read(&root).unwrap();
        assert!(store.generated_question_pair(&q.id, "vision").is_ok());
        assert!(
            store
                .generated_question_pair(&q.id, "architecture")
                .is_err()
        );
        let qid = q.id.clone();
        drop(store);
        engine
            .run(Command::SetAnswer {
                scope: "vision".into(),
                qid,
                answer: "Wait for a connection".into(),
            })
            .await
            .unwrap();
        engine.run(command).await.unwrap();
        assert_eq!(
            engine.project().state.review["docs/interview/vision/round-01.md#analysis"].status,
            crate::review::ReviewStatus::NeedsHuman
        );
        assert_eq!(server.requests().len(), 5);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn selected_finding_requires_the_real_retained_candidate_when_the_source_is_escalated() {
        for missing in [false, true] {
            let (temp, engine, server, command) = ready_selected_finding_inner(true).await;
            let root = temp.path().join("project");
            *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), 0));
            assert!(engine.run(command).await.is_err());
            let path = root.join(".qboot/execution/publication.json");
            let pending = fs::read(&path).unwrap();
            let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            let outputs = frozen["body"]["writes"].as_array().unwrap();
            let run = frozen["body"]["binding"]["source_run"].as_str().unwrap();
            let candidate = root.join(crate::review::pending_path(run));
            assert!(candidate.is_file());
            if missing {
                fs::remove_file(candidate).unwrap();
            } else {
                let text = fs::read_to_string(&candidate).unwrap() + "\n";
                fs::write(candidate, text).unwrap();
            }
            let before: Vec<_> = outputs
                .iter()
                .map(|o| fs::read(root.join(o["path"].as_str().unwrap())).ok())
                .collect();
            let intent = crate::execution::publication::selected::Intent::load(&root)
                .unwrap()
                .unwrap();
            assert!(intent.apply(&root, |_| Ok(())).is_err());
            for (o, bytes) in outputs.iter().zip(before) {
                assert_eq!(fs::read(root.join(o["path"].as_str().unwrap())).ok(), bytes);
            }
            assert_eq!(fs::read(path).unwrap(), pending);
            assert_eq!(server.requests().len(), 5);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn selected_finding_copied_row_extras_and_a_real_pair_do_not_confer_membership() {
        let (temp, engine, server, command) = ready_selected_finding().await;
        let root = temp.path().join("project");
        let project = engine.project().clone();
        let Command::AskFinding {
            artifact,
            expected_run_id,
            expected_finding,
            ..
        } = &command
        else {
            panic!("selection command");
        };
        let ledger: crate::review::Ledger = toml::from_str(
            &fs::read_to_string(root.join(crate::review::ledger_path(expected_run_id))).unwrap(),
        )
        .unwrap();
        let key = super::super::question_framing::finding_key(
            artifact.as_ref().unwrap(),
            expected_run_id,
            &ledger.attempts.last().unwrap().artifact_hash,
            expected_finding,
        )
        .unwrap();
        let mut fake = project
            .questions
            .items
            .iter()
            .find(|q| q.id == "Q-VIS-001")
            .unwrap()
            .clone();
        let mut ids = project.ids.clone();
        fake.id = ids.next("Q-VIS");
        fake.origin = "review".into();
        fake.extra.insert("review_finding".into(), key.into());
        fake.extra
            .insert("review_source_run".into(), expected_run_id.clone().into());
        let mut questions = project.questions.clone();
        questions.items.push(fake);
        // Deliberately publish copied data through the old data-only file helper;
        // that helper cannot manufacture membership in the generation journal.
        engine
            .apply(&crate::interview::Changes {
                files: vec![
                    (QUESTIONS.into(), crate::formats::stores::write(&questions)),
                    (crate::project::IDS.into(), ids.write()),
                ],
                remove: Vec::new(),
            })
            .unwrap();
        engine.run(Command::Reload).await.unwrap();
        let before = fs::read(root.join(QUESTIONS)).unwrap();
        let result = engine.run(command).await;
        assert!(
            matches!(result,Err(ref e) if e.to_string().contains("not a member of its committed operation")),
            "a real pair copied onto another canonical row cannot confer provenance: {result:?}"
        );
        assert_eq!(fs::read(root.join(QUESTIONS)).unwrap(), before);
        assert_eq!(server.requests().len(), 3);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn selected_finding_id_exhaustion_cannot_overflow_or_publish_a_four_digit_id() {
        for mark in [999, u32::MAX] {
            let (temp, engine, server, command) = ready_selected_finding().await;
            let root = temp.path().join("project");
            let mut ids = engine.project().ids.clone();
            ids.high_water.insert("Q-VIS".into(), mark);
            engine
                .write(crate::project::IDS, ids.write().as_bytes())
                .unwrap();
            engine.run(Command::Reload).await.unwrap();
            let before = fs::read(root.join(crate::project::IDS)).unwrap();
            let result = engine.run(command).await;
            assert!(
                matches!(result,Err(ref e) if e.to_string().contains("Question IDs are exhausted")),
                "{result:?}"
            );
            assert_eq!(fs::read(root.join(crate::project::IDS)).unwrap(), before);
            assert!(!crate::execution::publication::pending(&root));
            assert!(
                !engine
                    .project()
                    .questions
                    .items
                    .iter()
                    .any(|q| q.id == "Q-VIS-1000")
            );
            assert_eq!(server.requests().len(), 3);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn selected_finding_cannot_omit_original_subjects_with_a_recomputed_checksum() {
        let (temp, engine, server, command) = ready_selected_finding().await;
        let root = temp.path().join("project");
        *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), 0));
        assert!(engine.run(command).await.is_err());
        let path = root.join(".qboot/execution/publication.json");
        let original: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let outputs = original["body"]["writes"].as_array().unwrap();
        let before: Vec<_> = outputs
            .iter()
            .map(|o| fs::read(root.join(o["path"].as_str().unwrap())).ok())
            .collect();
        for subject in [
            QUESTIONS,
            crate::project::IDS,
            "docs/interview/vision/round-01.md",
        ] {
            let mut frozen = original.clone();
            assert!(
                frozen["body"]["inputs"]
                    .as_object_mut()
                    .unwrap()
                    .remove(subject)
                    .is_some()
            );
            let body: crate::execution::publication::selected::Intent =
                serde_json::from_value(frozen["body"].clone()).unwrap();
            frozen["sha256"] = json!(crate::hash::sha256_hex(&serde_json::to_vec(&body).unwrap()));
            fs::write(&path, serde_json::to_vec(&frozen).unwrap()).unwrap();
            assert!(
                crate::execution::publication::selected::Intent::load(&root).is_err(),
                "{subject}"
            );
            for (o, bytes) in outputs.iter().zip(&before) {
                assert_eq!(
                    fs::read(root.join(o["path"].as_str().unwrap()))
                        .ok()
                        .as_ref(),
                    bytes.as_ref()
                );
            }
        }
        assert_eq!(server.requests().len(), 3);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn selected_finding_complete_read_admission_refuses_before_leaving_a_pending_save() {
        let (temp, engine, server, command) = ready_selected_finding().await;
        let root = temp.path().join("project");
        let mut state = engine.project().state.clone();
        state
            .extra
            .insert("budget_probe".into(), "x".repeat(4_000_000).into());
        engine
            .write(crate::project::STATE, state.write().as_bytes())
            .unwrap();
        engine.run(Command::Reload).await.unwrap();
        let paths = [
            QUESTIONS,
            crate::project::IDS,
            crate::project::STATE,
            crate::knowledge::store::generations::JOURNAL,
            crate::knowledge::store::generations::CHECKPOINT,
        ];
        let before: Vec<_> = paths
            .iter()
            .map(|p| fs::read(root.join(p)).unwrap())
            .collect();
        let result = engine.run(command).await;
        assert!(
            matches!(result,Err(ref e) if e.to_string().contains("read limit")),
            "an individually bounded batch must fit its complete repeated-read cost: {result:?}"
        );
        assert!(!crate::execution::publication::pending(&root));
        for (p, bytes) in paths.iter().zip(before) {
            assert_eq!(fs::read(root.join(p)).unwrap(), bytes);
        }
        assert_eq!(server.requests().len(), 3);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn explicit_transport_preview_verifies_a_real_git_copy_without_changing_it() {
        let (temp, engine, server, command) = ready_selected_finding().await;
        let root = temp.path().join("project");
        engine.run(command).await.unwrap();
        drop(engine);
        transport_git(&root, &["init", "-q"]);
        transport_git(&root, &["add", "-f", "."]);
        transport_git(&root, &["commit", "-q", "-m", "Restore preview fixture"]);
        let cloned = temp.path().join("copy");
        transport_git(
            temp.path(),
            &[
                "clone",
                "--no-local",
                &root.to_string_lossy(),
                &cloned.to_string_lossy(),
            ],
        );
        let unreferenced = format!(
            ".qboot/knowledge/objects/{}",
            crate::hash::sha256_hex(b"Unreferenced retained bytes")
        );
        fs::write(cloned.join(&unreferenced), b"Unreferenced retained bytes").unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(
                cloned.join(&unreferenced),
                fs::Permissions::from_mode(0o644),
            )
            .unwrap();
        }
        let before = transport_tree(&cloned);
        let preview = crate::restoration::preview(&cloned).unwrap();
        assert!(
            !preview.actions.is_empty(),
            "real Git metadata loss needs an explicit plan"
        );
        assert_eq!(preview.id.len(), 64);
        assert!(
            preview
                .actions
                .iter()
                .any(|a| a.path == ".qboot/knowledge/receipts")
        );
        assert!(
            preview
                .actions
                .iter()
                .any(|a| a.path.starts_with(".qboot/knowledge/objects/"))
        );
        assert!(
            !preview.actions.iter().any(|a| a.path == unreferenced),
            "a valid object filename is not authority for a real repair"
        );
        assert_eq!(
            transport_tree(&cloned),
            before,
            "preview never changes the selected project"
        );
        let evidence = preview
            .actions
            .iter()
            .find(|a| a.path.starts_with(".qboot/knowledge/objects/"))
            .unwrap();
        let retained = fs::read(cloned.join(&evidence.path)).unwrap();
        fs::write(cloned.join(&evidence.path), b"Altered retained original").unwrap();
        let altered = transport_tree(&cloned);
        assert!(
            crate::restoration::preview(&cloned).is_err(),
            "a hash-shaped filename cannot authorize changed bytes"
        );
        assert_eq!(transport_tree(&cloned), altered);
        fs::write(cloned.join(&evidence.path), retained).unwrap();
        fs::write(cloned.join("outside-edit.txt"), "Keep this new file").unwrap();
        let changed = transport_tree(&cloned);
        assert!(
            crate::restoration::apply(&cloned, &preview.id).is_err(),
            "a stale population cannot use an old preview"
        );
        assert_eq!(transport_tree(&cloned), changed);
        fs::remove_file(cloned.join("outside-edit.txt")).unwrap();
        let preview = crate::restoration::preview(&cloned).unwrap();
        assert!(crate::restoration::apply(&cloned, &"0".repeat(64)).is_err());
        assert_eq!(
            transport_tree(&cloned),
            before,
            "wrong preview cannot create an intent or acquire a lock"
        );
        crate::restoration::apply(&cloned, &preview.id).unwrap();
        let restored = crate::knowledge::store::Store::open_read(&cloned).unwrap();
        for question in &crate::project::Project::load(&cloned)
            .unwrap()
            .questions
            .items
        {
            restored
                .generated_question_pair(&question.id, "vision")
                .unwrap();
        }
        for (path, (bytes, _)) in &before {
            if !path.ends_with('/')
                && !matches!(path.as_str(), ".qboot/lock" | ".qboot/knowledge/lock")
            {
                assert_eq!(
                    &fs::read(cloned.join(path)).unwrap(),
                    bytes,
                    "restore preserves every input byte: {path}"
                );
            }
        }
        assert!(
            crate::restoration::preview(&cloned)
                .unwrap()
                .actions
                .is_empty()
        );
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(cloned.join(&unreferenced))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o644
            );
        }
        assert_eq!(
            server.requests().len(),
            3,
            "restoration never asks the model to recreate evidence"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn explicit_transport_restoration_resumes_at_boundaries_and_after_another_copy() {
        let (temp, engine, server, command) = ready_selected_finding().await;
        let root = temp.path().join("project");
        engine.run(command).await.unwrap();
        drop(engine);
        transport_git(&root, &["init", "-q"]);
        transport_git(&root, &["add", "-f", "."]);
        transport_git(&root, &["commit", "-q", "-m", "Restore recovery fixture"]);
        let copied = temp.path().join("copy");
        transport_git(
            temp.path(),
            &[
                "clone",
                "--no-local",
                &root.to_string_lossy(),
                &copied.to_string_lossy(),
            ],
        );
        let count = crate::restoration::preview(&copied).unwrap().actions.len();
        assert!(count > 3);
        for point in 0..=count + 1 {
            let archive = temp.path().join(format!("boundary-{point}.tar"));
            let interrupted = temp.path().join(format!("boundary-{point}"));
            transport_archive(&copied, &archive, &interrupted);
            let preview = crate::restoration::preview(&interrupted).unwrap();
            let result = crate::restoration::apply_with(&interrupted, &preview.id, |at| {
                if at == point {
                    Err(crate::error::CoreError::Refused(
                        "restore interruption".into(),
                    ))
                } else {
                    Ok(())
                }
            });
            assert!(
                matches!(result,Err(ref e) if e.to_string().contains("restore interruption")),
                "{point}: {result:?}"
            );
            let before = transport_tree(&interrupted);
            assert!(
                Engine::open(&interrupted, false).is_err(),
                "ordinary opening cannot steal the metadata intent"
            );
            let _ = Engine::open(&interrupted, true);
            assert_eq!(
                transport_tree(&interrupted),
                before,
                "read-only opening cannot resume metadata repairs"
            );
            let restored = temp.path().join(format!("second-copy-{point}"));
            transport_archive(
                &interrupted,
                &temp.path().join(format!("second-{point}.tar")),
                &restored,
            );
            let next = crate::restoration::preview(&restored).unwrap();
            assert!(next.resuming);
            assert_ne!(
                next.id, preview.id,
                "preview binds the selected physical copy"
            );
            if point == 1 {
                fs::write(restored.join("outside-edit.txt"), "Keep outside changes").unwrap();
                let changed = transport_tree(&restored);
                assert!(crate::restoration::preview(&restored).is_err());
                assert_eq!(transport_tree(&restored), changed);
                fs::remove_file(restored.join("outside-edit.txt")).unwrap();
                let next = crate::restoration::preview(&restored).unwrap();
                let before_identity_change = transport_tree(&restored);
                let same_bytes = fs::read(restored.join(crate::project::STATE)).unwrap();
                let result = crate::restoration::apply_with(&restored, &next.id, |at| {
                    if at == 0 {
                        let swap = restored.join(".qboot/state-swap");
                        fs::write(&swap, &same_bytes).unwrap();
                        {
                            use std::os::unix::fs::PermissionsExt;
                            let mode = fs::metadata(restored.join(crate::project::STATE))
                                .unwrap()
                                .permissions()
                                .mode();
                            fs::set_permissions(&swap, fs::Permissions::from_mode(mode)).unwrap();
                        }
                        fs::rename(swap, restored.join(crate::project::STATE)).unwrap();
                    }
                    Ok(())
                });
                assert!(
                    matches!(result,Err(ref e) if e.to_string().contains("changed after recording")),
                    "same bytes at a substituted inode must still stop active repairs: {result:?}"
                );
                assert_eq!(
                    transport_tree(&restored),
                    before_identity_change,
                    "no further permission repair after outside replacement"
                );
            }
            let next = crate::restoration::preview(&restored).unwrap();
            crate::restoration::apply(&restored, &next.id).unwrap();
            assert!(!crate::restoration::preview(&restored).unwrap().resuming);
            assert!(Engine::open(&restored, false).is_ok());
        }
        assert_eq!(server.requests().len(), 3);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn explicit_transport_restoration_preserves_a_genuine_pending_publication() {
        for point in [0, 3] {
            let (temp, engine, server, command) = ready_selected_finding().await;
            let root = temp.path().join("project");
            *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), point));
            assert!(engine.run(command).await.is_err());
            let pending = fs::read(root.join(crate::execution::publication::INTENT)).unwrap();
            let value: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            drop(engine);
            transport_git(&root, &["init", "-q"]);
            transport_git(&root, &["add", "-f", "."]);
            transport_git(&root, &["commit", "-q", "-m", "Pending restore fixture"]);
            let copied = temp.path().join("copy");
            transport_git(
                temp.path(),
                &[
                    "clone",
                    "--no-local",
                    &root.to_string_lossy(),
                    &copied.to_string_lossy(),
                ],
            );
            let before = transport_tree(&copied);
            let preview = crate::restoration::preview(&copied).unwrap();
            assert_eq!(transport_tree(&copied), before);
            crate::restoration::apply(&copied, &preview.id).unwrap();
            assert_eq!(
                fs::read(copied.join(crate::execution::publication::INTENT)).unwrap(),
                pending,
                "metadata restoration never rewrites canonical pending tokens"
            );
            for (path, (bytes, _)) in &before {
                if !path.ends_with('/')
                    && !matches!(path.as_str(), ".qboot/lock" | ".qboot/knowledge/lock")
                {
                    assert_eq!(&fs::read(copied.join(path)).unwrap(), bytes, "{path}");
                }
            }
            let reopened = Engine::open(&copied, false).unwrap();
            assert!(!crate::execution::publication::pending(&copied));
            for output in value["body"]["writes"].as_array().unwrap() {
                assert_eq!(
                    fs::read(copied.join(output["path"].as_str().unwrap())).unwrap(),
                    output["content"].as_str().unwrap().as_bytes()
                );
            }
            assert!(!reopened.read_only());
            assert_eq!(server.requests().len(), 3);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn explicit_transport_restoration_cannot_replace_missing_source_history_with_empty_history()
     {
        let (temp, engine, server, command) = ready_selected_finding().await;
        let root = temp.path().join("project");
        engine.run(command).await.unwrap();
        fs::create_dir_all(root.join("docs/uploads")).unwrap();
        fs::write(
            root.join("docs/uploads/original.txt"),
            "Original café statement.\r\n",
        )
        .unwrap();
        let project = Project::load(&root).unwrap();
        let catalogue = project.catalogue.as_ref().unwrap();
        let owned = catalogue
            .managed_hashes()
            .into_iter()
            .filter(|(path, _)| path.starts_with("docs/"))
            .collect();
        let mut store = crate::knowledge::store::Store::open_write(&root).unwrap();
        let inventory = store
            .refresh_tracked_documents(
                &owned,
                &crate::knowledge::store::WatchEpoch::default(),
                &crate::knowledge::scan::Limits::default(),
                "2026-11-08T12:00:00Z",
                || catalogue.require_current(&root, &project.state),
            )
            .unwrap();
        assert!(
            inventory
                .documents
                .contains_key("docs/uploads/original.txt")
        );
        drop(store);
        drop(engine);
        transport_git(&root, &["init", "-q"]);
        transport_git(&root, &["add", "-f", "."]);
        transport_git(
            &root,
            &["commit", "-q", "-m", "Nonempty retained source history"],
        );
        let copied = temp.path().join("copy");
        transport_git(
            temp.path(),
            &[
                "clone",
                "--no-local",
                &root.to_string_lossy(),
                &copied.to_string_lossy(),
            ],
        );
        let receipts = copied.join(".qboot/knowledge/receipts");
        let saved = temp.path().join("saved-receipts");
        fs::rename(&receipts, &saved).unwrap();
        let before = transport_tree(&copied);
        assert!(
            crate::restoration::preview(&copied).is_err(),
            "known nonempty capture history cannot be recreated as an empty folder"
        );
        assert_eq!(transport_tree(&copied), before);
        fs::rename(saved, receipts).unwrap();
        let preview = crate::restoration::preview(&copied).unwrap();
        assert!(
            !preview
                .actions
                .iter()
                .any(|a| a.path == ".qboot/knowledge/receipts" && a.directory)
        );
        crate::restoration::apply(&copied, &preview.id).unwrap();
        let actual = crate::knowledge::store::Store::open_read(&copied).unwrap();
        assert_eq!(actual.tracked_inventory().unwrap(), inventory);
        assert_eq!(
            actual
                .load_original(&inventory.documents["docs/uploads/original.txt"].sha256)
                .unwrap(),
            "Original café statement.\r\n".as_bytes()
        );
        assert_eq!(server.requests().len(), 3);
    }

    fn transport_command(command: &mut std::process::Command) {
        let result = command.output().unwrap();
        assert!(
            result.status.success(),
            "transport command failed: {:?}\n{}",
            command,
            String::from_utf8_lossy(&result.stderr)
        );
    }
    fn transport_git(root: &std::path::Path, args: &[&str]) {
        let mut command = std::process::Command::new("git");
        command
            .current_dir(root)
            .args([
                "-c",
                "user.name=Qboot transport test",
                "-c",
                "user.email=transport@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "core.autocrlf=false",
            ])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0");
        transport_command(&mut command);
    }
    fn transport_tree(
        root: &std::path::Path,
    ) -> std::collections::BTreeMap<String, (Vec<u8>, u32)> {
        use std::os::unix::fs::PermissionsExt;
        let mut result = std::collections::BTreeMap::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let entry = entry.unwrap();
                let path = entry.path();
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                if rel == ".git" || rel.starts_with(".git/") {
                    continue;
                }
                let metadata = fs::symlink_metadata(&path).unwrap();
                assert!(!metadata.file_type().is_symlink());
                let mode = metadata.permissions().mode() & 0o777;
                if metadata.is_dir() {
                    result.insert(format!("{rel}/"), (Vec::new(), mode));
                    stack.push(path);
                } else {
                    result.insert(rel, (fs::read(path).unwrap(), mode));
                }
            }
        }
        result
    }
    fn transport_archive(
        source: &std::path::Path,
        archive: &std::path::Path,
        destination: &std::path::Path,
    ) {
        transport_command(
            std::process::Command::new("tar")
                .arg("-cf")
                .arg(archive)
                .arg("-C")
                .arg(source)
                .arg("."),
        );
        fs::create_dir(destination).unwrap();
        transport_command(
            std::process::Command::new("tar")
                .arg("-xpf")
                .arg(archive)
                .arg("-C")
                .arg(destination),
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn real_project_transport_preserves_archive_provenance_and_exposes_git_mode_loss() {
        let (temp, engine, server, command) = ready_selected_finding().await;
        let root = temp.path().join("project");
        engine.run(command).await.unwrap();
        let qid = engine
            .project()
            .questions
            .items
            .iter()
            .find(|q| q.origin == "review")
            .unwrap()
            .id
            .clone();
        let pair = crate::knowledge::store::Store::open_read(&root)
            .unwrap()
            .generated_question_pair(&qid, "vision")
            .unwrap();
        drop(engine);
        let original = transport_tree(&root);
        let archive = temp.path().join("project.tar");
        let restored = temp.path().join("archive-restored");
        transport_archive(&root, &archive, &restored);
        assert_eq!(
            transport_tree(&restored),
            original,
            "real tar extraction must retain the complete project bytes and modes"
        );
        let actual = crate::knowledge::store::Store::open_read(&restored)
            .unwrap()
            .generated_question_pair(&qid, "vision")
            .unwrap();
        assert_eq!(actual, pair);
        transport_git(&root, &["init", "-q"]);
        transport_git(&root, &["add", "-f", "."]);
        transport_git(&root, &["commit", "-q", "-m", "Project transport fixture"]);
        let cloned = temp.path().join("git-restored");
        transport_git(
            temp.path(),
            &[
                "clone",
                "--no-local",
                &root.to_string_lossy(),
                &cloned.to_string_lossy(),
            ],
        );
        let clone_before = transport_tree(&cloned);
        assert_eq!(
            original
                .keys()
                .filter(|p| !p.ends_with('/'))
                .collect::<Vec<_>>(),
            clone_before
                .keys()
                .filter(|p| !p.ends_with('/'))
                .collect::<Vec<_>>(),
            "Git must retain every project file, including all private provenance"
        );
        let mut modes = Vec::new();
        let mut empty_directories = Vec::new();
        for (path, (bytes, mode)) in &original {
            let Some((copied, copied_mode)) = clone_before.get(path) else {
                assert!(path.ends_with('/'));
                assert!(
                    !original
                        .keys()
                        .any(|child| child.starts_with(path) && !child.ends_with('/')),
                    "Git cannot omit a directory containing a required file: {path}"
                );
                empty_directories.push(path.clone());
                continue;
            };
            assert_eq!(copied, bytes, "{path}");
            if copied_mode != mode {
                modes.push((path.clone(), *mode, *copied_mode));
            }
        }
        assert!(
            !modes.is_empty(),
            "real Git must exercise its permission normalization"
        );
        let directory_error = crate::knowledge::store::Store::open_read(&cloned)
            .and_then(|s| s.generated_question_pair(&qid, "vision"))
            .unwrap_err();
        assert!(
            directory_error.to_string().contains("os error 2"),
            "the actual Git copy lost the required empty receipts directory: {directory_error}"
        );
        assert_eq!(
            transport_tree(&cloned),
            clone_before,
            "read-only lookup cannot create missing directories or repair permissions"
        );
        // Diagnostic isolation only: recreate the one evidenced empty directory
        // in this disposable copy, then exercise the independent mode guard.
        let receipts = ".qboot/knowledge/receipts/";
        assert!(empty_directories.iter().any(|p| p == receipts));
        assert!(
            !original
                .keys()
                .any(|p| p.starts_with(receipts) && !p.ends_with('/'))
        );
        fs::create_dir(cloned.join(receipts)).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            cloned.join(receipts),
            fs::Permissions::from_mode(original[receipts].1),
        )
        .unwrap();
        let before_mode_lookup = transport_tree(&cloned);
        let error = crate::knowledge::store::Store::open_read(&cloned)
            .and_then(|s| s.generated_question_pair(&qid, "vision"))
            .unwrap_err();
        assert!(
            error.to_string().contains("mode") || error.to_string().contains("permissions"),
            "the byte-exact copy must now reach its actual private-permission guard: {error}"
        );
        assert_eq!(
            transport_tree(&cloned),
            before_mode_lookup,
            "read-only lookup cannot repair imported permissions"
        );
        eprintln!(
            "real transport: {} project entries; {} omitted empty directories; {} Git mode changes; read-only refusal: {}",
            original.len(),
            empty_directories.len(),
            modes.len(),
            error
        );
        assert_eq!(server.requests().len(), 3);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn real_archive_restore_recovers_an_interrupted_selected_finding_without_rebasing_tokens()
    {
        for point in [0, 3] {
            let (temp, engine, server, command) = ready_selected_finding().await;
            let root = temp.path().join("project");
            *engine.inner.publication_fault.lock().unwrap() = Some(("vision".into(), point));
            assert!(engine.run(command).await.is_err());
            let pending = fs::read(root.join(".qboot/execution/publication.json")).unwrap();
            let frozen: serde_json::Value = serde_json::from_slice(&pending).unwrap();
            drop(engine);
            let restored = temp.path().join("pending-restored");
            transport_archive(&root, &temp.path().join("pending.tar"), &restored);
            assert_eq!(
                fs::read(restored.join(".qboot/execution/publication.json")).unwrap(),
                pending
            );
            let readonly = Engine::open(&restored, true).unwrap();
            assert_eq!(
                fs::read(restored.join(".qboot/execution/publication.json")).unwrap(),
                pending
            );
            drop(readonly);
            let recovered = Engine::open(&restored, false).unwrap();
            assert!(!crate::execution::publication::pending(&restored));
            for output in frozen["body"]["writes"].as_array().unwrap() {
                assert_eq!(
                    fs::read(restored.join(output["path"].as_str().unwrap())).unwrap(),
                    output["content"].as_str().unwrap().as_bytes()
                );
            }
            let qid = recovered
                .project()
                .questions
                .items
                .iter()
                .find(|q| q.origin == "review")
                .unwrap()
                .id
                .clone();
            assert!(
                crate::knowledge::store::Store::open_read(&restored)
                    .unwrap()
                    .generated_question_pair(&qid, "vision")
                    .is_ok()
            );
            assert_eq!(
                fs::read(root.join(".qboot/execution/publication.json")).unwrap(),
                pending,
                "restoring a second root cannot mutate the source project"
            );
            assert_eq!(server.requests().len(), 3);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
        }
    }

    async fn invalid_counter_refuses_without_a_model_call_or_canonical_write(analysis: bool) {
        let mut calls = vec![ScriptedCall::new("interviewer", &batch().to_string())];
        if analysis {
            calls.push(ScriptedCall::new(
                "answer-analyst",
                &analysis_value().to_string(),
            ));
        }
        let (temp, engine, server) = setup(calls, "generation-fixture").await;
        let root = temp.path().join("project");
        let config = fs::read_to_string(root.join("qboot.toml")).unwrap() + "\nanalysis=[]\n";
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        if analysis {
            engine
                .run(Command::RunRound {
                    scope: "vision".into(),
                })
                .await
                .unwrap();
            engine
                .run(Command::SetAnswer {
                    scope: "vision".into(),
                    qid: "Q-VIS-001".into(),
                    answer: "1".into(),
                })
                .await
                .unwrap();
        }
        let prefix = if analysis { "R-VIS" } else { "Q-VIS" };
        let mut ids = engine.project().ids.clone();
        ids.high_water.insert(prefix.into(), u32::MAX);
        engine
            .write(crate::project::IDS, ids.write().as_bytes())
            .unwrap();
        engine.run(Command::Reload).await.unwrap();
        let paths = [
            QUESTIONS,
            crate::project::IDS,
            crate::project::STATE,
            "docs/requirements.toml",
            "docs/assumptions.toml",
        ];
        let before: Vec<_> = paths
            .iter()
            .map(|p| fs::read(root.join(p)).unwrap())
            .collect();
        let worker = engine.clone();
        let result = tokio::spawn(async move {
            worker
                .run(if analysis {
                    Command::IngestAnswers {
                        scope: "vision".into(),
                    }
                } else {
                    Command::RunRound {
                        scope: "vision".into(),
                    }
                })
                .await
        })
        .await;
        assert!(
            result.is_ok(),
            "an invalid {prefix} counter must refuse, never panic: {result:?}"
        );
        let result = result.unwrap();
        assert!(
            matches!(result,Err(ref e) if e.to_string().contains("ID")),
            "invalid allocator control must stop before the model: {result:?}"
        );
        for (path, bytes) in paths.iter().zip(before) {
            assert_eq!(fs::read(root.join(path)).unwrap(), bytes);
        }
        assert!(!crate::execution::publication::pending(&root));
        assert_eq!(server.requests().len(), usize::from(analysis));
        assert_eq!(server.remaining(), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_invalid_question_counter_cannot_panic_the_interview_workflow() {
        invalid_counter_refuses_without_a_model_call_or_canonical_write(false).await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_invalid_requirement_counter_cannot_panic_answer_analysis() {
        invalid_counter_refuses_without_a_model_call_or_canonical_write(true).await;
    }

    async fn exhausted_namespace_stops_before_repair_or_publication(analysis: bool) {
        let value = if analysis { analysis_value() } else { batch() };
        let mut calls = vec![ScriptedCall::new("interviewer", &batch().to_string())];
        if analysis {
            calls.push(ScriptedCall::new("answer-analyst", &value.to_string()));
        }
        calls.push(ScriptedCall::new("repairer", &value.to_string()));
        let (temp, engine, server) = setup(calls, "generation-fixture").await;
        let root = temp.path().join("project");
        let config = fs::read_to_string(root.join("qboot.toml")).unwrap() + "\nanalysis=[]\n";
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        if analysis {
            engine
                .run(Command::RunRound {
                    scope: "vision".into(),
                })
                .await
                .unwrap();
            engine
                .run(Command::SetAnswer {
                    scope: "vision".into(),
                    qid: "Q-VIS-001".into(),
                    answer: "1".into(),
                })
                .await
                .unwrap();
        }
        let mut ids = engine.project().ids.clone();
        ids.high_water
            .insert(if analysis { "R-VIS" } else { "Q-VIS" }.into(), 999);
        engine
            .write(crate::project::IDS, ids.write().as_bytes())
            .unwrap();
        engine.run(Command::Reload).await.unwrap();
        let paths = [
            QUESTIONS,
            crate::project::IDS,
            "docs/requirements.toml",
            "docs/assumptions.toml",
        ];
        let before: Vec<_> = paths
            .iter()
            .map(|p| fs::read(root.join(p)).unwrap())
            .collect();
        let result = engine
            .run(if analysis {
                Command::IngestAnswers {
                    scope: "vision".into(),
                }
            } else {
                Command::RunRound {
                    scope: "vision".into(),
                }
            })
            .await;
        let run = match result {
            Ok(crate::engine::Outcome::Escalated { run_id, .. }) => run_id,
            other => panic!("capacity must stop as an unreviewed project guard: {other:?}"),
        };
        let ledger: crate::review::Ledger = toml::from_str(
            &fs::read_to_string(root.join(crate::review::ledger_path(&run))).unwrap(),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(ledger.stop).unwrap(),
            json!("id_capacity")
        );
        assert_eq!(ledger.attempts.len(), 1);
        assert_eq!(ledger.status, crate::review::ReviewStatus::NeedsHuman);
        assert!(ledger.attempts[0].failing_checks > 0);
        for (path, bytes) in paths.iter().zip(before) {
            assert_eq!(fs::read(root.join(path)).unwrap(), bytes);
        }
        assert!(!crate::execution::publication::pending(&root));
        assert_eq!(server.requests().len(), if analysis { 2 } else { 1 });
        assert_eq!(
            server.remaining(),
            1,
            "a model cannot repair an exhausted project namespace"
        );
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn exhausted_question_ids_stop_as_a_project_guard_before_publication() {
        exhausted_namespace_stops_before_repair_or_publication(false).await;
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn exhausted_requirement_ids_stop_without_repairing_away_owner_information() {
        exhausted_namespace_stops_before_repair_or_publication(true).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_zero_allocation_round_still_passes_when_its_namespaces_are_full() {
        let value = json!({"questions":[],"contradictions":[],"coverage_view":[]});
        let (temp, engine, server) = setup(
            vec![ScriptedCall::new("interviewer", &value.to_string())],
            "generation-fixture",
        )
        .await;
        let root = temp.path().join("project");
        let mut ids = engine.project().ids.clone();
        for prefix in ["Q-VIS", "R-VIS", "A-VIS"] {
            ids.high_water.insert(prefix.into(), 999);
        }
        engine
            .write(crate::project::IDS, ids.write().as_bytes())
            .unwrap();
        engine.run(Command::Reload).await.unwrap();
        let before = fs::read(root.join(crate::project::IDS)).unwrap();
        let outcome = engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        assert!(
            matches!(outcome, crate::engine::Outcome::Round {ref questions,..} if questions.is_empty()),
            "{outcome:?}"
        );
        assert_eq!(fs::read(root.join(crate::project::IDS)).unwrap(), before);
        assert!(Project::load(&root).unwrap().questions.items.is_empty());
        assert_eq!(server.requests().len(), 1);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_batch_with_remaining_headroom_can_be_repaired_before_allocating_its_last_id() {
        let mut value = batch();
        let mut second = value["questions"][0].clone();
        second["key"] = json!("tmp:2");
        second["question"] = json!("Who receives invitations?");
        value["questions"].as_array_mut().unwrap().push(second);
        let (temp, engine, server) = setup(
            vec![
                ScriptedCall::new("interviewer", &value.to_string()),
                ScriptedCall::new("repairer", &batch().to_string()),
            ],
            "generation-fixture",
        )
        .await;
        let root = temp.path().join("project");
        let mut ids = engine.project().ids.clone();
        ids.high_water.insert("Q-VIS".into(), 998);
        engine
            .write(crate::project::IDS, ids.write().as_bytes())
            .unwrap();
        engine.run(Command::Reload).await.unwrap();
        let outcome = engine
            .run(Command::RunRound {
                scope: "vision".into(),
            })
            .await
            .unwrap();
        assert!(
            matches!(outcome,crate::engine::Outcome::Round {ref questions,..} if questions == &vec!["Q-VIS-999".to_string()]),
            "{outcome:?}"
        );
        let project = Project::load(&root).unwrap();
        assert_eq!(project.ids.high_water["Q-VIS"], 999);
        assert_eq!(project.questions.items.len(), 1);
        let run = &project.state.review["docs/interview/vision/round-01.md"].run_id;
        let ledger: crate::review::Ledger = toml::from_str(
            &fs::read_to_string(root.join(crate::review::ledger_path(run))).unwrap(),
        )
        .unwrap();
        assert_eq!(ledger.status, crate::review::ReviewStatus::Accepted);
        assert_eq!(ledger.attempts.len(), 2);
        assert!(
            ledger.attempts[0]
                .digest
                .iter()
                .any(|d| d.starts_with("ids.batch_capacity"))
        );
        assert!(ledger.attempts[1].passed);
        assert_eq!(server.requests().len(), 2);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn story_identity_reuse_needs_no_free_epic_or_story_ids() {
        let value = story_set_without_questions();
        let (temp, engine, server) = ready_story_split(
            value.clone(),
            vec![ScriptedCall::new("story-splitter", &value.to_string())],
        )
        .await;
        engine.run(close_backlog()).await.unwrap();
        let root = temp.path().join("project");
        let mut ids = engine.project().ids.clone();
        for prefix in ["E", "STORY", "Q-BLG"] {
            ids.high_water.insert(prefix.into(), 999);
        }
        engine
            .write(crate::project::IDS, ids.write().as_bytes())
            .unwrap();
        engine.run(Command::Reload).await.unwrap();
        let outcome = engine.run(Command::Split).await.unwrap();
        assert!(
            matches!(outcome, crate::engine::Outcome::Drafted { .. }),
            "{outcome:?}"
        );
        let project = Project::load(&root).unwrap();
        assert_eq!(project.backlog.epics[0].id, "E-001");
        assert_eq!(project.backlog.stories[0].id, "STORY-001");
        assert_eq!(project.ids, ids);
        assert!(!root.join("backlog/stories/STORY-1000.md").exists());
        assert_eq!(server.requests().len(), 4);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn new_story_splits_stop_if_either_identity_namespace_is_exhausted() {
        for prefix in ["E", "STORY"] {
            let (temp, engine, server) =
                ready_story_split(story_set_without_questions(), vec![]).await;
            let root = temp.path().join("project");
            let mut ids = engine.project().ids.clone();
            ids.high_water.insert(prefix.into(), 999);
            engine
                .write(crate::project::IDS, ids.write().as_bytes())
                .unwrap();
            engine.run(Command::Reload).await.unwrap();
            let before = fs::read(root.join(crate::project::IDS)).unwrap();
            let outcome = engine.run(close_backlog()).await.unwrap();
            let crate::engine::Outcome::Escalated { run_id, .. } = outcome else {
                panic!("the complete split must stop before allocating any identity: {outcome:?}");
            };
            let ledger: crate::review::Ledger = toml::from_str(
                &fs::read_to_string(root.join(crate::review::ledger_path(&run_id))).unwrap(),
            )
            .unwrap();
            assert_eq!(ledger.stop, Some(crate::review::StopReason::IdCapacity));
            assert_eq!(ledger.attempts.len(), 1);
            assert_eq!(fs::read(root.join(crate::project::IDS)).unwrap(), before);
            assert!(!root.join("backlog/stories/STORY-001.md").exists());
            assert!(!crate::execution::publication::pending(&root));
            assert_eq!(server.requests().len(), 3);
            assert!(server.failures().is_empty(), "{:?}", server.failures());
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn full_adr_namespace_blocks_new_decisions_but_allows_a_real_redraft() {
        for reuse in [false, true] {
            let (temp, engine, original_server) = ready_architecture_draft().await;
            let root = temp.path().join("project");
            let mut second_server = None;
            if reuse {
                engine
                    .run(Command::Draft {
                        layer: Layer::Architecture,
                    })
                    .await
                    .unwrap();
                let run = engine.project().state.review["docs/architecture.md"]
                    .run_id
                    .clone();
                let mut value: serde_json::Value = serde_json::from_slice(
                    &fs::read(root.join(crate::review::pending_path(&run))).unwrap(),
                )
                .unwrap();
                value["new_questions"] = json!([]);
                value["documents"][0]["sections"][0]["blocks"][0]["traces"] = json!(["R-ARC-001"]);
                let server = MockServer::start(Scenario::new(vec![ScriptedCall::new(
                    "repairer",
                    &value.to_string(),
                )]))
                .await
                .unwrap();
                let client = Client::new(
                    ModelConfig {
                        base_url: server.base_url(),
                        ..Default::default()
                    },
                    Capabilities::for_profile(ServerProfile::LlamaCpp),
                    Arc::new(SchemaStore::builtin().unwrap()),
                )
                .unwrap();
                engine.set_model(Some(Arc::new(client)));
                second_server = Some(server);
            }
            let mut ids = engine.project().ids.clone();
            ids.high_water.insert("ADR".into(), 9999);
            engine
                .write(crate::project::IDS, ids.write().as_bytes())
                .unwrap();
            engine.run(Command::Reload).await.unwrap();
            let before = fs::read(root.join(crate::project::IDS)).unwrap();
            let outcome = engine
                .run(if reuse {
                    Command::Redraft {
                        layer: Layer::Architecture,
                        note: Some("Keep the existing local storage decision.".into()),
                        finding: None,
                    }
                } else {
                    Command::Draft {
                        layer: Layer::Architecture,
                    }
                })
                .await
                .unwrap();
            if reuse {
                assert!(
                    matches!(outcome, crate::engine::Outcome::Drafted { .. }),
                    "{outcome:?}"
                );
                assert!(root.join("docs/adr/ADR-0001-use-local-storage.md").exists());
                assert_eq!(fs::read(root.join(crate::project::IDS)).unwrap(), before);
            } else {
                let crate::engine::Outcome::Escalated { run_id, .. } = outcome else {
                    panic!("a new ADR cannot exceed four digits: {outcome:?}");
                };
                let ledger: crate::review::Ledger = toml::from_str(
                    &fs::read_to_string(root.join(crate::review::ledger_path(&run_id))).unwrap(),
                )
                .unwrap();
                assert_eq!(ledger.stop, Some(crate::review::StopReason::IdCapacity));
                assert_eq!(ledger.attempts.len(), 1);
                assert_eq!(fs::read(root.join(crate::project::IDS)).unwrap(), before);
                assert!(!root.join("docs/architecture.md").exists());
            }
            assert!(
                !root
                    .join("docs/adr/ADR-10000-use-local-storage.md")
                    .exists()
            );
            assert!(!crate::execution::publication::pending(&root));
            assert_eq!(original_server.requests().len(), 8);
            assert!(
                original_server.failures().is_empty(),
                "{:?}",
                original_server.failures()
            );
            if let Some(server) = second_server {
                assert_eq!(server.requests().len(), 1);
                assert!(server.failures().is_empty(), "{:?}", server.failures());
            }
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn category_answers_cannot_bypass_exhausted_or_invalid_question_counters() {
        for mark in [999, u32::MAX] {
            let (temp, engine, server) = setup(
                vec![ScriptedCall::new("interviewer", &batch().to_string())],
                "generation-fixture",
            )
            .await;
            let root = temp.path().join("project");
            let mut config: toml::Value =
                toml::from_str(&fs::read_to_string(root.join("qboot.toml")).unwrap()).unwrap();
            config
                .as_table_mut()
                .unwrap()
                .entry("interview")
                .or_insert_with(|| toml::Value::Table(Default::default()))
                .as_table_mut()
                .unwrap()
                .insert("max_rounds".into(), toml::Value::Integer(1));
            engine
                .write("qboot.toml", toml::to_string(&config).unwrap().as_bytes())
                .unwrap();
            engine.run(Command::Reload).await.unwrap();
            engine
                .run(Command::RunRound {
                    scope: "vision".into(),
                })
                .await
                .unwrap();
            assert!(crate::interview::view(&engine.project(), "vision").cap_reached);
            let mut ids = engine.project().ids.clone();
            ids.high_water.insert("Q-VIS".into(), mark);
            engine
                .write(crate::project::IDS, ids.write().as_bytes())
                .unwrap();
            engine.run(Command::Reload).await.unwrap();
            let before = transport_tree(&root);
            let outcome = engine
                .run(Command::AnswerCategory {
                    scope: "vision".into(),
                    category: "actors".into(),
                    text: "A coordinator sends invitations.".into(),
                })
                .await;
            assert!(
                matches!(outcome,Err(ref e) if e.to_string().contains("ID")),
                "{outcome:?}"
            );
            assert_eq!(transport_tree(&root), before);
            assert_eq!(server.requests().len(), 1);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn model_start_rechecks_the_actual_allocator_before_using_loaded_counters() {
        for kind in ["missing", "malformed", "out-of-range"] {
            let (temp, engine, server) = setup(vec![], "generation-fixture").await;
            let root = temp.path().join("project");
            let target = root.join(crate::project::IDS);
            match kind {
                "missing" => fs::remove_file(&target).unwrap(),
                "malformed" => fs::write(&target, b"[not valid TOML").unwrap(),
                _ => {
                    let mut ids = engine.project().ids.clone();
                    ids.high_water.insert("Q-VIS".into(), u32::MAX);
                    fs::write(&target, ids.write()).unwrap();
                }
            }
            let before = transport_tree(&root);
            assert!(
                engine
                    .run(Command::RunRound {
                        scope: "vision".into()
                    })
                    .await
                    .is_err(),
                "{kind}"
            );
            assert!(server.requests().is_empty(), "{kind}");
            assert_eq!(transport_tree(&root), before, "{kind}");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn combined_author_and_critic_capacity_stops_publication_and_unchanged_retries() {
        let critique=json!({"lens":"contradiction","findings":[{"severity":"blocking","claim":"Invitation cancellation needs an explicit decision.","evidence":{"kind":"contradiction","excerpt":"The coordinator sends invitations.","against":"Who can cancel an invitation?"},"question_for_user":framed_value()}]}).to_string();
        let (temp, engine, server) = ready_draft(
            document_value(),
            vec![ScriptedCall::new("reviewer", &critique)],
        )
        .await;
        let root = temp.path().join("project");
        let config = fs::read_to_string(root.join("qboot.toml"))
            .unwrap()
            .replace("documents=[]", "documents=[\"contradiction\"]");
        engine.write("qboot.toml", config.as_bytes()).unwrap();
        engine.run(Command::Reload).await.unwrap();
        let mut ids = engine.project().ids.clone();
        ids.high_water.insert("Q-VIS".into(), 998);
        engine
            .write(crate::project::IDS, ids.write().as_bytes())
            .unwrap();
        engine.run(Command::Reload).await.unwrap();
        let paths = [
            QUESTIONS,
            crate::project::IDS,
            "docs/vision.md",
            "docs/interview/vision/adhoc.md",
        ];
        let before: Vec<_> = paths.iter().map(|p| fs::read(root.join(p)).ok()).collect();
        let outcome = engine
            .run(Command::Draft {
                layer: Layer::Vision,
            })
            .await
            .unwrap();
        let run_id = match outcome {
            crate::engine::Outcome::Escalated { run_id, .. } => run_id,
            other => panic!("two questions cannot share one available ID: {other:?}"),
        };
        let ledger_path = crate::review::ledger_path(&run_id);
        let ledger_bytes = fs::read(root.join(&ledger_path)).unwrap();
        let ledger: crate::review::Ledger =
            toml::from_str(std::str::from_utf8(&ledger_bytes).unwrap()).unwrap();
        assert_eq!(ledger.stop, Some(crate::review::StopReason::IdCapacity));
        assert_eq!(ledger.status, crate::review::ReviewStatus::NeedsHuman);
        assert_eq!(ledger.attempts.len(), 1);
        assert_eq!(ledger.attempts[0].role, "spec-writer");
        assert_eq!(ledger.attempts[0].findings.len(), 1);
        assert!(ledger.attempts[0].findings[0].asks());
        assert!(!ledger.attempts[0].passed);
        assert!(
            ledger.attempts[0]
                .digest
                .iter()
                .any(|d| d.starts_with("ids.batch_capacity"))
        );
        let retry = engine
            .run(Command::ResolveEscalation {
                run_id: run_id.clone(),
                action: crate::conduct::EscalationAction::RetryWithNote {
                    note: "Preserve both decisions.".into(),
                },
            })
            .await;
        assert!(
            matches!(retry, Ok(crate::engine::Outcome::Escalated {run_id: ref id,..}) if id == &run_id),
            "an unchanged allocator failure cannot be sent to a repairer: {retry:?}"
        );
        assert_eq!(fs::read(root.join(&ledger_path)).unwrap(), ledger_bytes);
        for (path, bytes) in paths.iter().zip(before) {
            assert_eq!(fs::read(root.join(path)).ok(), bytes);
        }
        assert!(!crate::execution::publication::pending(&root));
        assert_eq!(server.requests().len(), 5);
        assert!(server.failures().is_empty(), "{:?}", server.failures());
    }
}
