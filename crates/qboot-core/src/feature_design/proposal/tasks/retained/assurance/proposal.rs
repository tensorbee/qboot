//! Private assurance proposals. Review is not applicability, executable proof,
//! registry promotion, operator plan approval or permission to execute code.
use super::*;

mod classification;
mod retained;
pub use classification::{
    ApplicabilityPopulation, AssuranceClassificationProposal, GuardApplicabilityInputs,
    GuardApplicabilityProposal, GuardFocusInputs, RetainedClassifications,
    RetainedGuardApplicability, RetainedSkillApplicability, SkillApplicabilityInputs,
    SkillApplicabilityProposal, SurfaceAssuranceInputs,
};
pub use retained::RetainedAssurance;
const LENSES: &[&str] = &["faithfulness", "gaps", "scope", "testability", "prose"];

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssuranceProposal {
    pub version: u32,
    pub story: String,
    pub design_hash: String,
    pub task_path: String,
    pub task_hash: String,
    pub inputs: Value,
    pub model_inputs: Value,
    pub candidate: Option<Value>,
    pub ledger: Ledger,
    pub blockers: Vec<String>,
}
fn record_path(story: &str, run: &str) -> Result<String, CoreError> {
    crate::feature_design::proposal::path(story, run)?;
    Ok(format!(
        ".qboot/features/{story}/assurance-proposals/{run}.json"
    ))
}
fn render(value: &Value) -> Vec<RenderedDoc> {
    vec![RenderedDoc {
        name: "feature assurance proposal".into(),
        head: "# Proposed assurance; not approved".into(),
        sections: value
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, value)| format!("## {key}\n{value}"))
            .collect(),
    }]
}
fn compact_engine_annotations(value: &mut Value, original_hash: &str) -> Result<(), CoreError> {
    fn remove_exact(value: &mut Value, field: &str, expected: &str) -> Result<(), CoreError> {
        if value[field] != expected {
            return Err(fail("unrecognized engine annotation cannot be omitted"));
        }
        value
            .as_object_mut()
            .ok_or_else(|| fail("model input object missing"))?
            .remove(field);
        Ok(())
    }
    remove_exact(value, "original_inputs_sha256", original_hash)?;
    for field in ["task_source", "design_source"] {
        value
            .as_object_mut()
            .ok_or_else(|| fail("model input object missing"))?
            .remove(field)
            .ok_or_else(|| fail("original producer handle is missing"))?;
    }
    remove_exact(
        value,
        "scope",
        "Inputs for an assurance proposal only. Planned writes are not observed production scan subjects. Skill and guard applicability, independent meaning/fixture review, runtime proof, policy decisions and exact plan approval remain unresolved. No selection, guard pass, approval or permission to execute is established. Prior critic verdicts are deliberately excluded.",
    )?;
    remove_exact(value, "protocol", "qboot-assurance-planning-inputs-v1")?;
    value["protocol"] = "qboot-assurance-model-inputs-v3".into();
    let sources = &mut value["feature_sources"];
    remove_exact(
        sources,
        "scope",
        "Inputs for a proposed LLD. Repository text is observed, not proof of working or verified code. Uninspected paths and unclassified assurance remain unresolved. Existing task references are history, not newly generated microtasks. No design approval or execution authority is granted.",
    )?;
    remove_exact(sources, "protocol", "qboot-feature-design-inputs-v1")?;
    if sources["canonical_questions"]
        .as_array()
        .is_some_and(Vec::is_empty)
    {
        remove_exact(
            sources,
            "question_provenance",
            "Canonical rows only; not original operator submissions or typed-answer receipts.",
        )?;
    }
    let mut missing = BTreeSet::new();
    for row in sources["assurance_registries"]
        .as_array_mut()
        .ok_or_else(|| fail("registry population missing"))?
    {
        remove_exact(
            row,
            "evidence",
            "No applicability or execution result is established by reading this registry.",
        )?;
        if row["classification"] == "missing" {
            missing.insert(text(row, "path").to_owned());
        } else {
            remove_exact(row, "classification", "unclassified")?;
        }
    }
    let original_missing: BTreeSet<_> = value["missing_registries"]
        .as_array()
        .ok_or_else(|| fail("missing registry population absent"))?
        .iter()
        .map(|p| {
            p.as_str()
                .ok_or_else(|| fail("invalid missing registry path"))
        })
        .collect::<Result<_, _>>()?;
    if original_missing != missing.iter().map(String::as_str).collect() {
        return Err(fail("registry presence annotations disagree"));
    }
    value
        .as_object_mut()
        .ok_or_else(|| fail("model input object missing"))?
        .remove("missing_registries");
    for row in value["planned_surfaces"]
        .as_array_mut()
        .ok_or_else(|| fail("planned surface population missing"))?
    {
        remove_exact(row, "kind", "planned_write")?;
        remove_exact(row, "classification", "unclassified")?;
    }
    for guard in value["guards"]
        .as_array_mut()
        .ok_or_else(|| fail("guard population missing"))?
    {
        remove_exact(
            guard,
            "proof",
            "Not established. Source witnesses are observations, not reviewed fixture expectations or executed checks.",
        )?;
        guard["proof"] = "not_established".into();
    }
    Ok(())
}

impl AssuranceInputs<'_, '_, '_, '_, '_> {
    /// Remove only duplicate engine bookkeeping from the model representation.
    /// All source text and domain rows remain verbatim; full witnesses stay in
    /// the held input capability and the saved proposal's original inputs.
    pub fn model_inputs(&self) -> Result<Value, CoreError> {
        self.require_current()?;
        let mut projected = self.body().clone();
        let corpus_hash = crate::hash::sha256_hex(
            &serde_json::to_vec(self.body()).map_err(|e| fail(e.to_string()))?,
        );
        let sources = projected["feature_sources"]
            .as_object_mut()
            .ok_or_else(|| fail("assurance feature sources are missing"))?;
        let index = sources
            .get("sources")
            .and_then(Value::as_array)
            .ok_or_else(|| fail("the original feature source index is missing"))?
            .clone();
        let approvals = sources
            .get("approved_versions")
            .and_then(Value::as_object)
            .ok_or_else(|| fail("the original approval witnesses are missing"))?;
        if approvals.values().any(|v| !v.is_string()) {
            return Err(fail("approval bookkeeping contains an unclassified value"));
        }
        sources.remove("approved_versions");
        sources.remove("sources");
        for field in [
            "approved_documents",
            "repository_sources",
            "manifest_declarations",
            "guidance",
            "assurance_registries",
        ] {
            let rows = sources
                .get_mut(field)
                .and_then(Value::as_array_mut)
                .ok_or_else(|| fail("a complete feature source population is missing"))?;
            for row in rows {
                let Some(text) = row["text"].as_str() else {
                    continue;
                };
                let hash = crate::hash::sha256_hex(text.as_bytes());
                let path = row["path"]
                    .as_str()
                    .ok_or_else(|| fail("a visible source has no path"))?;
                if !index
                    .iter()
                    .any(|entry| entry["path"] == path && entry["sha256"] == hash)
                {
                    return Err(fail("visible source and original version index differ"));
                }
                row["sha256"] = hash.into();
                row["basis"] = if field == "approved_documents" {
                    "approved"
                } else {
                    "observed"
                }
                .into();
            }
        }
        let story_path = planning::story_path(&self.tasks.design.packet.owner().id);
        let story = sources
            .get("approved_story")
            .and_then(Value::as_str)
            .ok_or_else(|| fail("the complete approved story is missing"))?;
        let hash = crate::hash::sha256_hex(story.as_bytes());
        if !index
            .iter()
            .any(|entry| entry["path"] == story_path && entry["sha256"] == hash)
        {
            return Err(fail("approved story and original version index differ"));
        }
        sources.insert(
            "approved_story_source".into(),
            serde_json::json!({"path":story_path,"sha256":hash,"basis":"approved"}),
        );
        projected["original_inputs_sha256"] = corpus_hash.into();
        self.require_current()?;
        Ok(projected)
    }
    fn source(&self, path: &str) -> Option<(&str, &'static str)> {
        if let Some(source) = self.tasks.design.packet.citation_source(path) {
            return Some(source);
        }
        if let Some(skill) = self
            .observation
            .skills()
            .iter()
            .find(|s| s.definition.path == path)
        {
            return Some((&skill.text, "observed"));
        }
        self.tasks.design.packet.body()["assurance_registries"]
            .as_array()?
            .iter()
            .find(|r| r["path"] == path)?["text"]
            .as_str()
            .map(|text| (text, "observed"))
    }
    fn citations(&self, rows: &[Value], at: &str, issues: &mut Vec<SemanticIssue>) {
        for (n, row) in rows.iter().enumerate() {
            if !self
                .source(text(row, "path"))
                .is_some_and(|(source, basis)| {
                    let quote = text(row, "quote");
                    !quote.trim().is_empty()
                        && source.contains(quote)
                        && text(row, "sha256") == crate::hash::sha256_hex(source.as_bytes())
                        && text(row, "basis") == basis
                })
            {
                issues.push(issue(format!("{at}/{n}"), "Cite an exact visible source hash, literal excerpt and approved/observed basis."));
            }
        }
    }
    fn active_requirements(&self) -> BTreeSet<String> {
        array(self.tasks.design.packet.body(), "requirements")
            .iter()
            .map(|r| text(r, "id").to_string())
            .collect()
    }
    fn traces(
        &self,
        row: &Value,
        at: &str,
        active: &BTreeSet<String>,
        issues: &mut Vec<SemanticIssue>,
    ) {
        if array(row, "traces")
            .iter()
            .any(|id| id.as_str().is_none_or(|id| !active.contains(id)))
        {
            issues.push(issue(
                at,
                "Use only active requirements supplied in these exact feature inputs.",
            ));
        }
    }
    /// Mechanical completeness and literal binding only. Semantic meaning and
    /// applicability still require the independent proposal/guard reviews.
    pub fn check_assurance(&self, value: &Value) -> Vec<SemanticIssue> {
        let mut issues = planning::artifacts::schema("feature_assurance", value);
        if !issues.is_empty() {
            return issues;
        }
        let owner = self.tasks.design.packet.owner();
        if text(value, "story_id") != owner.id {
            issues.push(issue("/story_id", "Use the exact retained story."));
        }
        let expected: BTreeSet<_> = array(self.body(), "planned_surfaces")
            .iter()
            .map(|r| (text(r, "task_key"), text(r, "path")))
            .collect();
        let mut seen = BTreeSet::new();
        let active = self.active_requirements();
        let question_count = array(value, "questions").len();
        for (n, row) in array(value, "surfaces").iter().enumerate() {
            let at = format!("/surfaces/{n}");
            let key = (text(row, "task_key"), text(row, "path"));
            if !expected.contains(&key) || !seen.insert(key) {
                issues.push(issue(&at, "Include each exact retained task/path surface once; do not invent or duplicate a target."));
            }
            self.traces(row, &at, &active, &mut issues);
            self.citations(
                array(row, "citations"),
                &format!("{at}/citations"),
                &mut issues,
            );
            let domains = array(row, "domains");
            let unknown = domains.iter().any(|d| d == "unknown");
            if unknown && (domains.len() != 1 || array(row, "question_refs").is_empty()) {
                issues.push(issue(
                    &at,
                    "Unknown must stand alone and identify a complete operator question.",
                ));
            }
            let mut refs = BTreeSet::new();
            for r in array(row, "question_refs") {
                if r.as_u64()
                    .and_then(|v| usize::try_from(v).ok())
                    .is_none_or(|v| v >= question_count || !refs.insert(v))
                {
                    issues.push(issue(
                        &at,
                        "Question references must be distinct existing question indexes.",
                    ));
                }
            }
            let required: BTreeSet<_> = domains
                .iter()
                .filter_map(Value::as_str)
                .filter(|d| matches!(*d, "security" | "workflow"))
                .collect();
            if !required.is_empty() && array(row, "guard_duties").is_empty() {
                issues.push(issue(
                    &at,
                    "Security and workflow surfaces require concrete guard duties.",
                ));
            }
            let mut covered = BTreeSet::new();
            let mut proposed = false;
            for (i, duty) in array(row, "guard_duties").iter().enumerate() {
                let where_ = format!("{at}/guard_duties/{i}");
                self.traces(duty, &where_, &active, &mut issues);
                self.citations(
                    array(duty, "citations"),
                    &format!("{where_}/citations"),
                    &mut issues,
                );
                if duty["guard_id"].is_null() {
                    proposed = true;
                    if !array(value, "new_assurance")
                        .iter()
                        .any(|g| g["kind"] == "guard")
                    {
                        issues.push(issue(
                            &where_,
                            "Propose the missing guard; a null guard ID is not coverage.",
                        ));
                    }
                } else if let Some(guard) = self
                    .observation
                    .guards()
                    .iter()
                    .find(|g| g.definition.id == text(duty, "guard_id"))
                {
                    if array(duty, "traces").iter().any(|r| {
                        r.as_str()
                            .is_none_or(|r| !guard.definition.traces.iter().any(|id| id == r))
                    }) {
                        issues.push(issue(&where_,"The selected guard declaration does not trace every claimed requirement."));
                    }
                    for domain in &guard.definition.domains {
                        use crate::assurance::GuardDomain;
                        covered.insert(match domain {
                            GuardDomain::Security => "security",
                            GuardDomain::Workflow => "workflow",
                            GuardDomain::Quality => "quality",
                        });
                    }
                } else {
                    issues.push(issue(
                        &where_,
                        "Select only an observed guard or explicitly propose a missing guard.",
                    ));
                }
            }
            if !proposed && !required.is_subset(&covered) {
                issues.push(issue(&at,"The selected declarations do not cover every security/workflow domain; unresolved duties cannot be treated as passes."));
            }
            let mut clauses = BTreeSet::new();
            for (i, selection) in array(row, "skills").iter().enumerate() {
                let valid = self
                    .observation
                    .skills()
                    .iter()
                    .find(|s| s.definition.id == text(selection, "id"))
                    .is_some_and(|s| {
                        s.definition.sha256 == text(selection, "sha256")
                            && !text(selection, "clause").trim().is_empty()
                            && s.text.contains(text(selection, "clause"))
                    });
                if !valid || !clauses.insert((text(selection, "id"), text(selection, "clause"))) {
                    issues.push(issue(format!("{at}/skills/{i}"),"Select a distinct literal clause and exact hash from an observed skill; do not invent guidance or its version."));
                }
            }
        }
        if seen != expected {
            issues.push(issue("/surfaces","Every planned write surface needs a classification; missing rows remain unresolved."));
        }
        let mut updates = BTreeSet::new();
        for (n, row) in array(value, "new_assurance").iter().enumerate() {
            let at = format!("/new_assurance/{n}");
            if !updates.insert((text(row, "kind"), text(row, "id"))) {
                issues.push(issue(
                    &at,
                    "Proposed assurance identities must be unique within their registry.",
                ));
            }
            self.traces(row, &at, &active, &mut issues);
            self.citations(
                array(row, "citations"),
                &format!("{at}/citations"),
                &mut issues,
            );
        }
        for (n, row) in array(value, "policy_changes").iter().enumerate() {
            let at = format!("/policy_changes/{n}");
            let p = text(row, "path");
            if confined::validate_relative_path(p).is_err()
                || !(matches!(
                    p,
                    "docs/vision.md" | "docs/architecture.md" | "docs/glossary.md"
                ) || p.starts_with("docs/contracts/")
                    || p.starts_with("docs/adr/"))
            {
                issues.push(issue(&at,"Propose policy changes only to canonical design documents; do not write them here."));
            }
            if row["question_ref"]
                .as_u64()
                .and_then(|v| usize::try_from(v).ok())
                .is_none_or(|v| v >= question_count)
            {
                issues.push(issue(
                    &at,
                    "A policy change needs its exact complete operator question.",
                ));
            }
            self.citations(
                array(row, "citations"),
                &format!("{at}/citations"),
                &mut issues,
            );
        }
        issues.extend(crate::operator_question::check_array(value, "questions"));
        issues
    }

    fn metadata(&self) -> Result<BTreeMap<String, String>, CoreError> {
        self.require_current()?;
        let mut versions = self.tasks.design.packet.metadata_inputs().clone();
        context::merge_inputs(
            &mut versions,
            self.tasks.proposal.ledger.metadata_inputs.clone(),
        )?;
        context::merge_inputs(&mut versions, self.observation.versions().clone())?;
        let root = &self.tasks.design.packet.owner().project.root;
        for (path, hash) in [
            (self.tasks.path(), self.tasks.hash()),
            (self.tasks.design.path(), self.tasks.design.hash()),
        ] {
            let file = confined::inspect(root, path, LIMIT)?
                .ok_or_else(|| fail("a retained assurance input disappeared"))?;
            if crate::hash::sha256_hex(&file.bytes) != hash {
                return Err(fail("a retained assurance input changed"));
            }
            context::merge_inputs(
                &mut versions,
                BTreeMap::from([(path.into(), publication::metadata_token(&file))]),
            )?;
        }
        self.require_current()?;
        Ok(versions)
    }
    fn sources(&self) -> Result<(Prompt, Params, ReviewSlots), CoreError> {
        self.require_current()?;
        let owner = self.tasks.design.packet.owner();
        let params = Params {
            values: vec![
                ("layer", format!("feature-assurance:{}", owner.id)),
                ("story_id", owner.id.clone()),
            ],
        }
        .with_project(owner.project);
        let mut author = Prompt::load(&owner.project.root, "assurance-planner")?;
        if author.role != "assurance-planner"
            || author.schema.as_deref() != Some("feature_assurance")
        {
            return Err(fail(
                "assurance planning must retain its role and feature_assurance schema",
            ));
        }
        author.require_review_inputs();
        mandatory(&mut author);
        let slots = ReviewSlots {
            inputs: serde_json::to_string(&self.model_inputs()?)
                .map_err(|e| fail(e.to_string()))?,
            ..Default::default()
        };
        Ok((author, params, slots))
    }
    pub fn assurance_review_spec<'a>(
        &'a self,
        client: &Client,
        run: String,
    ) -> Result<Spec<'a>, CoreError> {
        let owner = self.tasks.design.packet.owner();
        let project = owner.project;
        let (author, params, slots) = self.sources()?;
        let budget = client.config().prompt_budget(author.max_tokens);
        let assembled = context::assemble(project, &author, &params, Some(&slots), budget)?;
        let mut metadata = self.metadata()?;
        context::merge_inputs(&mut metadata, assembled.metadata_inputs)?;
        let (inputs, versions) =
            context::inputs_observed_with(project, &author, &params, Some(&slots))?;
        context::merge_inputs(&mut metadata, versions)?;
        let mut repairer = Prompt::load(&project.root, "assurance-repairer")?;
        if repairer.role != "assurance-repairer"
            || repairer.schema.as_deref() != Some("feature_assurance")
        {
            return Err(fail(
                "assurance repair must retain its role and feature_assurance schema",
            ));
        }
        repairer.require_review_inputs();
        repairer.require_repair_context();
        mandatory(&mut repairer);
        let mut reviewer = Prompt::load(&project.root, "assurance-reviewer")?;
        if reviewer.role != "assurance-reviewer"
            || reviewer.schema.as_deref() != Some("review_findings")
        {
            return Err(fail(
                "assurance review must retain its role and findings schema",
            ));
        }
        reviewer.require_review_inputs();
        reviewer.require_review_artifact();
        mandatory(&mut reviewer);
        let mut question_reviewer = Prompt::load(&project.root, "assurance-question-reviewer")?;
        if question_reviewer.role != "assurance-question-reviewer"
            || question_reviewer.schema.as_deref() != Some("question_assessment")
        {
            return Err(fail(
                "assurance question review must retain its role and assessment schema",
            ));
        }
        question_reviewer.require_review_inputs();
        question_reviewer.require_review_artifact();
        mandatory(&mut question_reviewer);
        for p in [&repairer, &reviewer, &question_reviewer] {
            context::merge_inputs(
                &mut metadata,
                context::declared_inputs(project, p, &params)?,
            )?;
        }
        self.require_current()?;
        publication::require_metadata(&project.root, &metadata)?;
        Ok(Spec {
            project,
            frozen_inputs: Some(owner.inputs.clone()),
            metadata_inputs: metadata,
            run_id: run.clone(),
            kind: "feature_assurance",
            kind_text: "feature assurance proposal",
            artifact: record_path(&owner.id, &run)?,
            author_role: author.role.clone(),
            scope: format!("feature-assurance:{}", owner.id),
            project_name: project.name.clone(),
            max_attempts: project.config_u32("review", "max_attempts", 4).clamp(2, 6),
            author: ChatRequest {
                role: author.role,
                system: assembled.system,
                user: assembled.user,
                schema: Some("feature_assurance".into()),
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
            precheck: Box::new(move |v| self.check_assurance(v)),
            verify: Box::new(|_| vec![]),
            critique: Some(Critique {
                literal_artifact: None,
                meaning: None,
                question_projector: None,
                literal_inputs: Some(self.model_inputs()?),
                question_reviewer: Some(question_reviewer),
                question_review: true,
                lenses: LENSES.iter().map(|s| (*s).into()).collect(),
                temperature: reviewer.temperature,
                budget: client.config().prompt_budget(reviewer.max_tokens),
                reviewer,
                artifact_kind: "feature assurance proposal and its unanswered operator questions"
                    .into(),
                evidence_kinds: review::DOCUMENT_EVIDENCE,
                render: Box::new(render),
                active_ids: self.tasks.design.packet.review_ids(),
                in_scope: None,
            }),
            resume: None,
            resume_by_user: false,
            repair_first: vec![],
            code_evidence: None,
        })
    }
    fn blockers(&self, candidate: Option<&Value>, reviewed: bool) -> Vec<String> {
        let mut blockers=vec!["Draft only: independent skill/guard/fixture meaning, applicability, executable proof and exact plan approval remain separate requirements.".into()];
        if !reviewed {
            blockers.push("The bounded assurance review needs attention.".into());
        }
        if !self.observation.missing_registries().is_empty() {
            blockers.push(
                "Prepare the missing canonical assurance registries through reviewed proposals."
                    .into(),
            );
        }
        if let Some(v) = candidate {
            if !array(v, "questions").is_empty() {
                blockers.push("Settle the proposed operator questions through the canonical question workflow.".into());
            }
            if !array(v, "policy_changes").is_empty() {
                blockers.push(
                    "Review and approve proposed policy changes before implementation.".into(),
                );
            }
            if !array(v, "new_assurance").is_empty() {
                blockers.push("Generate and independently review the proposed skill/guard updates; verify guards before promotion.".into());
            }
            if array(v, "surfaces").iter().any(|s| {
                array(s, "domains").iter().any(|d| d == "unknown")
                    || array(s, "guard_duties")
                        .iter()
                        .any(|g| g["guard_id"].is_null())
            }) {
                blockers.push(
                    "Required classifications or guard implementations remain unresolved.".into(),
                );
            }
        }
        blockers
    }
    fn evidence(
        &self,
        value: &Value,
        ledger: &Ledger,
    ) -> Result<crate::evidence::EvidenceContext, CoreError> {
        let (author, params, slots) = self.sources()?;
        let project = self.tasks.design.packet.owner().project;
        let (inputs, versions) =
            context::inputs_observed_with(project, &author, &params, Some(&slots))?;
        context::require_inputs(project, &ledger.metadata_inputs, &versions)?;
        let mut evidence = review::contextual_evidence(
            &render(value),
            &inputs,
            &self.tasks.design.packet.review_ids(),
            None,
            &ledger.scope,
        );
        review::augment_literal_evidence(&mut evidence, value, Some(&self.model_inputs()?), None);
        Ok(evidence)
    }
    fn validate_review(
        &self,
        candidate: &Option<Value>,
        ledger: &Ledger,
        reviewed: bool,
    ) -> Result<(), CoreError> {
        let owner = self.tasks.design.packet.owner();
        if ledger.kind != "feature_assurance"
            || ledger.scope != format!("feature-assurance:{}", owner.id)
            || ledger.artifact != record_path(&owner.id, &ledger.run_id)?
            || ledger.frozen_inputs.as_ref() != Some(&owner.inputs)
        {
            return Err(fail(
                "assurance review identity or original feature witnesses differ",
            ));
        }
        for (p, version) in self.metadata()? {
            if ledger.metadata_inputs.get(&p) != Some(&version) {
                return Err(fail("assurance review lost an original source witness"));
            }
        }
        crate::execution::require_current(ledger, &owner.project.root)?;
        if (reviewed && ledger.status != ReviewStatus::Accepted)
            || (!reviewed && ledger.status != ReviewStatus::NeedsHuman)
        {
            return Err(fail("assurance review result and ledger status differ"));
        }
        if !reviewed {
            return Ok(());
        }
        let value = candidate
            .as_ref()
            .ok_or_else(|| fail("missing reviewed assurance candidate"))?;
        if !self.check_assurance(value).is_empty() {
            return Err(fail(
                "reviewed assurance no longer passes deterministic checks",
            ));
        }
        let last = ledger
            .attempts
            .last()
            .ok_or_else(|| fail("missing assurance review attempt"))?;
        if !last.passed
            || last.failing_checks != 0
            || last.artifact_hash != review::artifact_hash(value)
            || last.lenses != LENSES
            || ledger.stop.is_some()
            || ledger.finished_at.is_none()
            || review::awaiting_operator_decision(ledger)
            || last.feature_critics.len() != LENSES.len()
        {
            return Err(fail(
                "assurance lacks its complete admitted mandatory review",
            ));
        }
        let evidence = self.evidence(value, ledger)?;
        let mut calls = BTreeSet::from([last.call_id.as_str()]);
        for (record, lens) in last.feature_critics.iter().zip(LENSES) {
            if !calls.insert(&record.call_id) {
                return Err(fail("assurance critic reuses another unit's call identity"));
            }
            record.require_passing(lens, value, &evidence)?;
        }
        let expected: BTreeSet<_> = (0..array(value, "questions").len())
            .map(|n| format!("/questions/{n}"))
            .collect();
        let actual: BTreeSet<_> = last
            .question_assessments
            .iter()
            .filter_map(|r| r.question_path.clone())
            .collect();
        if expected != actual || last.question_assessments.len() != expected.len() {
            return Err(fail(
                "assurance questions lack their exact independent review population",
            ));
        }
        for record in &last.question_assessments {
            if record.artifact_hash != review::artifact_hash(value)
                || !calls.insert(&record.call_id)
            {
                return Err(fail(
                    "assurance question review identity or candidate version differs",
                ));
            }
            review::question_assessment::require_passing_unit(
                record,
                value,
                &evidence.inputs,
                &self.tasks.design.packet.review_ids(),
                &evidence.source_literals,
            )?;
        }
        Ok(())
    }
    pub(crate) fn save_assurance(&self, end: End) -> Result<(String, String, bool), CoreError> {
        self.require_current()?;
        let (candidate, ledger, reviewed) = match end {
            End::Accepted { value, ledger } => (Some(value), ledger, true),
            End::Escalated { value, ledger } => (value, ledger, false),
        };
        self.validate_review(&candidate, &ledger, reviewed)?;
        let owner = self.tasks.design.packet.owner();
        let path = ledger.artifact.clone();
        let blockers = self.blockers(candidate.as_ref(), reviewed);
        let record = AssuranceProposal {
            version: 1,
            story: owner.id.clone(),
            design_hash: self.tasks.design.hash().into(),
            task_path: self.tasks.path().into(),
            task_hash: self.tasks.hash().into(),
            inputs: self.body().clone(),
            model_inputs: self.model_inputs()?,
            candidate,
            ledger,
            blockers,
        };
        let bytes = serde_json::to_vec_pretty(&record).map_err(|e| fail(e.to_string()))?;
        if bytes.len() > LIMIT {
            return Err(fail(
                "the complete assurance proposal exceeds its storage bound",
            ));
        }
        let hash = crate::hash::sha256_hex(&bytes);
        self.require_current()?;
        crate::execution::require_current(&record.ledger, &owner.project.root)?;
        confined::write_new(&owner.project.root, &path, &bytes, 0o600, Some(0o600))?;
        Ok((path, hash, reviewed))
    }
}

#[cfg(test)]
mod compact_metadata_controls {
    use super::*;
    fn sample() -> Value {
        serde_json::json!({
            "protocol":"qboot-assurance-planning-inputs-v1",
            "original_inputs_sha256":"original-source-digest",
            "task_source":{"path":"private-task","sha256":"task-version"},
            "design_source":{"path":"private-design","sha256":"design-version"},
            "scope":"Inputs for an assurance proposal only. Planned writes are not observed production scan subjects. Skill and guard applicability, independent meaning/fixture review, runtime proof, policy decisions and exact plan approval remain unresolved. No selection, guard pass, approval or permission to execute is established. Prior critic verdicts are deliberately excluded.",
            "missing_registries":["missing-registry"],
            "design":{"scope":"This domain scope must remain exact.","negation":"Never send the inputs remotely."},
            "feature_sources":{
                "scope":"Inputs for a proposed LLD. Repository text is observed, not proof of working or verified code. Uninspected paths and unclassified assurance remain unresolved. Existing task references are history, not newly generated microtasks. No design approval or execution authority is granted.",
                "protocol":"qboot-feature-design-inputs-v1",
                "canonical_questions":[{"text":"An existing canonical row."}],
                "question_provenance":"Canonical rows only; not original operator submissions or typed-answer receipts.",
                "assurance_registries":[{"path":"missing-registry","text":null,"classification":"missing","evidence":"No applicability or execution result is established by reading this registry."}],
                "approved_documents":[{"text":"The source's scope, proof and evidence words are ordinary data.\nNever change this quoted line."}]
            },
            "planned_surfaces":[{"task_key":"tmp:1","path":"new.rs","new_file":true,"kind":"planned_write","classification":"unclassified"}],
            "guards":[{"definition":{"purpose":"Keep both overflow modes, never I/O."},"checker_inputs":{"scripts/check.py":"exact-byte-and-mode-token"},"observed_subjects":{"new.rs":"original-observation"},"proof":"Not established. Source witnesses are observations, not reviewed fixture expectations or executed checks."}]
        })
    }
    #[test]
    fn canonical_provenance_and_all_domain_values_survive_annotation_compaction() {
        let original = sample();
        let mut projected = original.clone();
        assert!(compact_engine_annotations(&mut projected, "original-source-digest").is_ok());
        assert_eq!(
            projected["feature_sources"]["canonical_questions"],
            original["feature_sources"]["canonical_questions"]
        );
        assert_eq!(
            projected["feature_sources"]["question_provenance"],
            original["feature_sources"]["question_provenance"]
        );
        assert_eq!(
            projected["feature_sources"]["approved_documents"],
            original["feature_sources"]["approved_documents"]
        );
        assert_eq!(
            projected["feature_sources"]["assurance_registries"][0]["classification"],
            "missing"
        );
        assert!(projected.get("original_inputs_sha256").is_none());
        assert_eq!(projected["design"], original["design"]);
        for field in ["definition", "checker_inputs", "observed_subjects"] {
            assert_eq!(projected["guards"][0][field], original["guards"][0][field]);
        }
        assert_eq!(projected["guards"][0]["proof"], "not_established");
        assert_eq!(projected["planned_surfaces"][0]["new_file"], true);
    }
    #[test]
    fn unfamiliar_annotations_or_disagreeing_presence_stop_instead_of_disappearing() {
        for path in [
            "/original_inputs_sha256",
            "/scope",
            "/protocol",
            "/feature_sources/scope",
            "/feature_sources/protocol",
            "/feature_sources/assurance_registries/0/evidence",
            "/planned_surfaces/0/kind",
            "/planned_surfaces/0/classification",
            "/guards/0/proof",
            "/missing_registries/0",
        ] {
            let mut value = sample();
            let selected = value.pointer_mut(path);
            assert!(selected.is_some(), "{path}");
            if let Some(selected) = selected {
                *selected = "Unrecognized policy or evidence.".into();
            }
            assert!(
                compact_engine_annotations(&mut value, "original-source-digest").is_err(),
                "{path}"
            );
        }
    }
}
