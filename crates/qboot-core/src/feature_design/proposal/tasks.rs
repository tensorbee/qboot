//! Model-generated task boundaries remain a private reviewed proposal. This
//! does not promote an LLD, allocate task IDs, approve a plan or execute code.
use super::*;
use crate::planning::artifacts::TaskCards;
mod model_inputs;
mod retained;
pub use retained::{
    ApplicabilityPopulation, AssuranceClassificationProposal, GuardApplicabilityInputs,
    GuardApplicabilityProposal, GuardFocusInputs, RetainedClassifications,
    RetainedGuardApplicability, RetainedSkillApplicability, SkillApplicabilityInputs,
    SkillApplicabilityProposal, SurfaceAssuranceInputs,
};
pub use retained::{AssuranceInputs, AssuranceProposal, RetainedAssurance, RetainedTasks};

const GUIDANCE: &str = "\nUse all approved sources and the retained design, a reviewed draft without approval. Assign every approved-story/design test exactly once with its name and covers unchanged. Include each AC ID in behaviour[].traces; prose mentions and test covers alone do not establish behaviour coverage. One observable behaviour per task; at most 150 changed lines or the lower project limit. Depend only on earlier temporary task keys; inherited TASK IDs prove no completion. Declare implementation and test destinations, prefixing absent outputs with new:<path>. Only observed existing paths are context; use literal source-bound edit_scope spans if the whole file exceeds the budget. Never invent sources, hashes, context, signatures or guard passes. Skill selection, security/workflow duties and guard classification need the separate assurance gate. Raise unresolved behaviour/policy decisions as fully framed reviewer questions. Use complete plain-English sentences, preserving meaning and citations.";

const REVIEW_GUIDANCE: &str = "\nUse all original inputs; approved sources govern, draft/review/observation is not approval. One behaviour, at most 150 changed lines or the lower limit, every AC in behaviour, exact tests/covers once, code/test paths and earlier temporary dependencies. Existing writes need observed context/literal edit bounds; new: outputs are not inputs. No invented facts/hashes/signatures/guard passes, new policy or approval/execution. Frame unresolved decisions fully.";

const REPAIR_GUIDANCE: &str = "\nFix reported plan defects only. Read all original inputs, candidate, failures and history; do not repeat failed changes. Preserve passing behaviour, exact contracts and every test name/covers. One behaviour per task; at most 150 changed lines or the lower project limit. Keep code and test destinations. Absent outputs need new:<path>; existing context must be observed. Use earlier temporary dependencies only. Never invent sources, hashes, context or signatures, decide new policy, or claim execution/approval. Flag unsettled decisions for the reviewer. Assurance remains a separate gate. Return the whole plan in complete plain English, preserving meaning and citations.";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureTaskProposal {
    pub version: u32,
    pub story: String,
    pub design_run_id: String,
    pub design_path: String,
    pub design_hash: String,
    pub inputs: Value,
    pub model_inputs: Value,
    pub candidate: Option<Value>,
    pub ledger: Ledger,
    pub blockers: Vec<String>,
}

fn task_path(story: &str, run: &str) -> Result<String, CoreError> {
    // Share the exact story/run identity grammar, but never the design namespace.
    path(story, run)?;
    Ok(format!(".qboot/features/{story}/task-proposals/{run}.json"))
}
fn render_tasks(value: &Value) -> Vec<RenderedDoc> {
    vec![RenderedDoc {
        name: "feature task proposal".into(),
        head: "# Proposed microtasks; not an approved plan".into(),
        sections: array(value, "tasks").iter().map(Value::to_string).collect(),
    }]
}
fn mandatory(prompt: &mut Prompt) {
    for slot in &mut prompt.slots {
        slot.priority = 1;
        slot.truncate = None;
    }
}
impl RetainedDraft<'_, '_, '_> {
    fn task_inputs(&self) -> Result<Value, CoreError> {
        self.require_current()?;
        let candidate = self
            .proposal
            .candidate
            .as_ref()
            .ok_or_else(|| fail("the retained LLD has no candidate"))?;
        if !array(candidate, "questions").is_empty()
            || !array(candidate, "upstream_changes").is_empty()
            || !self.packet.owner().doc.open_questions.trim().is_empty()
            || array(self.packet.body(), "canonical_questions")
                .iter()
                .any(|q| q["status"] == "open")
        {
            return Err(fail(
                "resolve feature questions and approve upstream changes before generating tasks",
            ));
        }
        Ok(serde_json::json!({
            "protocol":"qboot-feature-task-inputs-v1",
            "design_source":{"path":self.path(),"sha256":self.hash()},
            "design":candidate,
            "sources":self.packet.body(),
            "limits":{"changed_lines":self.line_limit(),"task_input_tokens":6000},
            "authority":"Reviewed draft input only. No approved feature plan, skill selection, guard classification or permission to execute is established. Prior critic verdicts are deliberately excluded."
        }))
    }
    /// Complete normative inputs with duplicate engine indexes omitted, never text.
    pub fn task_model_inputs(&self) -> Result<Value, CoreError> {
        let result = model_inputs::project(&self.task_inputs()?, &self.packet.owner().id)?;
        self.require_current()?;
        Ok(result)
    }

    fn line_limit(&self) -> u32 {
        self.packet
            .owner()
            .project
            .config_u32("planning", "max_task_lines", 150)
            .min(150)
    }
    fn task_sources(&self) -> Result<(Prompt, Params, ReviewSlots), CoreError> {
        let project = self.packet.owner().project;
        let params = Params {
            values: vec![
                ("layer", format!("feature-tasks:{}", self.packet.owner().id)),
                ("story_id", self.packet.owner().id.clone()),
                ("max_task_lines", self.line_limit().to_string()),
            ],
        }
        .with_project(project);
        let mut author = Prompt::load(&project.root, "feature-task-planner")?;
        if author.role != "feature-task-planner" || author.schema.as_deref() != Some("task_cards") {
            return Err(fail(
                "feature task planning must retain the feature-task-planner role and task_cards schema",
            ));
        }
        author.require_review_inputs();
        mandatory(&mut author);
        author.system.push_str(GUIDANCE);
        let slots = ReviewSlots {
            inputs: serde_json::to_string(&self.task_model_inputs()?)
                .map_err(|e| fail(e.to_string()))?,
            ..Default::default()
        };
        Ok((author, params, slots))
    }

    /// Deterministic preflight only. Complete per-call budgets, blind semantic
    /// review, assurance classification and explicit plan approval remain required.
    pub fn check_tasks(&self, value: &Value) -> Vec<SemanticIssue> {
        let mut issues = planning::artifacts::schema("task_cards", value);
        if !issues.is_empty() {
            return issues;
        }
        let Ok(cards) = serde_json::from_value::<TaskCards>(value.clone()) else {
            return vec![issue("/tasks", "Task cards cannot be decoded.")];
        };
        let owner = self.packet.owner();
        let project = owner.project;
        let frozen = match crate::code_loop::frozen(project, None) {
            Ok(files) => files
                .keys()
                .map(|p| p.to_lowercase())
                .collect::<BTreeSet<_>>(),
            Err(message) => {
                issues.push(issue("/tasks", message));
                return issues;
            }
        };
        let mut planned = BTreeMap::<String, Vec<String>>::new();
        for test in &owner.doc.tests {
            planned.insert(test.name.clone(), test.covers.clone());
        }
        for row in self
            .proposal
            .candidate
            .as_ref()
            .map(|v| array(v, "test_intentions"))
            .unwrap_or_default()
        {
            let name = text(row, "name");
            let covers: Vec<_> = array(row, "covers")
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
            if planned.get(name).is_some_and(|old| old != &covers) {
                issues.push(issue("/tasks",format!("Design and approved story disagree about test {name}; resolve the design first.")));
            }
            planned.insert(name.into(), covers);
        }
        let active = self.packet.review_ids();
        let acs: BTreeSet<_> = owner.doc.acceptance.iter().map(|a| a.id.as_str()).collect();
        let mut covered = BTreeSet::new();
        let mut assigned = BTreeMap::<String, usize>::new();
        let mut earlier = BTreeSet::new();
        for (n, task) in cards.tasks.iter().enumerate() {
            let at = format!("/tasks/{n}");
            if !earlier.insert(task.key.clone()) {
                issues.push(issue(&at, "Task keys must be unique."));
            }
            // Remove this key while checking dependencies, so self-edges refuse too.
            let dependency_keys: BTreeSet<_> =
                cards.tasks[..n].iter().map(|t| t.key.as_str()).collect();
            if task
                .depends_on
                .iter()
                .any(|d| !dependency_keys.contains(d.as_str()))
                || task.depends_on.iter().collect::<BTreeSet<_>>().len() != task.depends_on.len()
            {
                issues.push(issue(
                    &at,
                    "Dependencies must name distinct earlier temporary tasks in this proposal.",
                ));
            }
            if task.story != owner.id || task.est_lines > self.line_limit() {
                issues.push(issue(
                    &at,
                    format!(
                        "Use this story and at most {} changed lines; split oversized tasks.",
                        self.line_limit()
                    ),
                ));
            }
            for step in &task.behaviour {
                for trace in &step.traces {
                    if !active.contains(trace) {
                        issues.push(issue(
                            &at,
                            format!("Unknown or out-of-scope behaviour trace {trace}."),
                        ));
                    }
                    if acs.contains(trace.as_str()) {
                        covered.insert(trace.as_str());
                    }
                }
            }
            for test in &task.tests {
                if planned.get(&test.name) != Some(&test.covers) {
                    issues.push(issue(
                        &at,
                        format!(
                            "Test {} must retain its approved/design name and covers array.",
                            test.name
                        ),
                    ));
                }
                *assigned.entry(test.name.clone()).or_default() += 1;
            }
            let mut targets = BTreeSet::new();
            for file in &task.files {
                let p = file.strip_prefix("new:").unwrap_or(file);
                if confined::validate_relative_path(p).is_err()
                    || crate::code_loop::protected_output(p)
                    || frozen.contains(&p.to_lowercase())
                    || !targets.insert(p.to_lowercase())
                {
                    issues.push(issue(&at,"Write targets must be distinct ordinary implementation paths; frozen tests and project artifacts are protected."));
                }
                if !file.starts_with("new:") && !task.context_files.iter().any(|c| c == p) {
                    issues.push(issue(
                        &at,
                        format!("Existing target {p} must be an explicit context input."),
                    ));
                }
            }
            if !task
                .files
                .iter()
                .any(|p| crate::code_loop::test_file(p.strip_prefix("new:").unwrap_or(p)))
                || !task
                    .files
                    .iter()
                    .any(|p| !crate::code_loop::test_file(p.strip_prefix("new:").unwrap_or(p)))
            {
                issues.push(issue(
                    &at,
                    "A code microtask needs both implementation and executable test destinations.",
                ));
            }
            for message in planning::gates::proposed_targets(project, &task.files) {
                issues.push(issue(&at, message));
            }
            let doc = planning::artifacts::candidate_task(task);
            if let Err(message) = crate::code_loop::exact::validate_scope(project, &doc) {
                issues.push(issue(&at, message));
            }
            let mut budget_text = doc.text.clone();
            let mut contexts = BTreeSet::new();
            for p in &task.context_files {
                if !contexts.insert(p.to_lowercase()) {
                    issues.push(issue(&at, "Context paths must be unique."));
                    continue;
                }
                let visible = self.packet.citation_source(p).is_some();
                if !visible {
                    issues.push(issue(
                        &at,
                        format!("Context {p} was not inspected in the original source packet."),
                    ));
                    continue;
                }
                match crate::code_loop::exact::context(project, &doc, p) {
                    Ok(Some(excerpts)) => budget_text.push_str(&excerpts),
                    Ok(None) => {
                        if let Some((source, _)) = self.packet.citation_source(p) {
                            budget_text.push_str(source);
                        }
                    }
                    Err(message) => issues.push(issue(&at, message)),
                }
            }
            let tokens = qboot_model::tokens::estimate(&budget_text).tokens;
            if tokens > 6000 {
                issues.push(issue(&at,format!("The complete card and selected context already need {tokens} input tokens; split the task before role/schema overhead.")));
            }
        }
        for ac in acs.difference(&covered) {
            issues.push(issue(
                "/tasks",
                format!("Preserve explicit behaviour coverage for {ac}."),
            ));
        }
        for name in planned.keys() {
            if assigned.get(name) != Some(&1) {
                issues.push(issue(
                    "/tasks",
                    format!("Assign {name} to exactly one task."),
                ));
            }
        }
        issues
    }

    pub fn task_review_spec<'a>(
        &'a self,
        client: &Client,
        run: String,
    ) -> Result<Spec<'a>, CoreError> {
        let (author, params, slots) = self.task_sources()?;
        let project = self.packet.owner().project;
        let artifact = task_path(&self.packet.owner().id, &run)?;
        let budget = client.config().prompt_budget(author.max_tokens);
        let asm = context::assemble(project, &author, &params, Some(&slots), budget)?;
        let mut metadata = self.packet.metadata_inputs().clone();
        context::merge_inputs(&mut metadata, asm.metadata_inputs)?;
        let selected = confined::inspect(&project.root, self.path(), LIMIT)?
            .ok_or_else(|| fail("the selected design disappeared"))?;
        context::merge_inputs(
            &mut metadata,
            BTreeMap::from([(self.path().into(), publication::metadata_token(&selected))]),
        )?;
        let (inputs, versions) =
            context::inputs_observed_with(project, &author, &params, Some(&slots))?;
        context::merge_inputs(&mut metadata, versions)?;
        let mut repairer = Prompt::load(&project.root, "feature-task-repairer")?;
        if repairer.role != "feature-task-repairer"
            || repairer.schema.as_deref() != Some("task_cards")
        {
            return Err(fail(
                "feature task repair must retain its role and task_cards schema",
            ));
        }
        repairer.require_review_inputs();
        repairer.require_repair_context();
        mandatory(&mut repairer);
        repairer.system.push_str(REPAIR_GUIDANCE);
        let mut reviewer = Prompt::load(&project.root, "feature-task-reviewer")?;
        if reviewer.role != "feature-task-reviewer"
            || reviewer.schema.as_deref() != Some("feature_task_findings")
        {
            return Err(fail(
                "feature task review must retain its role and findings schema",
            ));
        }
        reviewer.require_review_inputs();
        reviewer.require_review_artifact();
        mandatory(&mut reviewer);
        reviewer.system.push_str(REVIEW_GUIDANCE);
        for prompt in [&repairer, &reviewer] {
            context::merge_inputs(
                &mut metadata,
                context::declared_inputs(project, prompt, &params)?,
            )?;
        }
        self.require_current()?;
        publication::require_metadata(&project.root, &metadata)?;
        Ok(Spec {
            project,
            frozen_inputs: Some(self.packet.owner().inputs.clone()),
            metadata_inputs: metadata,
            run_id: run,
            kind: "feature_tasks",
            kind_text: "feature microtask proposal",
            artifact,
            author_role: author.role.clone(),
            scope: format!("feature-tasks:{}", self.packet.owner().id),
            project_name: project.name.clone(),
            max_attempts: project.config_u32("review", "max_attempts", 4).clamp(2, 6),
            author: ChatRequest {
                role: author.role,
                system: asm.system,
                user: asm.user,
                schema: Some("task_cards".into()),
                temperature: author.temperature,
                max_tokens: author.max_tokens,
            },
            budget,
            repair_budget: client.config().prompt_budget(repairer.max_tokens),
            input_limit: Some(6000),
            repair_temperature: repairer.temperature,
            repairer,
            inputs,
            author_admission: None,
            precheck: Box::new(move |v| self.check_tasks(v)),
            verify: Box::new(|_| vec![]),
            critique: Some(Critique {
                literal_artifact: None,
                meaning: None,
                question_projector: None,
                literal_inputs: Some(self.task_model_inputs()?),
                question_reviewer: None,
                question_review: false,
                lenses: LENSES.iter().map(|s| (*s).into()).collect(),
                temperature: reviewer.temperature,
                budget: client.config().prompt_budget(reviewer.max_tokens),
                reviewer,
                artifact_kind: "feature microtasks with original design and source inputs".into(),
                evidence_kinds: review::LITERAL_EVIDENCE,
                render: Box::new(render_tasks),
                active_ids: self.packet.review_ids(),
                in_scope: None,
            }),
            resume: None,
            resume_by_user: false,
            repair_first: vec![],
            code_evidence: None,
        })
    }

    fn validate_task_review(
        &self,
        candidate: &Option<Value>,
        ledger: &Ledger,
        reviewed: bool,
    ) -> Result<(), CoreError> {
        self.require_current()?;
        let owner = self.packet.owner();
        let project = owner.project;
        if ledger.kind != "feature_tasks"
            || ledger.author_role != "feature-task-planner"
            || ledger.attempts.iter().enumerate().any(|(index, attempt)| {
                attempt.role
                    != if index == 0 {
                        "feature-task-planner"
                    } else {
                        "feature-task-repairer"
                    }
            })
            || ledger.scope != format!("feature-tasks:{}", owner.id)
            || ledger.artifact != task_path(&owner.id, &ledger.run_id)?
            || ledger.frozen_inputs.as_ref() != Some(&owner.inputs)
            || (reviewed
                && (ledger.status != ReviewStatus::Accepted
                    || ledger.stop.is_some()
                    || ledger.finished_at.is_none()))
            || (!reviewed && ledger.status != ReviewStatus::NeedsHuman)
        {
            return Err(fail("task review identity, witnesses or result differ"));
        }
        let (author, params, slots) = self.task_sources()?;
        let (inputs, versions) =
            context::inputs_observed_with(project, &author, &params, Some(&slots))?;
        let mut expected = self.packet.metadata_inputs().clone();
        context::merge_inputs(&mut expected, versions)?;
        let selected = confined::inspect(&project.root, self.path(), LIMIT)?
            .ok_or_else(|| fail("the retained LLD disappeared"))?;
        expected.insert(self.path().into(), publication::metadata_token(&selected));
        context::require_inputs(project, &ledger.metadata_inputs, &expected)?;
        crate::execution::require_current(ledger, &project.root)?;
        if reviewed {
            let value = candidate
                .as_ref()
                .ok_or_else(|| fail("accepted task review has no candidate"))?;
            let last = ledger
                .attempts
                .last()
                .ok_or_else(|| fail("accepted task review has no attempt"))?;
            if !self.check_tasks(value).is_empty()
                || !last.passed
                || last.failing_checks != 0
                || last.artifact_hash != review::artifact_hash(value)
                || last.lenses != LENSES
                || last.feature_critics.len() != LENSES.len()
                || !last.question_assessments.is_empty()
                || review::awaiting_operator_decision(ledger)
            {
                return Err(fail("accepted task draft lacks complete checks and review"));
            }
            let mut context = review::contextual_evidence(
                &render_tasks(value),
                &inputs,
                &self.packet.review_ids(),
                None,
                &ledger.scope,
            );
            review::augment_literal_evidence(
                &mut context,
                value,
                Some(&self.task_model_inputs()?),
                None,
            );
            let mut calls = BTreeSet::from([last.call_id.as_str()]);
            for (record, lens) in last.feature_critics.iter().zip(LENSES) {
                if !calls.insert(&record.call_id) {
                    return Err(fail("task critics must have distinct call identities"));
                }
                record.require_task_passing(lens, value, &context)?;
            }
        }
        Ok(())
    }

    pub(crate) fn save_tasks(&self, end: End) -> Result<(String, String, bool), CoreError> {
        self.require_current()?;
        let (candidate, ledger, reviewed) = match end {
            End::Accepted { value, ledger } => (Some(value), ledger, true),
            End::Escalated { value, ledger } => (value, ledger, false),
        };
        self.validate_task_review(&candidate, &ledger, reviewed)?;
        let owner = self.packet.owner();
        let project = owner.project;
        let blockers = task_blockers(reviewed);
        let proposal = FeatureTaskProposal {
            version: 2,
            story: owner.id.clone(),
            design_run_id: self.proposal.ledger.run_id.clone(),
            design_path: self.path().into(),
            design_hash: self.hash().into(),
            inputs: self.task_inputs()?,
            model_inputs: self.task_model_inputs()?,
            candidate,
            ledger,
            blockers,
        };
        let bytes = serde_json::to_vec_pretty(&proposal).map_err(|e| fail(e.to_string()))?;
        if bytes.len() > LIMIT {
            return Err(fail("feature task proposal exceeds its storage budget"));
        }
        self.require_current()?;
        crate::execution::require_current(&proposal.ledger, &project.root)?;
        let hash = crate::hash::sha256_hex(&bytes);
        confined::write_new(
            &project.root,
            &proposal.ledger.artifact,
            &bytes,
            0o600,
            None,
        )?;
        Ok((proposal.ledger.artifact, hash, reviewed))
    }
}

fn task_blockers(reviewed: bool) -> Vec<String> {
    let mut blockers=vec!["Draft only: approve the exact feature plan and establish applicable skills, guard duties and execution before implementation.".into()];
    if !reviewed {
        blockers.push("The bounded task review needs attention.".into());
    }
    blockers
}
