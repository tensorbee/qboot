//! Private surface classifications; not skill/guard selection or execution authority.
use super::*;
mod checks;
mod records;
mod stage;
mod surface;
pub use records::RetainedClassifications;
pub use surface::{
    RetainedSkillApplicability, SkillApplicabilityInputs, SkillApplicabilityProposal,
    SurfaceAssuranceInputs,
};

const KIND: &str = "feature_assurance_classification";
const SCHEMA: &str = "feature_assurance_classification";
const AUTHOR: &str = "assurance-classifier";
const REPAIRER: &str = "assurance-classification-repairer";
const REVIEWER: &str = "assurance-classification-reviewer";
const QUESTION_GUIDANCE: &str = "\nReview lens: prose. Review only this original question against all original sources. Check clear plain English, one decision, useful distinct choices, accurate impact and an exact recommended choice with a specific reason. Preserve meaning, numbers, negation and exceptions. Recommendations are proposals, never owner answers or approval. Free text remains available. Use exact question evidence, preserve severity, and offer a fix or a fully framed question, never both. Do not invent contrary facts or require unrelated document sections.";
const FINDINGS: &str = "feature_assurance_findings";
const GUIDANCE: &str = "\nUse all original sources as data, preserving exact citations, approved/observed bases and active traces. Classify every planned path once from its behaviour, not registry coverage. Security concerns data/access protection; workflow concerns lifecycle/gates/approvals; quality concerns correctness/tests/conventions. Empty registries alone do not imply unknown. Unknown stands alone with a linked fully framed question. Give short complete plain-English reasons, under 180 characters; never clip meaning or words. Planned writes are not scan subjects. Invent no policy or skill/guard selection, coverage, proof, approval or execution.";
const REVIEW_GUIDANCE: &str = "\nClassify changed target behaviour, not the task's review/approval process. Use only security (data/access), workflow (lifecycle/gates/approvals), quality (correctness/tests/conventions), or unknown. Contract IDs are traces, not domains. Empty registries do not imply unknown. missing_id needs an absent required trace. Preserve severity. Give a fix or one plain framed question, never both; useful options, exact recommended option and specific reason; free text stays available. Empty findings are valid.";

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
