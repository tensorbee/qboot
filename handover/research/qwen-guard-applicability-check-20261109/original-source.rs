//! Mechanical proposal checks; no review, proof or execution authority.
use super::*;
impl GuardFocusInputs<'_, '_, '_, '_, '_, '_, '_, '_> {
    fn guard(&self) -> &Value {
        &self.body["inputs"]["guards"][self.guard_index]
    }
    fn assurance(&self) -> &AssuranceInputs<'_, '_, '_, '_, '_> {
        self.parent.parent.assurance_inputs()
    }
    /// Checks the captured proposal only; freshness is a separate requirement.
    pub fn check(&self, value: &Value) -> Vec<SemanticIssue> {
        planning::artifacts::schema("feature_guard_applicability", value)
    }
}
