//! Model orchestration for the bounded Sprint 0 experiment; deterministic checks
//! and scratch workspaces live in code_loop. Every author/auditor uses review::run.
use super::*;
use crate::{
    code_loop::{self, Dispute, TaskState},
    planning::TaskDoc,
};
use std::{collections::BTreeMap, sync::Mutex, time::Instant};
mod audit;
mod configuration;

fn params(project: &Project, task: &TaskDoc) -> Params {
    Params {
        values: vec![
            ("layer", "sprint0".into()),
            ("story_id", "sprint0".into()),
            ("task_id", task.id.clone()),
            ("project_name", project.name.clone()),
        ],
    }
    .with_project(project)
}
fn code_key(id: &str, tests: bool) -> String {
    format!(
        "{}/{}",
        crate::sprint0::task_path(id),
        if tests { "tests" } else { "code" }
    )
}

struct ResumeCode {
    ledger: Ledger,
    value: Value,
    by_user: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct AuditInput {
    dispute: Dispute,
    test_text: String,
    run_id: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct CodeRecovery {
    value: Option<Value>,
    ledger: Ledger,
    candidate: Option<Value>,
}

fn recovery_path(id: &str) -> String {
    format!(".qboot/code/{id}.review.json")
}

enum AuditResult {
    Ruled(bool, String),
    Escalated(Outcome),
}

impl Engine {
    pub(crate) async fn resume_test_audit(
        &self,
        mut ledger: Ledger,
        note: Option<String>,
        observed: Option<&[u8]>,
    ) -> Result<Outcome, CoreError> {
        self.reload();
        let id = ledger
            .scope
            .strip_prefix("code:")
            .and_then(|s| s.strip_suffix(":audit"))
            .filter(|id| crate::planning::numbered(id, "TASK-"))
            .ok_or_else(|| refused("invalid test audit scope"))?
            .to_string();
        let project = self.project().clone();
        if !crate::sprint0::review_gate(&project, false).passed
            || Layer::ALL
                .iter()
                .any(|&l| project.layer_state(l) != LayerState::Approved)
            || !crate::gates::g11(&project).0.passed
        {
            return Err(refused(
                "restore the approved specification and Sprint 0 plan before resuming an audit",
            ));
        }
        if !crate::sprint0::task_ids(&project).contains(&id) {
            return Err(refused("this task is not in the active Sprint 0 plan"));
        }
        let task =
            crate::sprint0::task(&project, &id).ok_or_else(|| refused("missing Sprint 0 task"))?;
        let input = audit::bound_subject(self.root(), &ledger)?;
        let (value, candidate_token) = self.resume_value(&ledger, observed)?;
        ledger
            .metadata_inputs
            .insert(review::pending_path(&ledger.run_id), candidate_token);
        let by_user = note.is_none();
        if let Some(note) = note {
            ledger.notes.push(note);
            ledger.max_attempts = ledger.max_attempts.max(
                u32::try_from(ledger.attempts.len())
                    .unwrap_or(u32::MAX)
                    .saturating_add(1),
            );
        }
        let mut state = code_loop::load(&project, &id);
        if !state.test_names.contains(&input.dispute.test_name) {
            state.test_names.push(input.dispute.test_name.clone());
        }
        if let AuditResult::Escalated(outcome) = self
            .audit_dispute(
                &project,
                &task,
                &state,
                &input.dispute,
                &input.test_text,
                Some((ledger, value, by_user)),
            )
            .await?
        {
            return Ok(outcome);
        }
        self.code_task(&id, None).await
    }
    fn accept_code_tests(
        &self,
        state: &mut TaskState,
        value: Value,
        ledger: Ledger,
    ) -> Result<(), CoreError> {
        self.publish_code(state, &value, ledger, true)?;
        self.reload();
        Ok(())
    }

    pub(crate) async fn resume_code(
        &self,
        mut ledger: Ledger,
        note: Option<String>,
        observed: Option<&[u8]>,
    ) -> Result<Outcome, CoreError> {
        if ledger.stop == Some(review::StopReason::OperatorDecision)
            || review::awaiting_operator_decision(&ledger)
        {
            return Err(refused(
                "resolve the operator decision in the design and approve a replacement plan before resuming code; a repair note or edited implementation cannot approve changed behaviour",
            ));
        }
        self.reload();
        let id = ledger
            .scope
            .strip_prefix("code:")
            .and_then(|s| s.split(':').next())
            .ok_or_else(|| refused("invalid code review scope"))?
            .to_string();
        if !crate::planning::numbered(&id, "TASK-") {
            return Err(refused("invalid code review task"));
        }
        if !crate::sprint0::task_ids(&self.project()).contains(&id) {
            return Err(refused("this task is not in the active Sprint 0 plan"));
        }
        let (value, candidate_token) = self.resume_value(&ledger, observed)?;
        ledger
            .metadata_inputs
            .insert(review::pending_path(&ledger.run_id), candidate_token);
        let by_user = note.is_none();
        if let Some(note) = note {
            ledger.notes.push(note);
            ledger.max_attempts = ledger.max_attempts.max(
                u32::try_from(ledger.attempts.len())
                    .unwrap_or(u32::MAX)
                    .saturating_add(1),
            );
        }
        if ledger.scope.ends_with(":tests") {
            let project = self.project().clone();
            if Layer::ALL
                .iter()
                .any(|&l| project.layer_state(l) != LayerState::Approved)
                || !crate::sprint0::review_gate(&project, false).passed
            {
                return Err(refused(
                    "restore reviewed design and Sprint 0 inputs before resuming tests",
                ));
            }
            let task = crate::sprint0::task(&project, &id)
                .ok_or_else(|| refused("Sprint 0 task is missing"))?;
            let mut state = code_loop::load(&project, &id);
            let rewrite=state.rewrite_test.as_ref().map(|name|serde_json::json!({"test_name":name,"reason":"Resume the independent auditor-authorized rewrite; preserve all other tests."}).to_string());
            let mut test_state = state.clone();
            if rewrite.is_some() {
                test_state.frozen_hashes.clear();
            }
            let guard = self.begin()?;
            let mut spec = self.code_spec(
                &project,
                &task,
                &test_state,
                true,
                guard.token.clone(),
                Arc::new(Mutex::new(None)),
                Some((ledger, value)),
                Vec::new(),
                rewrite.as_deref(),
            )?;
            spec.resume_by_user = by_user;
            match self
                .execute_code_review(spec, guard, &state.frozen_hashes)
                .await?
            {
                End::Accepted { value, ledger } => {
                    self.accept_code_tests(&mut state, value, ledger)?
                }
                End::Escalated { ledger, .. } => {
                    return Ok(Outcome::Escalated {
                        run_id: ledger.run_id,
                        artifact: ledger.artifact,
                    });
                }
            }
            return self.code_task(&id, None).await;
        }
        self.code_task(
            &id,
            Some(ResumeCode {
                ledger,
                value,
                by_user,
            }),
        )
        .await
    }
    fn save_code_state(&self, state: &TaskState) -> Result<(), CoreError> {
        self.write(
            &code_loop::state_path(&state.task),
            toml::to_string(state)
                .map_err(|e| refused(e.to_string()))?
                .as_bytes(),
        )
    }

    #[allow(clippy::too_many_arguments)] // Inputs mirror the generic review::Spec.
    fn code_spec<'a>(
        &self,
        project: &'a Project,
        task: &'a TaskDoc,
        state: &'a TaskState,
        tests: bool,
        cancel: CancellationToken,
        latest: Arc<Mutex<Option<Value>>>,
        mut resume: Option<(Ledger, Value)>,
        repair_first: Vec<SemanticIssue>,
        rewrite: Option<&str>,
    ) -> Result<Spec<'a>, CoreError> {
        // Declared context must belong to the witnessed source population before
        // it can enter a model request, including custom task cards.
        crate::execution::TaskInputs::capture(project, &task.id)?;
        code_loop::exact::validate_scope(project, task).map_err(refused)?;
        let schema = code_loop::exact::schema(task, tests).map_err(refused)?;
        let scoped = code_loop::exact::scope(task).map_err(refused)?.is_some();
        if let Some((ledger, _)) = &mut resume
            && !tests
            && let Some(witness) = &mut ledger.frozen_inputs
        {
            witness.advance_tests(project, &task.id, state)?;
        }
        let frozen_inputs = match &resume {
            Some((ledger, _)) => ledger.frozen_inputs.clone(),
            None => Some(crate::execution::plan_inputs(project)?),
        };
        let configuration = configuration::facts(
            self.root(),
            task,
            frozen_inputs
                .as_ref()
                .ok_or_else(|| refused("code review has no pinned execution inputs"))?,
        )?;
        let run_id = resume.as_ref().map_or_else(
            || review::new_run_id(if tests { "test-code" } else { "implementation" }),
            |(l, _)| l.run_id.clone(),
        );
        let mut metadata_inputs = crate::execution::publication::metadata_inputs(
            project,
            &run_id,
            resume.as_ref().map(|(l, _)| l),
        )?;
        if let Some((ledger, _)) = &resume
            && let Some(token) = ledger.metadata_inputs.get(&review::pending_path(&run_id))
        {
            metadata_inputs.insert(review::pending_path(&run_id), token.clone());
        }
        let client = self.client()?;
        let mut author = Prompt::load(
            self.root(),
            if tests { "test-writer" } else { "implementer" },
        )?;
        if scoped {
            configuration::require_complete(&mut author);
        }
        if schema == "code_change_exact" {
            author.system.push_str("\nThe engine selected the approved exact-edit protocol for this task. This overrides the default whole-file-only output instruction for scoped existing files: use edits with path, source_sha256 and exact old/new replacements. Full-file outputs remain available for declared new files. Follow the pinned literal scope and schema; never return a scoped file in files.");
        }
        let mut literal_inputs = Vec::new();
        if !tests {
            let writable: Vec<_> = task
                .files
                .iter()
                .map(|p| p.strip_prefix("new:").unwrap_or(p))
                .filter(|p| !code_loop::test_file(p))
                .collect();
            literal_inputs.push(format!("Writable implementation outputs (return only these paths): {}. Frozen tests are read-only and must be omitted from files, even unchanged.",writable.join(", ")));
            if schema == "code_change_exact" {
                literal_inputs.push("This approved task enables exact edits. For each scoped existing file return edits:[{path,source_sha256,replacements:[{old,new}]}]. Use the provided whole-file hash and nonempty, globally unique exact old text entirely within one approved literal span. Match every edit against the original file; never approximate, normalize, overlap edits or return whole contents for a scoped file. New/small unscoped files still use files:[{path,content}]. At most 150 removed plus inserted lines across this result. A repairer may instead return a separate dispute. Literal spans are the approved context, not complete files.".into());
            }
        }
        if let Some(note) = rewrite {
            literal_inputs.push(format!("The independent test auditor upheld this dispute. Rewrite the disputed test, preserve every other assertion, and ensure every named test still fails against the stub for the right reason:\n{note}"));
        }
        if let Some(facts) = configuration {
            literal_inputs.push(facts);
        }
        let literal_inputs = (!literal_inputs.is_empty()).then(|| literal_inputs.join("\n\n"));
        let parameters = params(project, task);
        let budget =
            configuration::budget(client.config().prompt_budget(author.max_tokens), scoped);
        let assembled = configuration::assemble_author(
            project,
            &author,
            &parameters,
            literal_inputs.as_deref(),
            budget,
        )?;
        let (mut inputs, input_versions) = context::inputs_observed(project, &author, &parameters)?;
        if let Some(literal) = &literal_inputs {
            inputs.push_str(&format!("\n\n{literal}"));
        }
        context::merge_inputs(&mut metadata_inputs, assembled.metadata_inputs.clone())?;
        context::merge_inputs(&mut metadata_inputs, input_versions)?;
        let mut repairer = Prompt::load(self.root(), "repairer")?;
        configuration::require_inputs(&mut repairer);
        if scoped {
            configuration::require_complete(&mut repairer);
        }
        let rewrite_name = rewrite
            .and_then(|note| serde_json::from_str::<Value>(note).ok())
            .and_then(|v| v["test_name"].as_str().map(str::to_string));
        let mut constraints = state.clone();
        let mut global =
            code_loop::frozen(project, rewrite_name.as_ref().map(|_| task.id.as_str()))
                .map_err(refused)?;
        global.extend(constraints.frozen_hashes.clone());
        constraints.frozen_hashes = global;
        let mut reviewer = Prompt::load(self.root(), "reviewer")?;
        configuration::require_inputs(&mut reviewer);
        if scoped {
            configuration::require_complete(&mut reviewer);
        }
        let engine = self.clone();
        let verify_cancel = cancel.clone();
        let evidence_cancel = cancel.clone();
        let critique=Some(review::Critique {
            literal_artifact: None,
            meaning: None,
            question_projector: None,
            literal_inputs: None,
            question_reviewer: None,
            question_review:false,
            budget:configuration::budget(client.config().prompt_budget(reviewer.max_tokens),scoped),temperature:project.config_f32("review","critic_temperature",reviewer.temperature),
            artifact_kind:if tests {"Generated tests: compare each assertion and expected result with the approved contract and task. Cite an exact test excerpt and its conflicting contract ID. Do not infer expected behaviour from an implementation; none is provided."} else {"Sprint 0 implementation; findings must include a runnable counterexample with covers naming an active contract/requirement"}.into(),
            evidence_kinds:if tests {&["contradiction","excerpt","missing_id"]} else {&["counterexample","check"]},lenses:project.lenses(if tests {"test_code"} else {"code"}),reviewer,
            render:Box::new(move |value|code_loop::exact::review_docs(project,task,value)),
            active_ids:project.active_ids(),in_scope:None,
        });
        context::merge_inputs(
            &mut metadata_inputs,
            context::declared_inputs(project, &repairer, &parameters)?,
        )?;
        if let Some(c) = &critique {
            context::merge_inputs(
                &mut metadata_inputs,
                context::declared_inputs(project, &c.reviewer, &parameters)?,
            )?;
        }
        Ok(Spec {
            project,
            frozen_inputs,
            metadata_inputs,
            run_id,
            kind: "code_change",
            kind_text: if tests {
                "test code"
            } else {
                "implementation code"
            },
            artifact: code_key(&task.id, tests),
            author_role: author.role.clone(),
            scope: format!(
                "code:{}:{}",
                task.id,
                if tests { "tests" } else { "implementation" }
            ),
            project_name: project.name.clone(),
            max_attempts: resume.as_ref().map_or_else(
                || project.config_u32("review", "max_attempts", 4).clamp(2, 6),
                |(l, _)| l.max_attempts,
            ),
            author: ChatRequest {
                role: author.role,
                system: assembled.system,
                user: assembled.user,
                schema: Some(schema.into()),
                temperature: author.temperature,
                max_tokens: author.max_tokens,
            },
            budget,
            repair_budget: configuration::budget(
                client.config().prompt_budget(repairer.max_tokens),
                scoped,
            ),
            input_limit: scoped.then_some(configuration::MICROTASK_INPUT_TOKENS),
            repair_temperature: project.config_f32(
                "review",
                "repair_temperature",
                repairer.temperature,
            ),
            repairer,
            inputs,
            author_admission: None,
            precheck: Box::new(move |v| {
                code_loop::precheck_rewrite(project, task, state, tests, v, rewrite_name.as_deref())
            }),
            verify: Box::new(move |v| {
                *latest.lock().unwrap_or_else(|e| e.into_inner()) = Some(v.clone());
                code_loop::verify(
                    project,
                    task,
                    &constraints,
                    tests,
                    v,
                    &verify_cancel,
                    &mut |stream, line| {
                        engine.emit(Event::CommandOutput {
                            stream,
                            line: line.into(),
                        })
                    },
                )
            }),
            critique,
            resume,
            resume_by_user: false,
            repair_first,
            code_evidence: Some(Box::new(move |e, v| {
                code_loop::counterexample(project, task, state, e, v, &evidence_cancel)
            })),
        })
    }

    async fn execute_code_review(
        &self,
        spec: Spec<'_>,
        guard: TaskGuard,
        frozen: &BTreeMap<String, String>,
    ) -> Result<End, CoreError> {
        let client = self.client()?;
        let (sink, pump) = self.sink((
            spec.budget,
            spec.repair_budget,
            spec.critique.as_ref().map_or(0, |c| c.budget),
        ));
        let engine = self.clone();
        // A setup refusal must not lose the editor's repair registration.
        self.inner
            .fixing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&spec.run_id);
        let result = review::run(
            &client,
            spec,
            &sink,
            guard.token.clone(),
            &move |progress| engine.emit(Event::Review { progress }),
        )
        .await;
        drop(sink);
        let _ = pump.await;
        drop(guard);
        let mut result = result?;
        let escalated = matches!(&result, End::Escalated { .. });
        let (ledger, value) = match &mut result {
            End::Accepted { value, ledger } => (ledger, Some(value)),
            End::Escalated { value, ledger } => (ledger, value.as_mut()),
        };
        ledger.frozen_hashes = frozen.clone();
        if escalated {
            *ledger = self.record(ledger, value.as_deref(), None)?;
        }
        self.reload();
        Ok(result)
    }

    async fn audit_dispute(
        &self,
        project: &Project,
        task: &TaskDoc,
        state: &TaskState,
        dispute: &Dispute,
        test_text: &str,
        resume: Option<(Ledger, Value, bool)>,
    ) -> Result<AuditResult, CoreError> {
        let frozen_inputs = match &resume {
            Some((ledger, _, _)) => ledger.frozen_inputs.clone(),
            None => Some(crate::execution::plan_inputs(project)?),
        };
        let configuration = configuration::facts(
            self.root(),
            task,
            frozen_inputs
                .as_ref()
                .ok_or_else(|| refused("test audit has no pinned execution inputs"))?,
        )?;
        if !state.test_names.contains(&dispute.test_name) {
            return Err(refused("the dispute must name a frozen test of this task"));
        }
        let specification = code_loop::spec_text(project, &dispute.spec_ref)
            .ok_or_else(|| refused("the dispute cites no active specification text"))?;
        let key = crate::hash::sha256_hex(serde_json::json!({"task":task.id,"dispute":dispute,"test":test_text,"specification":specification}).to_string().as_bytes());
        let cache_path = format!(".qboot/code/audits/{key}.json");
        let cache_before =
            crate::fsio::confined::inspect(self.root(), &cache_path, 32 * 1024 * 1024)?;
        if resume.is_none()
            && let Some(file) = &cache_before
        {
            let input: AuditInput =
                serde_json::from_slice(&file.bytes).map_err(|e| refused(e.to_string()))?;
            let ledger = review::load_ledger(self.root(), &input.run_id)?;
            let bound = audit::bound_subject(self.root(), &ledger)?;
            if bound != input
                || bound.dispute != *dispute
                || bound.test_text != test_text
                || ledger.kind != "test_dispute"
                || ledger.scope != format!("code:{}:audit", task.id)
                || ledger.artifact
                    != format!(
                        "{}#audit-{}",
                        crate::sprint0::task_path(&task.id),
                        dispute.test_name
                    )
            {
                return Err(refused(
                    "cached audit does not match this exact task, dispute and test subject",
                ));
            }
            if ledger.status == ReviewStatus::Accepted
                && ledger
                    .frozen_inputs
                    .as_ref()
                    .is_some_and(|w| w.matches_fresh(self.root()))
            {
                let ruling: Value = serde_json::from_slice(&crate::fsio::require_project(
                    self.root(),
                    &review::pending_path(&input.run_id),
                    32 * 1024 * 1024,
                )?)
                .map_err(|e| refused(e.to_string()))?;
                if ledger
                    .attempts
                    .last()
                    .is_none_or(|a| a.artifact_hash != review::artifact_hash(&ruling))
                {
                    return Err(refused("the accepted audit ruling changed on disk"));
                }
                if !audit::check_ruling(&ruling, dispute, &specification).is_empty() {
                    return Err(refused(
                        "cached audit ruling does not address this exact test and specification",
                    ));
                }
                return Ok(AuditResult::Ruled(
                    ruling["ruling"].as_str() == Some("upheld"),
                    input.run_id,
                ));
            }
            if ledger.status == ReviewStatus::NeedsHuman {
                return Ok(AuditResult::Escalated(Outcome::Escalated {
                    run_id: ledger.run_id,
                    artifact: ledger.artifact,
                }));
            }
        }
        let guard = self.begin()?;
        let client = self.client()?;
        let mut author = Prompt::load(self.root(), "test-auditor")?;
        author.slots = vec![crate::prompts::Slot {
            name: "Specification, test and dispute (no implementation)".into(),
            source: "review:inputs".into(),
            priority: 1,
            truncate: None,
        }];
        let mut input = format!(
            "## Specification\n{specification}\n\n## Disputed test\n{test_text}\n\n## Dispute\n{}",
            serde_json::to_string_pretty(dispute).unwrap_or_default()
        );
        if let Some(facts) = configuration {
            input.push_str(&format!("\n\n{facts}"));
        }
        let slots = context::ReviewSlots {
            inputs: input.clone(),
            ..Default::default()
        };
        let mut parameters = params(project, task);
        parameters
            .values
            .push(("test_name", dispute.test_name.clone()));
        let scoped = code_loop::exact::scope(task).map_err(refused)?.is_some();
        if scoped {
            configuration::require_complete(&mut author);
        }
        let budget =
            configuration::budget(client.config().prompt_budget(author.max_tokens), scoped);
        let assembled = context::assemble(project, &author, &parameters, Some(&slots), budget)?;
        let mut repairer = Prompt::load(self.root(), "repairer")?;
        repairer.slots = [
            ("Specification, test and dispute", "review:inputs", 1),
            ("Current ruling", "review:artifact", 1),
            ("What failed", "review:digest", 1),
            ("Earlier attempts", "review:ledger", 2),
        ]
        .into_iter()
        .map(|(name, source, priority)| crate::prompts::Slot {
            name: name.into(),
            source: source.into(),
            priority,
            truncate: None,
        })
        .collect();
        configuration::require_inputs(&mut repairer);
        let expected = dispute.clone();
        if scoped {
            configuration::require_complete(&mut repairer);
        }
        let spec_text = specification.clone();
        let run_id = resume.as_ref().map_or_else(
            || review::new_run_id("test-audit"),
            |(l, _, _)| l.run_id.clone(),
        );
        let audit_input = AuditInput {
            dispute: dispute.clone(),
            test_text: test_text.into(),
            run_id: run_id.clone(),
        };
        let audit_json =
            serde_json::to_vec_pretty(&audit_input).map_err(|e| refused(e.to_string()))?;
        let subject_path = audit::subject_path(&run_id);
        if let Some((ledger, _, _)) = &resume {
            if audit::bound_subject(self.root(), ledger)? != audit_input {
                return Err(refused("audit subject changed before resumption"));
            }
        } else {
            crate::fsio::confined::write_new(self.root(), &subject_path, &audit_json, 0o600, None)?;
        }
        let by_user = resume.as_ref().is_some_and(|(_, _, b)| *b);
        let max_attempts = resume.as_ref().map_or_else(
            || project.config_u32("review", "max_attempts", 4).clamp(2, 6),
            |(l, _, _)| l.max_attempts,
        );
        let mut metadata_inputs = crate::execution::publication::metadata_inputs(
            project,
            &run_id,
            resume.as_ref().map(|(l, _, _)| l),
        )?;
        context::merge_inputs(&mut metadata_inputs, assembled.metadata_inputs.clone())?;
        let subject_token = if let Some((ledger, _, _)) = &resume {
            ledger
                .metadata_inputs
                .get(&subject_path)
                .cloned()
                .ok_or_else(|| refused("audit has no retained subject witness"))?
        } else {
            let file =
                crate::fsio::confined::inspect(self.root(), &subject_path, 32 * 1024 * 1024)?
                    .ok_or_else(|| refused("audit subject is missing after publication"))?;
            if file.bytes != audit_json {
                return Err(refused("audit subject changed during publication"));
            }
            crate::execution::publication::metadata_token(&file)
        };
        context::merge_inputs(
            &mut metadata_inputs,
            BTreeMap::from([(subject_path, subject_token)]),
        )?;
        if let Some((ledger, _, _)) = &resume
            && let Some(token) = ledger.metadata_inputs.get(&review::pending_path(&run_id))
        {
            metadata_inputs.insert(review::pending_path(&run_id), token.clone());
        }
        let spec = Spec {
            project,
            frozen_inputs,
            metadata_inputs,
            run_id,
            kind: "test_dispute",
            kind_text: "test dispute ruling",
            artifact: format!(
                "{}#audit-{}",
                crate::sprint0::task_path(&task.id),
                dispute.test_name
            ),
            author_role: author.role.clone(),
            scope: format!("code:{}:audit", task.id),
            project_name: project.name.clone(),
            max_attempts,
            author: ChatRequest {
                role: author.role,
                system: assembled.system,
                user: assembled.user,
                schema: Some("test_audit".into()),
                temperature: author.temperature,
                max_tokens: author.max_tokens,
            },
            budget,
            repair_budget: configuration::budget(
                client.config().prompt_budget(repairer.max_tokens),
                scoped,
            ),
            input_limit: scoped.then_some(configuration::MICROTASK_INPUT_TOKENS),
            repair_temperature: repairer.temperature,
            repairer,
            inputs: input,
            author_admission: None,
            precheck: Box::new(move |value| audit::check_ruling(value, &expected, &spec_text)),
            verify: Box::new(|_| Vec::new()),
            critique: None,
            resume: resume.map(|(l, v, _)| (l, v)),
            resume_by_user: by_user,
            repair_first: Vec::new(),
            code_evidence: None,
        };
        match self
            .execute_code_review(spec, guard, &state.frozen_hashes)
            .await?
        {
            End::Accepted { value, ledger } => {
                crate::execution::require_current(&ledger, self.root())?;
                self.record(&ledger, Some(&value), None)?;
                audit::publish_hint(self, &cache_path, cache_before.as_ref(), &audit_json)?;
                Ok(AuditResult::Ruled(
                    value["ruling"].as_str() == Some("upheld"),
                    ledger.run_id,
                ))
            }
            End::Escalated { ledger, .. } => {
                // execute_code_review has already durably recorded escalation.
                audit::publish_hint(self, &cache_path, cache_before.as_ref(), &audit_json)?;
                Ok(AuditResult::Escalated(Outcome::Escalated {
                    run_id: ledger.run_id,
                    artifact: ledger.artifact,
                }))
            }
        }
    }

    async fn write_tests(
        &self,
        project: &Project,
        task: &TaskDoc,
        state: &mut TaskState,
        rewrite: Option<&str>,
    ) -> Result<Option<Outcome>, CoreError> {
        let guard = self.begin()?;
        let mut unfrozen = state.clone();
        if rewrite.is_some() {
            unfrozen.frozen_hashes.clear();
            state.rewrite_test = rewrite
                .and_then(|note| serde_json::from_str::<Value>(note).ok())
                .and_then(|v| v["test_name"].as_str().map(str::to_string));
            self.save_code_state(state)?;
        }
        let spec = self.code_spec(
            project,
            task,
            &unfrozen,
            true,
            guard.token.clone(),
            Arc::new(Mutex::new(None)),
            None,
            Vec::new(),
            rewrite,
        )?;
        match self
            .execute_code_review(spec, guard, &BTreeMap::new())
            .await?
        {
            End::Accepted { value, ledger } => {
                self.accept_code_tests(state, value, ledger)?;
                Ok(None)
            }
            End::Escalated { ledger, .. } => {
                state.phase = "needs_human".into();
                state.test_run = Some(ledger.run_id.clone());
                self.save_code_state(state)?;
                Ok(Some(Outcome::Escalated {
                    run_id: ledger.run_id,
                    artifact: ledger.artifact,
                }))
            }
        }
    }

    pub(crate) async fn run_code_task(&self, id: &str) -> Result<Outcome, CoreError> {
        self.code_task(id, None).await
    }

    async fn code_task(&self, id: &str, pending: Option<ResumeCode>) -> Result<Outcome, CoreError> {
        self.writable()?;
        self.reload();
        if !crate::planning::numbered(id, "TASK-") {
            return Err(refused("invalid task ID"));
        }
        let project = self.project().clone();
        if Layer::ALL
            .iter()
            .any(|&l| project.layer_state(l) != LayerState::Approved)
            || !crate::gates::g11(&project).0.passed
        {
            return Err(refused(
                "approve all design layers before running a Sprint 0 code task",
            ));
        }
        if !crate::sprint0::task_ids(&project).iter().any(|t| t == id) {
            return Err(refused("only a task in the accepted Sprint 0 plan can run"));
        }
        if !crate::sprint0::review_gate(&project, false).passed {
            return Err(refused("the Sprint 0 plan or task cards need review"));
        }
        let task = crate::sprint0::task(&project, id)
            .ok_or_else(|| refused("the Sprint 0 task card does not parse"))?;
        if !crate::planning::gates::task_check(&project, &task).passed {
            return Err(refused("the Sprint 0 card fails G10"));
        }
        for dependency in &task.depends_on {
            if !code_loop::accepted(&project, &code_loop::load(&project, dependency)) {
                return Err(refused(format!("complete dependency {dependency} first")));
            }
        }
        let mut state = code_loop::load(&project, id);
        if state.phase == "invalid_state" {
            return Err(refused(
                "the code-task state is unreadable; preserve the audit logs and restore a verified state before continuing",
            ));
        }
        if state.phase == "accepted" {
            return if code_loop::accepted(&project, &state) {
                Ok(Outcome::Done)
            } else {
                Err(refused(
                    "accepted code or a frozen test changed on disk; review it before continuing",
                ))
            };
        }
        let mut recovery = if pending.is_none() && state.phase == "auditing" {
            self.require_no_escalation(&format!("code:{id}:audit"))?;
            let path = recovery_path(id);
            Some(
                serde_json::from_slice::<CodeRecovery>(&crate::fsio::require_project(
                    self.root(),
                    &path,
                    32 * 1024 * 1024,
                )?)
                .map_err(|e| refused(e.to_string()))?,
            )
        } else {
            None
        };
        if pending.is_none() && recovery.is_none() {
            self.require_no_escalation(&format!("code:{id}:tests"))?;
            self.require_no_escalation(&format!("code:{id}:implementation"))?;
        }
        self.save_state(|state| state.project.sprint0_ready = false)?;
        let started = Instant::now();
        if state.test_names.is_empty() {
            state.test_names = task.tests.clone();
        }
        if !state.red_first
            && let Some(outcome) = self.write_tests(&project, &task, &mut state, None).await?
        {
            return Ok(outcome);
        }
        let mut by_user = pending.as_ref().is_some_and(|p| p.by_user);
        let mut resume = pending.map(|p| (p.ledger, p.value));
        let mut repair_first = Vec::new();
        loop {
            self.reload();
            let project = self.project().clone();
            let (end, candidate) = if let Some(saved) = recovery.take() {
                (
                    End::Escalated {
                        value: saved.value,
                        ledger: saved.ledger,
                    },
                    saved.candidate,
                )
            } else {
                let guard = self.begin()?;
                let latest = Arc::new(Mutex::new(None));
                let mut spec = self.code_spec(
                    &project,
                    &task,
                    &state,
                    false,
                    guard.token.clone(),
                    latest.clone(),
                    resume.take(),
                    std::mem::take(&mut repair_first),
                    None,
                )?;
                spec.resume_by_user = by_user;
                by_user = false;
                let end = self
                    .execute_code_review(spec, guard, &state.frozen_hashes)
                    .await?;
                let candidate = latest.lock().unwrap_or_else(|e| e.into_inner()).clone();
                (end, candidate)
            };
            match end {
                End::Accepted { value, ledger } => {
                    crate::execution::require_current(&ledger, self.root())?;
                    let errors = code_loop::precheck(&project, &task, &state, false, &value);
                    if !errors.is_empty() {
                        return Err(refused(
                            "a frozen input changed before acceptance; no code was written",
                        ));
                    }
                    state.elapsed_ms = state.elapsed_ms.saturating_add(
                        u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                    );
                    self.publish_code(&mut state, &value, ledger, false)?;
                    self.reload();
                    return Ok(Outcome::Done);
                }
                End::Escalated { value, mut ledger } => {
                    state.code_run = Some(ledger.run_id.clone());
                    if matches!(
                        ledger.stop,
                        Some(review::StopReason::Counterexample | review::StopReason::TestDispute)
                    ) {
                        state.phase = "auditing".into();
                        self.save_code_state(&state)?;
                        let saved = CodeRecovery {
                            value: value.clone(),
                            ledger: ledger.clone(),
                            candidate: candidate.clone(),
                        };
                        self.write(
                            &recovery_path(id),
                            &serde_json::to_vec_pretty(&saved)
                                .map_err(|e| refused(e.to_string()))?,
                        )?;
                    }
                    if ledger.stop == Some(review::StopReason::Counterexample) {
                        let findings = ledger
                            .attempts
                            .last()
                            .map(|a| a.findings.clone())
                            .unwrap_or_default();
                        let mut added = 0;
                        for finding in findings
                            .iter()
                            .filter(|f| f.blocks() && f.evidence_kind == "counterexample")
                        {
                            let evidence: Value = serde_json::from_str(
                                finding.counterexample_json.as_deref().unwrap_or("null"),
                            )
                            .map_err(|e| refused(e.to_string()))?;
                            let name = evidence["test_name"]
                                .as_str()
                                .ok_or_else(|| refused("counterexample has no test name"))?
                                .to_string();
                            if state.test_names.contains(&name) {
                                continue;
                            }
                            let file = code_loop::counterexample_file(&project, &state, &evidence)
                                .map_err(refused)?;
                            let reference = evidence["covers"]
                                .as_str()
                                .ok_or_else(|| {
                                    refused("counterexample has no specification reference")
                                })?
                                .to_string();
                            let dispute=Dispute{test_name:name.clone(),spec_ref:reference,reason:"Challenge whether this proposed counterexample matches the cited specification. Uphold this challenge only if the test contradicts or adds to that specification.".into(),spec_excerpt:String::new(),ruling:None};
                            let mut proposed = state.clone();
                            proposed.test_names.push(name.clone());
                            let audit_result = self
                                .audit_dispute(
                                    &project,
                                    &task,
                                    &proposed,
                                    &dispute,
                                    &file.content,
                                    None,
                                )
                                .await?;
                            let (challenge_upheld, audit) = match audit_result {
                                AuditResult::Ruled(upheld, run) => (upheld, run),
                                AuditResult::Escalated(outcome) => return Ok(outcome),
                            };
                            ledger.notes.push(format!(
                                "Counterexample {name}, independent audit {audit}: {}",
                                if challenge_upheld {
                                    "does not match specification"
                                } else {
                                    "matches specification"
                                }
                            ));
                            if challenge_upheld {
                                continue;
                            }
                            proposed.frozen_hashes.extend(
                                code_loop::frozen(&project, Some(&task.id)).map_err(refused)?,
                            );
                            // The audited append is the sole authorized change;
                            // every other frozen file remains protected in red-first.
                            proposed.frozen_hashes.remove(&file.path);
                            let tests_inputs =
                                crate::execution::plan_inputs(&Project::load(self.root())?)?;
                            let tests_run = review::new_run_id("counterexample-tests");
                            let tests_metadata = crate::execution::publication::metadata_inputs(
                                &Project::load(self.root())?,
                                &tests_run,
                                None,
                            )?;
                            let candidate_tests = serde_json::json!({"files":[{"path":file.path,"content":file.content}]});
                            let errors = code_loop::verify(
                                &project,
                                &task,
                                &proposed,
                                true,
                                &candidate_tests,
                                &CancellationToken::new(),
                                &mut |stream, line| {
                                    self.emit(Event::CommandOutput {
                                        stream,
                                        line: line.into(),
                                    })
                                },
                            );
                            if !errors.is_empty() {
                                ledger.notes.push(format!(
                                    "Counterexample {name} rejected by red-first: {}",
                                    review::digest_text(&errors)
                                ));
                                continue;
                            }
                            state.test_names.push(name);
                            state.counterexamples += 1;
                            added += 1;
                            let at = now_rfc3339();
                            let tests_ledger=Ledger{ source_authority: None, publication_inputs: Default::default(), written_outputs: Default::default(), removed_outputs: Default::default(),
                                run_id:tests_run,artifact:code_key(&task.id,true),kind:"code_change".into(),author_role:"reviewer".into(),scope:format!("code:{}:tests",task.id),metadata_inputs:tests_metadata,plan_ids:None,
                                started_at:at.clone(),max_attempts:1,attempts:vec![review::AttemptRecord{n:1,role:"reviewer".into(),call_id:finding.call_id.clone(),artifact_hash:review::artifact_hash(&candidate_tests),summary:"Independently audited counterexample passed red-first and joined the frozen tests".into(),failing_checks:0,signature:None,passed:true,digest:Vec::new(),lenses:Vec::new(),findings:Vec::new(),question_assessments:Vec::new(),feature_critics:Vec::new(),meaning_assessments:Vec::new()}],status:ReviewStatus::Accepted,stop:None,notes:vec![format!("Independent auditor run {audit}; exact original tests preserved and counterexample appended")],finished_at:Some(at),frozen_hashes:Default::default(),frozen_inputs:Some(tests_inputs),frozen_outputs:Default::default(),
                            };
                            self.accept_code_tests(&mut state, candidate_tests, tests_ledger)?;
                        }
                        ledger = self.record(&ledger, value.as_ref(), None)?;
                        if let Some(candidate) = candidate {
                            repair_first = vec![code_loop::issue(
                                "code.counterexample_audit",
                                &task.id,
                                if added > 0 {
                                    "An independently audited counterexample now belongs to the frozen tests. Fix the implementation without editing tests."
                                } else {
                                    "The proposed counterexamples were not accepted by audit/red-first. Preserve the current implementation unless a verified defect requires a change, and submit it for fresh review."
                                },
                            )];
                            resume = Some((ledger, candidate));
                            continue;
                        }
                    }
                    if ledger.stop == Some(review::StopReason::TestDispute) {
                        let dispute: Dispute = serde_json::from_value(
                            value
                                .as_ref()
                                .and_then(|v| v.get("dispute"))
                                .cloned()
                                .unwrap_or(Value::Null),
                        )
                        .map_err(|e| refused(e.to_string()))?;
                        let audit_result = self
                            .audit_dispute(
                                &project,
                                &task,
                                &state,
                                &dispute,
                                &code_loop::frozen_text(&project, &state),
                                None,
                            )
                            .await?;
                        let (upheld, audit) = match audit_result {
                            AuditResult::Ruled(upheld, run) => (upheld, run),
                            AuditResult::Escalated(outcome) => return Ok(outcome),
                        };
                        ledger.notes.push(format!(
                            "Independent audit {audit}: {}",
                            if upheld { "upheld" } else { "rejected" }
                        ));
                        if upheld {
                            state.upheld_disputes += 1;
                            if state.upheld_disputes >= 2 {
                                state.phase = "needs_human".into();
                                self.save_code_state(&state)?;
                                self.record(&ledger, value.as_ref(), None)?;
                                return Ok(Outcome::Escalated {
                                    run_id: ledger.run_id,
                                    artifact: ledger.artifact,
                                });
                            }
                            let note = serde_json::to_string(&dispute).unwrap_or_default();
                            if let Some(outcome) = self
                                .write_tests(&project, &task, &mut state, Some(&note))
                                .await?
                            {
                                return Ok(outcome);
                            }
                        }
                        repair_first = vec![code_loop::issue(
                            "code.dispute_ruling",
                            &dispute.test_name,
                            if upheld {
                                "The auditor upheld the dispute; the independent test writer rewrote the tests and red-first passed. Implement against the new frozen tests."
                            } else {
                                "The independent auditor rejected the dispute. Preserve the frozen tests and fix the implementation."
                            },
                        )];
                        if let Some(candidate) = candidate {
                            resume = Some((ledger, candidate));
                            continue;
                        }
                    }
                    state.phase = "needs_human".into();
                    state.elapsed_ms = state.elapsed_ms.saturating_add(
                        u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                    );
                    self.save_code_state(&state)?;
                    return Ok(Outcome::Escalated {
                        run_id: ledger.run_id,
                        artifact: ledger.artifact,
                    });
                }
            }
        }
    }
}
