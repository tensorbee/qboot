//! Version witnesses for reviewed execution. Accepted work is not made current
//! by reapproving a different design. Stage checks also protect user edits while
//! a model or verifier is running. Filesystem observations are not OS snapshots.

use crate::{
    error::CoreError,
    project::Project,
    snapshot::{Layer, LayerState},
    state::layer_key,
};
pub(crate) mod plan;
#[cfg(unix)]
pub(crate) mod publication;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DesignInputs {
    pub approvals: BTreeMap<String, String>,
    pub policy_hash: String,
}

impl DesignInputs {
    pub fn capture(project: &Project) -> Result<Self, CoreError> {
        if Layer::ALL
            .iter()
            .any(|&l| project.layer_state(l) != LayerState::Approved)
            || !crate::gates::g11(project).0.passed
        {
            return Err(CoreError::Refused(
                "execution requires unchanged, approved design inputs".into(),
            ));
        }
        let mut approvals = BTreeMap::new();
        for layer in Layer::ALL {
            let hash = project
                .state
                .get(layer)
                .approved_hash
                .clone()
                .ok_or_else(|| {
                    CoreError::Refused("an approved design has no approval hash".into())
                })?;
            approvals.insert(layer_key(layer).into(), hash);
        }
        let raw = crate::fsio::read_project_text(&project.root, "qboot.toml")?
            .ok_or_else(|| CoreError::Refused("qboot.toml is missing".into()))?;
        let config: toml::Table = raw
            .parse()
            .map_err(|e: toml::de::Error| CoreError::Refused(e.to_string()))?;
        let mut policy = BTreeMap::new();
        for (name, source) in [
            ("execution", include_str!("execution.rs")),
            (
                "assurance_registry_observation",
                include_str!("assurance.rs"),
            ),
            ("guard_scan_protocol", include_str!("assurance/protocol.rs")),
            ("guard_fixture_trials", include_str!("assurance/proof.rs")),
            ("guard_trial_audit", include_str!("assurance/audit.rs")),
            (
                "guard_isolated_invocation",
                include_str!("assurance/invocation.rs"),
            ),
            ("confined_check", include_str!("runner/isolation.rs")),
            (
                "confined_python_runtime",
                include_str!("runner/isolation/runtime.rs"),
            ),
            (
                "confined_macos_backend",
                include_str!("runner/isolation/macos.rs"),
            ),
            ("restoration", include_str!("restoration.rs")),
            (
                "restoration_verification",
                include_str!("restoration/verification.rs"),
            ),
            (
                "restoration_records",
                include_str!("restoration/records.rs"),
            ),
            ("plan_authority", include_str!("execution/plan.rs")),
            ("review", include_str!("review.rs")),
            (
                "split_question_reviews",
                include_str!("review/question_assessment/split.rs"),
            ),
            (
                "classification_0",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification.rs"
                ),
            ),
            (
                "classification_1",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/checks.rs"
                ),
            ),
            (
                "classification_2",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/stage.rs"
                ),
            ),
            (
                "classification_3",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/records.rs"
                ),
            ),
            (
                "classification_surface_inputs",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/surface.rs"
                ),
            ),
            (
                "classification_surface_inspection",
                include_str!("conduct/feature/surface.rs"),
            ),
            (
                "applicability_population",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/population.rs"
                ),
            ),
            (
                "applicability_population_packet",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/population/packet.rs"
                ),
            ),
            (
                "applicability_population_indexes",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/population/indexes.rs"
                ),
            ),
            (
                "applicability_population_inspection",
                include_str!("conduct/feature/population.rs"),
            ),
            (
                "guard_focus_inspection",
                include_str!("conduct/feature/guard_inputs.rs"),
            ),
            (
                "guard_focus_inputs",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/guard.rs"
                ),
            ),
            (
                "guard_applicability_checks",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/guard/applicability.rs"
                ),
            ),
            (
                "guard_applicability_selection",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/guard/applicability/selection.rs"
                ),
            ),
            (
                "guard_applicability_proposal",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/guard/proposal.rs"
                ),
            ),
            (
                "guard_applicability_stage",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/guard/proposal/stage.rs"
                ),
            ),
            (
                "guard_meaning_source_frame",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/guard/proposal/source_view.rs"
                ),
            ),
            (
                "guard_meaning_source_catalogue",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/guard/proposal/source_view/catalogue.rs"
                ),
            ),
            (
                "guard_meaning_byte_framer",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/guard/proposal/source_view/framing.rs"
                ),
            ),
            (
                "guard_applicability_records",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/guard/proposal/records.rs"
                ),
            ),
            (
                "guard_applicability_handler",
                include_str!("conduct/feature/guard_applicability.rs"),
            ),
            (
                "guard_evidence_support",
                include_str!("review/applicability_meaning/support.rs"),
            ),
            (
                "guard_meaning_prose",
                include_str!("review/applicability_meaning/prose.rs"),
            ),
            (
                "guard_scope_comparison",
                include_str!("review/applicability_meaning/scope_compare.rs"),
            ),
            (
                "guard_meaning_candidate_view",
                include_str!("review/applicability_meaning/guard_view.rs"),
            ),
            (
                "applicability_meaning_stage",
                include_str!("review/applicability_meaning/stage.rs"),
            ),
            ("literal_evidence", include_str!("evidence.rs")),
            (
                "skill_applicability_inputs",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/skill.rs"
                ),
            ),
            (
                "skill_applicability_stage",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/skill/stage.rs"
                ),
            ),
            (
                "skill_applicability_records",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/classification/surface/skill/records.rs"
                ),
            ),
            (
                "skill_applicability_conduct",
                include_str!("conduct/feature/skill.rs"),
            ),
            (
                "retained_feature_drafts",
                include_str!("feature_design/proposal/retained.rs"),
            ),
            (
                "feature_critic_records",
                include_str!("review/feature_critic.rs"),
            ),
            (
                "critic_field_refinement",
                include_str!("review/critic_refinement.rs"),
            ),
            (
                "critic_field_refinement_edits",
                include_str!("review/critic_refinement/edits.rs"),
            ),
            (
                "critic_field_refinement_replay",
                include_str!("review/critic_refinement/records.rs"),
            ),
            ("feature_design_sources", include_str!("feature_design.rs")),
            (
                "retained_feature_tasks",
                include_str!("feature_design/proposal/tasks/retained.rs"),
            ),
            (
                "assurance_planning_inputs",
                include_str!("feature_design/proposal/tasks/retained/assurance.rs"),
            ),
            (
                "assurance_proposal",
                include_str!("feature_design/proposal/tasks/retained/assurance/proposal.rs"),
            ),
            (
                "retained_assurance",
                include_str!(
                    "feature_design/proposal/tasks/retained/assurance/proposal/retained.rs"
                ),
            ),
            (
                "feature_design_packet",
                include_str!("feature_design/packet.rs"),
            ),
            (
                "feature_design_proposal",
                include_str!("feature_design/proposal.rs"),
            ),
            (
                "feature_task_model_inputs",
                include_str!("feature_design/proposal/tasks/model_inputs.rs"),
            ),
            ("feature_design_conduct", include_str!("conduct/feature.rs")),
            (
                "feature_task_proposals",
                include_str!("feature_design/proposal/tasks.rs"),
            ),
            (
                "question_round_publication",
                include_str!("execution/publication/round.rs"),
            ),
            (
                "question_publication_conduct",
                include_str!("conduct/question_publication.rs"),
            ),
            (
                "feature_review_admission",
                include_str!("review/feature_admission.rs"),
            ),
            (
                "question_assessment",
                include_str!("review/question_assessment.rs"),
            ),
            (
                "model_client",
                include_str!("../../qboot-model/src/client.rs"),
            ),
            (
                "model_errors",
                include_str!("../../qboot-model/src/error.rs"),
            ),
            (
                "model_schema_transport",
                include_str!("../../qboot-model/src/schema.rs"),
            ),
            (
                "model.schema_view",
                include_str!("../../qboot-model/src/schema_view.rs"),
            ),
            (
                "model_call_log",
                include_str!("../../qboot-model/src/calllog.rs"),
            ),
            (
                "model_tokens",
                include_str!("../../qboot-model/src/tokens.rs"),
            ),
            (
                "model_configuration",
                include_str!("../../qboot-model/src/config.rs"),
            ),
            ("operator_question", include_str!("operator_question.rs")),
            (
                "selected_finding_origin",
                include_str!("knowledge/selection.rs"),
            ),
            (
                "selected_finding_publication",
                include_str!("execution/publication/selected.rs"),
            ),
            ("question_interview", include_str!("interview.rs")),
            ("question_playback", include_str!("playback.rs")),
            ("question_drafting", include_str!("drafting.rs")),
            ("backlog_readiness", include_str!("planning/readiness.rs")),
            (
                "backlog_refinement_inputs",
                include_str!("planning/refinement_inputs.rs"),
            ),
            (
                "backlog_split_inputs",
                include_str!("planning/split_inputs.rs"),
            ),
            ("backlog_readiness_gates", include_str!("planning/gates.rs")),
            ("workflow", include_str!("workflow.rs")),
            (
                "question_framing",
                include_str!("conduct/question_framing.rs"),
            ),
            ("question_publication", include_str!("conduct.rs")),
            (
                "decision_packets",
                include_str!("conduct/decision_packet.rs"),
            ),
            ("question_validation", include_str!("validators.rs")),
            ("code_loop", include_str!("code_loop.rs")),
            ("exact_edits", include_str!("code_loop/exact.rs")),
            (
                "exact_reconstruction",
                include_str!("code_loop/exact/reconstruct.rs"),
            ),
            ("conduct_code", include_str!("conduct/code.rs")),
            ("test_audit", include_str!("conduct/code/audit.rs")),
            (
                "code_configuration",
                include_str!("conduct/code/configuration.rs"),
            ),
            ("sprint0", include_str!("sprint0.rs")),
            ("plan_proposal", include_str!("sprint0/proposal.rs")),
            ("gates", include_str!("gates.rs")),
            ("workspace", include_str!("runner/workspace.rs")),
            ("process", include_str!("runner/process.rs")),
            ("context", include_str!("context.rs")),
            (
                "context_observation",
                include_str!("context/observation.rs"),
            ),
            ("prompts", include_str!("prompts.rs")),
            ("engine", include_str!("engine.rs")),
            ("engine_watch", include_str!("engine/watch.rs")),
            ("engine_documents", include_str!("engine/documents.rs")),
            (
                "engine_source_views",
                include_str!("engine/source_views.rs"),
            ),
            (
                "document_history",
                include_str!("knowledge/store/documents.rs"),
            ),
            ("document_preview", include_str!("knowledge/preview.rs")),
            ("knowledge_store", include_str!("knowledge/store.rs")),
            ("knowledge", include_str!("knowledge.rs")),
            ("typed_input", include_str!("knowledge/input.rs")),
            ("question_pair", include_str!("knowledge/generation.rs")),
            (
                "question_fragment",
                include_str!("knowledge/generation/fragment.rs"),
            ),
            (
                "question_pair_store",
                include_str!("knowledge/store/question_pairs.rs"),
            ),
            ("typed_question_row", include_str!("knowledge/input/row.rs")),
            (
                "question_generation_store",
                include_str!("knowledge/store/generations.rs"),
            ),
            (
                "typed_input_evidence",
                include_str!("knowledge/input/evidence.rs"),
            ),
            (
                "typed_input_store",
                include_str!("knowledge/store/inputs.rs"),
            ),
            ("binary_evidence", include_str!("knowledge/extracted.rs")),
            ("extractor_protocol", include_str!("knowledge/extractor.rs")),
            ("extractor_vm", include_str!("knowledge/extractor/vm.rs")),
            (
                "extractor_process",
                include_str!("knowledge/extractor/process.rs"),
            ),
            (
                "extractor_bundle_policy",
                include_str!("../../../tools/extractor_bundle.rs"),
            ),
            (
                "extractor_app_build",
                include_str!("../../qboot-app/build.rs"),
            ),
            (
                "extractor_app_loader",
                include_str!("../../qboot-app/src/extractor.rs"),
            ),
            (
                "extractor_preparation",
                include_str!("../../../xtask/src/extractor.rs"),
            ),
            (
                "extractor_manifest",
                include_str!("../../qboot-extract-worker/Cargo.toml"),
            ),
            (
                "extractor_main",
                include_str!("../../qboot-extract-worker/src/main.rs"),
            ),
            (
                "extractor_library",
                include_str!("../../qboot-extract-worker/src/lib.rs"),
            ),
            (
                "extractor_limits",
                include_str!("../../qboot-extract-worker/src/limits.rs"),
            ),
            (
                "extractor_pdf",
                include_str!("../../qboot-extract-worker/src/pdf.rs"),
            ),
            (
                "extractor_docx",
                include_str!("../../qboot-extract-worker/src/docx.rs"),
            ),
            (
                "extractor_xml",
                include_str!("../../qboot-extract-worker/src/xml.rs"),
            ),
            ("core_manifest", include_str!("../Cargo.toml")),
            ("workspace_manifest", include_str!("../../../Cargo.toml")),
            (
                "binary_store",
                include_str!("knowledge/store/extraction.rs"),
            ),
            (
                "knowledge_transcript",
                include_str!("knowledge/transcript.rs"),
            ),
            ("knowledge_scan", include_str!("knowledge/scan.rs")),
            (
                "information_id",
                include_str!("knowledge/information_id.rs"),
            ),
            (
                "knowledge_presence",
                include_str!("knowledge/store/presence.rs"),
            ),
            (
                "knowledge_checkpoint",
                include_str!("knowledge/store/checkpoint.rs"),
            ),
            ("engine_census", include_str!("engine/watch/census.rs")),
            ("conduct", include_str!("conduct.rs")),
            ("planning", include_str!("planning.rs")),
            ("interview", include_str!("interview.rs")),
            ("planning_gates", include_str!("planning/gates.rs")),
            ("planning_artifacts", include_str!("planning/artifacts.rs")),
            (
                "applicability_meaning",
                include_str!("review/applicability_meaning.rs"),
            ),
            ("validators", include_str!("validators.rs")),
            ("contract_stubs", include_str!("contracts_check.rs")),
            ("evidence", include_str!("evidence.rs")),
            ("project", include_str!("project.rs")),
            ("state", include_str!("state.rs")),
            ("hash", include_str!("hash.rs")),
            ("fsio", include_str!("fsio.rs")),
            ("confined_io", include_str!("fsio/confined.rs")),
            ("confined_append", include_str!("fsio/confined/append.rs")),
            ("code_inventory", include_str!("fsio/confined/inventory.rs")),
            (
                "restoration_snapshot",
                include_str!("fsio/confined/transport.rs"),
            ),
            ("init", include_str!("init.rs")),
            ("init_plan", include_str!("init/plan.rs")),
            ("init_receipt", include_str!("init/receipt.rs")),
            ("catalogue", include_str!("knowledge/catalogue.rs")),
            (
                "catalogue_paths",
                include_str!("knowledge/catalogue/paths.rs"),
            ),
            (
                "catalogue_hashes",
                include_str!("knowledge/catalogue/hashes.rs"),
            ),
            ("trace", include_str!("formats/trace.rs")),
            ("doc", include_str!("formats/doc.rs")),
            ("round_parser", include_str!("formats/round.rs")),
            ("marker_parser", include_str!("formats/markers.rs")),
            ("store_parsers", include_str!("formats/stores.rs")),
            ("dependency_lock", include_str!("../../../Cargo.lock")),
            ("publication", include_str!("execution/publication.rs")),
            (
                "publication_batch",
                include_str!("execution/publication/batch.rs"),
            ),
            ("conduct_sprint", include_str!("conduct/sprint.rs")),
            ("ids", include_str!("ids.rs")),
            ("id_capacity", include_str!("conduct/id_capacity.rs")),
            (
                "conduct_publication",
                include_str!("conduct/publication.rs"),
            ),
        ] {
            policy.insert(
                format!("checker.{name}"),
                serde_json::json!(crate::hash::sha256_hex(source.as_bytes())),
            );
        }
        for (name, schema) in qboot_model::schema::BUILTIN {
            policy.insert(
                format!("schema.{name}"),
                serde_json::json!(crate::hash::sha256_hex(schema.as_bytes())),
            );
        }
        for key in ["intake", "planning", "review", "checks"] {
            let mut value = config
                .get(key)
                .and_then(toml::Value::as_table)
                .cloned()
                .unwrap_or_default();
            // Selecting manual/automatic execution does not alter the reviewed
            // task or its verification criteria.
            if key == "planning" {
                value.remove("run_code_loop");
            }
            policy.insert(
                key.to_string(),
                serde_json::to_value(value).map_err(|e| CoreError::Refused(e.to_string()))?,
            );
        }
        let model = config.get("model").and_then(toml::Value::as_table);
        for key in ["context_tokens", "budget_ratio"] {
            policy.insert(
                format!("model.{key}"),
                serde_json::to_value(model.and_then(|m| m.get(key)))
                    .map_err(|e| CoreError::Refused(e.to_string()))?,
            );
        }
        for role in [
            "feature-designer",
            "feature-task-planner",
            "feature-task-repairer",
            "feature-task-reviewer",
            "assurance-question-projector",
            "assurance-classification-question-reviewer",
            "assurance-classifier",
            "assurance-classification-reviewer",
            "assurance-classification-repairer",
            "assurance-planner",
            "assurance-reviewer",
            "assurance-question-reviewer",
            "assurance-repairer",
            "task-carder",
            "reviewer",
            "repairer",
            "test-writer",
            "test-auditor",
            "implementer",
        ] {
            let p = crate::prompts::Prompt::load(&project.root, role)?;
            for slot in &p.slots {
                if let Some(path) = slot.source.strip_prefix("file:")
                    && path
                        .split('/')
                        .any(|part| crate::project::IGNORED_DIRS.contains(&part))
                {
                    return Err(CoreError::Refused(
                        "execution prompts cannot load unwitnessed files from excluded directories"
                            .into(),
                    ));
                }
            }
            policy.insert(format!("prompt.{role}"), serde_json::json!({"system":p.system,"task":p.task,"slots":p.slots,"schema":p.schema,"validator":p.validator,"temperature":p.temperature,"max_tokens":p.max_tokens}));
        }
        for artifact in ["task_cards", "code", "test_code"] {
            let lenses: BTreeMap<_, _> = project
                .lenses(artifact)
                .into_iter()
                .map(|name| {
                    let instruction = crate::review::lens_instructions(&name).to_string();
                    (name, instruction)
                })
                .collect();
            policy.insert(
                format!("lenses.{artifact}"),
                serde_json::to_value(lenses).map_err(|e| CoreError::Refused(e.to_string()))?,
            );
        }
        for path in [
            "CONVENTIONS.md",
            "lessons.md",
            "scripts/check.sh",
            ".qboot/skills/registry.toml",
            ".qboot/guards/registry.toml",
        ] {
            let bytes = crate::fsio::read_project(&project.root, path, 1024 * 1024)?
                .map(|bytes| crate::hash::sha256_hex(&bytes));
            policy.insert(path.into(), serde_json::json!(bytes));
        }
        let bytes = serde_json::to_vec(&policy).map_err(|e| CoreError::Refused(e.to_string()))?;
        Ok(Self {
            approvals,
            policy_hash: crate::hash::sha256_hex(&bytes),
        })
    }
    pub fn matches(&self, project: &Project) -> bool {
        Self::capture(project).is_ok_and(|now| now == *self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StageInputs {
    pub design: DesignInputs,
    pub files: BTreeMap<String, String>,
}

pub const HISTORY: &str = ".qboot/execution/sprint-0.json";
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct History {
    pub plan_run: String,
    pub runs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_hash: Option<String>,
}
impl History {
    pub fn load(root: &Path, plan_run: &str) -> Result<Self, CoreError> {
        let history: Self = match crate::fsio::read_project(root, HISTORY, 1024 * 1024)? {
            Some(bytes) => {
                serde_json::from_slice(&bytes).map_err(|e| CoreError::Refused(e.to_string()))?
            }
            None => Self {
                plan_run: plan_run.into(),
                runs: Vec::new(),
                archive_hash: None,
            },
        };
        if history.plan_run != plan_run
            || history.runs.len() > 4096
            || history
                .runs
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != history.runs.len()
        {
            return Err(CoreError::Refused(
                "execution history differs from the accepted plan or exceeds its budget".into(),
            ));
        }
        Ok(history)
    }
}

/// Replay recorded accepted transitions. Never use today's tree as the starting
/// point of an already reviewed plan. History without its exact predecessor fails.
pub fn plan_inputs(project: &Project) -> Result<StageInputs, CoreError> {
    replay_inputs(project).map(|(inputs, _)| inputs)
}

const REPLAY_BUDGET: usize = 64 * 1024 * 1024;
fn replay_ledger(
    root: &Path,
    run: &str,
    remaining: &mut usize,
) -> Result<crate::review::Ledger, CoreError> {
    let path = crate::review::ledger_path(run);
    let bytes = crate::fsio::read_project(root, &path, (*remaining).min(32 * 1024 * 1024))?
        .ok_or_else(|| CoreError::Refused("execution ledger is missing".into()))?;
    *remaining = remaining.saturating_sub(bytes.len());
    let text = std::str::from_utf8(&bytes).map_err(|e| CoreError::Refused(e.to_string()))?;
    let ledger: crate::review::Ledger =
        toml::from_str(text).map_err(|e| CoreError::Refused(e.to_string()))?;
    if ledger.run_id != run {
        return Err(CoreError::Refused(
            "execution ledger identifies a different run".into(),
        ));
    }
    Ok(ledger)
}
pub(crate) struct PlanRecord {
    pub inputs: StageInputs,
    pub outputs: BTreeMap<String, String>,
    pub hashes: BTreeMap<String, String>,
    pub archive_hash: Option<String>,
}
pub(crate) fn plan_record(project: &Project, run: &str) -> Result<PlanRecord, CoreError> {
    let mut remaining = REPLAY_BUDGET;
    plan_record_with_budget(project, run, &mut remaining)
}
fn plan_record_with_budget(
    project: &Project,
    run: &str,
    remaining: &mut usize,
) -> Result<PlanRecord, CoreError> {
    let ledger = replay_ledger(&project.root, run, remaining)?;
    if ledger.scope == crate::sprint0::proposal::SCOPE {
        let proposal = crate::sprint0::proposal::load(&project.root, run)?;
        let receipt = crate::sprint0::proposal::approval(&project.root, &proposal)?;
        return Ok(PlanRecord {
            inputs: proposal.body.inputs,
            outputs: receipt.outputs,
            hashes: proposal
                .body
                .files
                .iter()
                .map(|f| {
                    (
                        f.path.clone(),
                        crate::hash::sha256_hex(f.content.as_bytes()),
                    )
                })
                .collect(),
            archive_hash: Some(receipt.archive_hash),
        });
    }
    if ledger.scope != "sprint0"
        || ledger.status != crate::review::ReviewStatus::Accepted
        || ledger.frozen_hashes.is_empty()
        || ledger.frozen_outputs.keys().ne(ledger.frozen_hashes.keys())
        || ledger.frozen_hashes.iter().any(|(p, h)| {
            ledger
                .frozen_outputs
                .get(p)
                .is_none_or(|t| !t.starts_with(&format!("{h}:")))
        })
    {
        return Err(CoreError::Refused(
            "plan review or output population is invalid".into(),
        ));
    }
    Ok(PlanRecord {
        inputs: ledger
            .frozen_inputs
            .ok_or_else(|| CoreError::Refused("plan has no input witness".into()))?,
        outputs: ledger.frozen_outputs,
        hashes: ledger.frozen_hashes,
        archive_hash: None,
    })
}
fn replay_inputs(project: &Project) -> Result<(StageInputs, usize), CoreError> {
    replay_inputs_from(project, None)
}
pub(crate) fn replay_history(
    project: &Project,
    history: &History,
) -> Result<StageInputs, CoreError> {
    replay_inputs_from(project, Some(history)).map(|(inputs, _)| inputs)
}
fn replay_inputs_from(
    project: &Project,
    history: Option<&History>,
) -> Result<(StageInputs, usize), CoreError> {
    let mut remaining = REPLAY_BUDGET;
    let record = project
        .state
        .review
        .get(crate::sprint0::PLAN)
        .ok_or_else(|| CoreError::Refused("plan has no review".into()))?;
    if record.status != crate::review::ReviewStatus::Accepted {
        return Err(CoreError::Refused("plan is not approved".into()));
    }
    let plan = plan_record_with_budget(project, &record.run_id, &mut remaining)?;
    let mut expected = plan.inputs;
    if !expected.design.matches(project) || plan.outputs.is_empty() {
        return Err(CoreError::Refused(
            "plan design/policy or output witness is stale".into(),
        ));
    }
    expected.files.extend(plan.outputs);
    let tasks = crate::sprint0::task_ids(project);
    let history = match history {
        Some(h) => h.clone(),
        None => History::load(&project.root, &record.run_id)?,
    };
    if history.plan_run != record.run_id
        || history.runs.len() > 4096
        || history
            .runs
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != history.runs.len()
    {
        return Err(CoreError::Refused(
            "execution predecessor history is invalid".into(),
        ));
    }
    if history.archive_hash != plan.archive_hash {
        return Err(CoreError::Refused(
            "plan predecessor archive link changed".into(),
        ));
    }
    for run in history.runs {
        let ledger = replay_ledger(&project.root, &run, &mut remaining)?;
        let id = ledger
            .scope
            .strip_prefix("code:")
            .and_then(|s| s.split(':').next())
            .unwrap_or("");
        if !tasks.iter().any(|task| task == id)
            || !matches!(
                ledger.scope.rsplit(':').next(),
                Some("tests" | "implementation")
            )
            || ledger.status != crate::review::ReviewStatus::Accepted
            || ledger.frozen_inputs.as_ref() != Some(&expected)
            || ledger.frozen_outputs.is_empty()
        {
            return Err(CoreError::Refused(
                "execution history has a missing or unaccepted predecessor".into(),
            ));
        }
        expected.files.extend(ledger.frozen_outputs);
    }
    Ok((expected, remaining))
}

pub fn transition_history(
    project: &Project,
    ledger: &crate::review::Ledger,
) -> Result<History, CoreError> {
    let history = planned_history(project, ledger)?;
    let mut after = ledger
        .frozen_inputs
        .clone()
        .ok_or_else(|| CoreError::Refused("missing input witness".into()))?;
    after.files.extend(ledger.frozen_outputs.clone());
    if !after.matches_fresh(&project.root) {
        return Err(CoreError::Refused(
            "accepted write outputs or unrelated inputs changed before publication".into(),
        ));
    }
    Ok(history)
}

pub(crate) fn planned_history(
    project: &Project,
    ledger: &crate::review::Ledger,
) -> Result<History, CoreError> {
    planned_history_from(project, ledger, None)
}
pub(crate) fn planned_history_from(
    project: &Project,
    ledger: &crate::review::Ledger,
    previous: Option<&History>,
) -> Result<History, CoreError> {
    let (expected, remaining) = replay_inputs_from(project, previous)?;
    let encoded = toml::to_string(ledger).map_err(|e| CoreError::Refused(e.to_string()))?;
    if encoded.len() > remaining.min(32 * 1024 * 1024) {
        return Err(CoreError::Refused(
            "execution history would exceed its replay budget".into(),
        ));
    }
    if ledger.status != crate::review::ReviewStatus::Accepted
        || ledger.frozen_inputs.as_ref() != Some(&expected)
        || ledger.frozen_outputs.is_empty()
    {
        return Err(CoreError::Refused(
            "accepted write does not follow the reviewed execution history".into(),
        ));
    }
    let plan = project
        .state
        .review
        .get(crate::sprint0::PLAN)
        .ok_or_else(|| CoreError::Refused("missing accepted plan".into()))?;
    let mut history = match previous {
        Some(h) => h.clone(),
        None => History::load(&project.root, &plan.run_id)?,
    };
    if history.runs.len() >= 4096 || history.runs.contains(&ledger.run_id) {
        return Err(CoreError::Refused(
            "execution transition is duplicated or history is full".into(),
        ));
    }
    history.runs.push(ledger.run_id.clone());
    Ok(history)
}
impl StageInputs {
    pub fn capture(project: &Project) -> Result<Self, CoreError> {
        Ok(Self {
            design: DesignInputs::capture(project)?,
            files: source_files(&project.root)?,
        })
    }
    pub fn matches_fresh(&self, root: &Path) -> bool {
        Project::load(root)
            .and_then(|p| Self::capture(&p))
            .is_ok_and(|now| now == *self)
    }
    /// Verify the actual result of our accepted writes. Every other observed
    /// input must remain identical; an outside edit is never adopted here.
    pub fn after_write(
        &self,
        root: &Path,
        files: &[crate::code_loop::CodeFile],
    ) -> Result<Self, CoreError> {
        let now = Self::capture(&Project::load(root)?)?;
        let mut expected = self.clone();
        for file in files {
            let mode = self
                .files
                .get(&file.path)
                .and_then(|v| v.rsplit_once(':'))
                .map_or("0", |(_, mode)| mode);
            expected.files.insert(
                file.path.clone(),
                format!(
                    "{}:{mode}",
                    crate::hash::sha256_hex(file.content.as_bytes())
                ),
            );
        }
        if expected != now {
            return Err(CoreError::Refused("inputs changed while accepted files were being written; completion was not recorded".into()));
        }
        Ok(expected)
    }
    /// Only a recorded, accepted test revision can advance a suspended code
    /// review's test inputs. Every design, policy and non-test baseline stays
    /// pinned; this is not permission to rebase an old review onto current files.
    pub fn advance_tests(
        &mut self,
        project: &Project,
        task: &str,
        state: &crate::code_loop::TaskState,
    ) -> Result<(), CoreError> {
        let Some(run) = &state.test_run else {
            return Ok(());
        };
        let ledger = crate::review::load_ledger(&project.root, run)?;
        if ledger.status != crate::review::ReviewStatus::Accepted
            || ledger.scope != format!("code:{task}:tests")
            || ledger
                .frozen_inputs
                .as_ref()
                .is_none_or(|w| w.design != self.design)
        {
            return Ok(());
        }
        let current = source_files(&project.root)?;
        let Some(revision) = ledger.frozen_inputs.as_ref() else {
            return Ok(());
        };
        let allowed: std::collections::BTreeSet<_> = ledger
            .frozen_hashes
            .keys()
            .filter(|path| {
                crate::code_loop::test_file(path)
                    && state.frozen_hashes.get(*path) == ledger.frozen_hashes.get(*path)
            })
            .cloned()
            .collect();
        // The accepted test revision must start from our exact baseline except
        // for earlier accepted test revisions. It cannot authorize unrelated edits.
        let unchanged = |files: &BTreeMap<String, String>| {
            files
                .iter()
                .filter(|(p, _)| !allowed.contains(*p))
                .map(|(p, h)| (p.clone(), h.clone()))
                .collect::<BTreeMap<_, _>>()
        };
        if unchanged(&self.files) != unchanged(&revision.files)
            || unchanged(&self.files) != unchanged(&current)
        {
            return Ok(());
        }
        for (path, expected) in &ledger.frozen_hashes {
            if allowed.contains(path)
                && ledger.frozen_outputs.get(path).is_some_and(|recorded| {
                    recorded.starts_with(&format!("{expected}:"))
                        && current.get(path) == Some(recorded)
                })
                && let Some(actual) = ledger.frozen_outputs.get(path)
            {
                self.files.insert(path.clone(), actual.clone());
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TaskInputs {
    pub design: DesignInputs,
    pub files: BTreeMap<String, String>,
}
impl TaskInputs {
    pub fn capture(project: &Project, id: &str) -> Result<Self, CoreError> {
        let plan = plan::AcceptedPlan::sprint0(project)?;
        let task = plan.task(id)?;
        Self::capture_for(project, &task)
    }
    pub(crate) fn capture_for(
        project: &Project,
        task: &plan::TaskRef<'_>,
    ) -> Result<Self, CoreError> {
        if !task.belongs_to(project) {
            return Err(CoreError::Refused(
                "task authority belongs to another project snapshot".into(),
            ));
        }
        let design = task.original_inputs().design.clone();
        let current = task.inputs().files.clone();
        for path in std::iter::once(task.path().to_string())
            .chain(task.card().context_files.clone())
            .chain(
                task.card()
                    .files
                    .iter()
                    .map(|p| p.strip_prefix("new:").unwrap_or(p).to_string()),
            )
        {
            if !current.contains_key(&path)
                && crate::fsio::read_project(&project.root, &path, 32 * 1024 * 1024)?.is_some()
            {
                return Err(CoreError::Refused(format!(
                    "declared task input {path} is outside plan {}'s witnessed source population",
                    task.run()
                )));
            }
        }
        Ok(Self {
            design,
            files: current,
        })
    }
    pub fn matches(&self, project: &Project, id: &str) -> bool {
        Self::capture(project, id).is_ok_and(|now| now == *self)
    }
    pub(crate) fn matches_for(&self, project: &Project, task: &plan::TaskRef<'_>) -> bool {
        Self::capture_for(project, task).is_ok_and(|now| now == *self)
    }
}

pub fn execution_scope(scope: &str) -> bool {
    scope == "sprint0" || scope == crate::sprint0::proposal::SCOPE || scope.starts_with("code:")
}

/// A feature draft needs current design/workspace witnesses without acquiring
/// Sprint 0 plan or code-execution authority.
pub fn requires_frozen_inputs(kind: &str, scope: &str) -> Result<bool, CoreError> {
    if let Some(rest) = scope.strip_prefix("feature-guard-applicability:") {
        let mut parts = rest.split('/');
        let story = parts.next().unwrap_or_default();
        let pair = parts.next().unwrap_or_default();
        let guard = parts.next().unwrap_or_default();
        if !matches!(
            kind,
            "feature_guard_applicability" | "feature_question_unit"
        ) || !crate::planning::numbered(story, "STORY-")
            || !crate::knowledge::catalogue::valid_sha256(pair)
            || guard.is_empty()
            || guard.len() > 64
            || !guard.as_bytes()[0].is_ascii_lowercase()
            || !guard
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || parts.next().is_some()
        {
            return Err(CoreError::Refused(
                "invalid guard applicability or nested-question kind/scope".into(),
            ));
        }
        return Ok(true);
    }
    if kind == "feature_guard_applicability" {
        return Err(CoreError::Refused(
            "guard applicability requires its exact source-bound scope".into(),
        ));
    }
    if let Some(rest) = scope.strip_prefix("feature-skill-applicability:") {
        let mut parts = rest.split('/');
        let story = parts.next().unwrap_or_default();
        let pair = parts.next().unwrap_or_default();
        let skill = parts.next().unwrap_or_default();
        if !matches!(
            kind,
            "feature_skill_applicability" | "feature_question_unit"
        ) || !crate::planning::numbered(story, "STORY-")
            || !crate::knowledge::catalogue::valid_sha256(pair)
            || skill.is_empty()
            || skill.len() > 64
            || !skill.as_bytes()[0].is_ascii_lowercase()
            || !skill
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || parts.next().is_some()
        {
            return Err(CoreError::Refused(
                "invalid skill applicability or nested-question kind/scope".into(),
            ));
        }
        return Ok(true);
    }
    if kind == "feature_skill_applicability" {
        return Err(CoreError::Refused(
            "skill applicability requires its exact source-bound scope".into(),
        ));
    }
    if let Some(story) = scope.strip_prefix("feature-assurance-classification:") {
        if !matches!(
            kind,
            "feature_assurance_classification" | "feature_question_unit"
        ) || !crate::planning::numbered(story, "STORY-")
        {
            return Err(CoreError::Refused(
                "invalid classification or nested-question review kind or scope".into(),
            ));
        }
        return Ok(true);
    }
    if matches!(
        kind,
        "feature_assurance_classification" | "feature_question_unit"
    ) {
        return Err(CoreError::Refused(
            "classification and nested-question reviews require a canonical story scope".into(),
        ));
    }
    if let Some(story) = scope.strip_prefix("feature-assurance:") {
        if kind != "feature_assurance" || !crate::planning::numbered(story, "STORY-") {
            return Err(CoreError::Refused(
                "invalid feature-assurance review kind or scope".into(),
            ));
        }
        return Ok(true);
    }
    if kind == "feature_assurance" {
        return Err(CoreError::Refused(
            "feature-assurance reviews require a canonical story scope".into(),
        ));
    }
    if let Some(story) = scope.strip_prefix("feature-tasks:") {
        if kind != "feature_tasks" || !crate::planning::numbered(story, "STORY-") {
            return Err(CoreError::Refused(
                "invalid feature-task review kind or scope".into(),
            ));
        }
        return Ok(true);
    }
    if kind == "feature_tasks" {
        return Err(CoreError::Refused(
            "feature-task reviews require a canonical story scope".into(),
        ));
    }
    if let Some(story) = scope.strip_prefix("feature-design:") {
        if kind != "feature_design" || !crate::planning::numbered(story, "STORY-") {
            return Err(CoreError::Refused(
                "invalid feature-design review kind or scope".into(),
            ));
        }
        return Ok(true);
    }
    if kind == "feature_design" {
        return Err(CoreError::Refused(
            "feature-design reviews require a canonical story scope".into(),
        ));
    }
    Ok(execution_scope(scope))
}

pub fn require_current(ledger: &crate::review::Ledger, root: &Path) -> Result<(), CoreError> {
    #[cfg(unix)]
    if !ledger.publication_inputs.is_empty() {
        publication::require_metadata(root, &ledger.publication_inputs)?;
    } else if !ledger.metadata_inputs.is_empty() {
        publication::require_metadata(root, &ledger.metadata_inputs)?;
    }
    if requires_frozen_inputs(&ledger.kind, &ledger.scope)?
        && ledger
            .frozen_inputs
            .as_ref()
            .is_none_or(|w| !w.matches_fresh(root))
    {
        return Err(CoreError::Refused(
            "review inputs changed or have no recorded version witness; no candidate was applied"
                .into(),
        ));
    }
    Ok(())
}

#[cfg(not(unix))]
fn source_files(_: &Path) -> Result<BTreeMap<String, String>, CoreError> {
    Err(CoreError::Refused(
        "execution witnesses require a supported Unix platform".into(),
    ))
}

#[cfg(unix)]
fn source_files(root: &Path) -> Result<BTreeMap<String, String>, CoreError> {
    use rustix::fd::OwnedFd;
    use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, openat};
    use sha2::{Digest, Sha256};
    use std::{fs::File, io::Read, os::unix::fs::PermissionsExt};
    fn failure(message: impl Into<String>) -> CoreError {
        CoreError::Refused(format!("execution input snapshot: {}", message.into()))
    }
    fn io(e: impl std::fmt::Display) -> CoreError {
        failure(e.to_string())
    }
    struct Walk {
        files: BTreeMap<String, String>,
        nodes: usize,
        bytes: u64,
    }
    fn walk(fd: &OwnedFd, base: &str, depth: usize, seen: &mut Walk) -> Result<(), CoreError> {
        if depth > 32 {
            return Err(failure("directory depth exceeds its budget"));
        }
        let mut names = Vec::new();
        for entry in Dir::read_from(fd).map_err(io)? {
            let entry = entry.map_err(io)?;
            let name = entry.file_name().to_str().map_err(io)?;
            if matches!(name, "." | "..") {
                continue;
            }
            seen.nodes += 1;
            if seen.nodes > 20_000 {
                return Err(failure("entry count exceeds its budget"));
            }
            if crate::project::IGNORED_DIRS.contains(&name)
                || matches!(
                    name,
                    ".pnpm-store" | ".venv" | "__pycache__" | ".pytest_cache"
                )
            {
                continue;
            }
            let rel = if base.is_empty() {
                name.to_string()
            } else {
                format!("{base}/{name}")
            };
            if rel == "docs/reports" || rel.starts_with("docs/reports/") {
                continue;
            }
            if rel.len() > 2048 || name.contains('\\') || name.chars().any(char::is_control) {
                return Err(failure("invalid input path"));
            }
            names.push((name.to_string(), rel));
        }
        names.sort();
        for (name, rel) in names {
            let stat =
                rustix::fs::statat(fd, name.as_str(), AtFlags::SYMLINK_NOFOLLOW).map_err(io)?;
            let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
            match FileType::from_raw_mode(stat.st_mode) {
                FileType::Directory => {
                    let child = openat(fd, name.as_str(), flags | OFlags::DIRECTORY, Mode::empty())
                        .map_err(io)?;
                    walk(&child, &rel, depth + 1, seen)?;
                }
                FileType::RegularFile => {
                    let file =
                        File::from(openat(fd, name.as_str(), flags, Mode::empty()).map_err(io)?);
                    let before = file.metadata().map_err(io)?;
                    if !before.is_file() {
                        return Err(failure("input changed into a special file"));
                    }
                    let mut hash = Sha256::new();
                    let mut config = (rel == "qboot.toml").then(Vec::new);
                    let mut count = 0u64;
                    let mut reader = &file;
                    let mut buffer = [0u8; 32_768];
                    loop {
                        let n = reader.read(&mut buffer).map_err(io)?;
                        if n == 0 {
                            break;
                        }
                        seen.bytes = seen.bytes.saturating_add(n as u64);
                        count += n as u64;
                        if seen.bytes > 256 * 1024 * 1024 {
                            return Err(failure("input bytes exceed their budget"));
                        }
                        hash.update(&buffer[..n]);
                        if let Some(config) = &mut config {
                            if config.len() + n > 1024 * 1024 {
                                return Err(failure("project configuration exceeds its budget"));
                            }
                            config.extend_from_slice(&buffer[..n]);
                        }
                    }
                    let after = file.metadata().map_err(io)?;
                    if count != before.len()
                        || before.len() != after.len()
                        || before.modified().map_err(io)? != after.modified().map_err(io)?
                        || before.permissions().mode() != after.permissions().mode()
                    {
                        return Err(failure("an input changed while reading it"));
                    }
                    let digest = if let Some(bytes) = config {
                        let text = String::from_utf8(bytes).map_err(io)?;
                        let mut table: toml::Table = text.parse().map_err(io)?;
                        if let Some(planning) = table
                            .get_mut("planning")
                            .and_then(toml::Value::as_table_mut)
                        {
                            planning.remove("run_code_loop");
                            if planning.is_empty() {
                                table.remove("planning");
                            }
                        }
                        crate::hash::sha256_hex(&serde_json::to_vec(&table).map_err(io)?)
                    } else {
                        hex::encode(hash.finalize())
                    };
                    seen.files.insert(
                        rel,
                        format!("{}:{:o}", digest, before.permissions().mode() & 0o111),
                    );
                }
                _ => return Err(failure(format!("{rel} is a link or special file"))),
            }
        }
        Ok(())
    }
    let fd = rustix::fs::open(
        root,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(io)?;
    let mut seen = Walk {
        files: BTreeMap::new(),
        nodes: 0,
        bytes: 0,
    };
    walk(&fd, "", 0, &mut seen)?;
    Ok(seen.files)
}
