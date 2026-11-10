//! One observed guard's relevance proposal; source identity is not coverage.
use super::*;
mod records;
mod source_view;
mod stage;
pub use records::{GuardApplicabilityProposal, RetainedGuardApplicability};
const RECORD_BYTES: usize = 4 * 1024 * 1024;
const KIND: &str = "feature_guard_applicability";
const SCHEMA: &str = "feature_guard_applicability";
const AUTHOR: &str = "assurance-guard-planner";
const REVIEWER: &str = "assurance-guard-reviewer";
const REPAIRER: &str = "assurance-guard-repairer";
const QUESTIONS: &str = "assurance-guard-question-reviewer";
const PROJECTOR: &str = "assurance-question-projector";
const FINDINGS: &str = "feature_assurance_findings";
const GUARD_FINDINGS: &str = "feature_guard_findings";
const LENSES: &[&str] = &["faithfulness", "gaps", "scope", "testability", "prose"];
#[derive(Serialize)]
struct ModelView<'a> {
    protocol: &'static str,
    inputs: &'a Value,
    focus: &'a Value,
    guard_id: &'a str,
    definition_sha256: &'a str,
}
pub struct GuardApplicabilityInputs<
    'surface,
    'classified,
    'inputs,
    'tasks,
    'design,
    'packet,
    'story,
    'project,
> {
    surface: &'surface SurfaceAssuranceInputs<
        'classified,
        'inputs,
        'tasks,
        'design,
        'packet,
        'story,
        'project,
    >,
    focus: GuardFocusInputs<
        'surface,
        'classified,
        'inputs,
        'tasks,
        'design,
        'packet,
        'story,
        'project,
    >,
    model_inputs: Value,
    tokens: u32,
}
impl<'classified, 'inputs, 'tasks, 'design, 'packet, 'story, 'project>
    SurfaceAssuranceInputs<'classified, 'inputs, 'tasks, 'design, 'packet, 'story, 'project>
{
    pub fn guard_applicability_inputs<'surface>(
        &'surface self,
        guard_id: &str,
        token_budget: u32,
    ) -> Result<
        GuardApplicabilityInputs<
            'surface,
            'classified,
            'inputs,
            'tasks,
            'design,
            'packet,
            'story,
            'project,
        >,
        CoreError,
    > {
        let focus = self.guard_focus_inputs(guard_id, token_budget)?;
        let body = focus.body();
        let (model_inputs, tokens) = bounded_json(
            &ModelView {
                protocol: "qboot-guard-applicability-inputs-v1",
                inputs: &body["inputs"],
                focus: &body["focus"],
                guard_id: text(&body["guard_focus"], "id"),
                definition_sha256: text(&body["guard_focus"], "definition_sha256"),
            },
            token_budget,
        )?;
        if model_inputs["inputs"] != body["inputs"]
            || model_inputs["focus"] != body["focus"]
            || model_inputs["guard_id"] != body["guard_focus"]["id"]
            || model_inputs["definition_sha256"] != body["guard_focus"]["definition_sha256"]
        {
            return Err(fail("guard model view lost original values"));
        }
        focus.require_current()?;
        Ok(GuardApplicabilityInputs {
            surface: self,
            focus,
            model_inputs,
            tokens,
        })
    }
}
impl GuardApplicabilityInputs<'_, '_, '_, '_, '_, '_, '_, '_> {
    pub fn body(&self) -> &Value {
        self.focus.body()
    }
    pub fn model_inputs(&self) -> &Value {
        &self.model_inputs
    }
    /// Packet estimate only; each complete model request has its own hard bound.
    pub fn tokens(&self) -> u32 {
        self.tokens
    }
    pub fn require_current(&self) -> Result<(), CoreError> {
        self.focus.require_current()
    }
    pub fn check(&self, value: &Value) -> Vec<SemanticIssue> {
        self.focus.check(value)
    }
    fn assurance(&self) -> &AssuranceInputs<'_, '_, '_, '_, '_> {
        self.surface.parent.assurance_inputs()
    }
    fn project(&self) -> &crate::project::Project {
        self.assurance().tasks.design.packet.owner().project
    }
    fn story(&self) -> &str {
        &self.assurance().tasks.design.packet.owner().id
    }
    fn id(&self) -> &str {
        text(&self.body()["guard_focus"], "id")
    }
    fn pair_hash(&self) -> String {
        review::artifact_hash(&serde_json::json!([
            self.body()["focus"]["task_key"],
            self.body()["focus"]["path"]
        ]))
    }
    fn scope(&self) -> String {
        format!(
            "feature-guard-applicability:{}/{}/{}",
            self.story(),
            self.pair_hash(),
            self.id()
        )
    }
    fn record_path(&self, run: &str) -> Result<String, CoreError> {
        crate::feature_design::proposal::path(self.story(), run)?;
        if !valid_guard_id(self.id()) {
            return Err(fail("guard identity is not canonical"));
        }
        Ok(format!(
            ".qboot/features/{}/guard-applicability/{}/{}/{run}.json",
            self.story(),
            self.pair_hash(),
            self.id()
        ))
    }
}
fn valid_guard_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 64
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}
