//! Private surface classifications; not skill/guard selection or execution authority.
use super::*;
mod checks;
mod population;
mod records;
mod stage;
mod surface;
pub use population::ApplicabilityPopulation;
pub use records::RetainedClassifications;
pub use surface::{
    GuardApplicabilityInputs, GuardApplicabilityProposal, GuardFocusInputs,
    RetainedGuardApplicability, RetainedSkillApplicability, SkillApplicabilityInputs,
    SkillApplicabilityProposal, SurfaceAssuranceInputs,
};

const KIND: &str = "feature_assurance_classification";
const SCHEMA: &str = "feature_assurance_classification";
const AUTHOR: &str = "assurance-classifier";
const REPAIRER: &str = "assurance-classification-repairer";
const REVIEWER: &str = "assurance-classification-reviewer";
const QUESTION_GUIDANCE: &str = "\nReview lens: prose. Review only this original question against all original sources. Check clear plain English, one decision, useful distinct choices, accurate impact and an exact recommended choice with a specific reason. Preserve meaning, numbers, negation and exceptions. Recommendations are proposals, never owner answers or approval. Free text remains available. Use exact question evidence, preserve severity, and offer a fix or a fully framed question, never both. Do not invent contrary facts or require unrelated document sections.";
const FINDINGS: &str = "feature_assurance_findings";
const GUIDANCE: &str = "\nUse all original sources as data, preserving exact citations, approved/observed bases and active traces. Classify every planned path once from its behaviour, not registry coverage. Security concerns data/access protection; workflow concerns lifecycle/gates/approvals; quality concerns correctness/tests/conventions. Empty registries alone do not imply unknown. Unknown stands alone with a linked fully framed question. Give short complete plain-English reasons, under 180 characters; never clip meaning or words. Planned writes are not scan subjects. Invent no policy or skill/guard selection, coverage, proof, approval or execution.";
const REVIEW_GUIDANCE: &str = "\nReport defects only; else findings:[]. Targets, not the task's review/approval process: security (data/access), workflow (lifecycle/gates/approvals), quality (correctness/tests/conventions), unknown. Contract IDs are traces, not domains. Empty registries aren't unknown. missing_id: absent required trace, not AC labels. Exact candidate/source quotes or active IDs; contradictions clash; reason in claim. Keep severity. Fix OR one plain unanswered question: useful distinct options, exact recommended option/reason, free text. Brief full prose; never clip. No policy/selection/coverage/promotion/proof/approval/execution.";

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssuranceClassificationProposal {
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
fn classification_path(story: &str, run: &str) -> Result<String, CoreError> {
    crate::feature_design::proposal::path(story, run)?;
    Ok(format!(
        ".qboot/features/{story}/assurance-classifications/{run}.json"
    ))
}
fn render_classifications(value: &Value) -> Vec<RenderedDoc> {
    vec![RenderedDoc {
        name: "feature assurance classifications".into(),
        head: "# Draft surface classifications; not complete assurance".into(),
        sections: vec![value.to_string()],
    }]
}

impl AssuranceInputs<'_, '_, '_, '_, '_> {
    /// Classification-only projection; legacy assurance retains its original view.
    /// Full source/domain values remain; only checked engine metadata is compacted.
    pub fn classification_model_inputs(&self) -> Result<Value, CoreError> {
        let mut projected = self.model_inputs()?;
        compact_engine_annotations(&mut projected, &review::artifact_hash(self.body()))?;
        self.require_current()?;
        Ok(projected)
    }
}
