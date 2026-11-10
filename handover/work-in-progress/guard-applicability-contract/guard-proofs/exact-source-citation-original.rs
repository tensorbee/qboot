//! Mechanical proposal checks; no review, proof or execution authority.
use super::*;
mod selection;
impl GuardFocusInputs<'_, '_, '_, '_, '_, '_, '_, '_> {
    fn guard(&self) -> &Value {
        &self.body["inputs"]["guards"][self.guard_index]
    }
    fn assurance(&self) -> &AssuranceInputs<'_, '_, '_, '_, '_> {
        self.parent.parent.assurance_inputs()
    }
    /// Checks the captured proposal only; freshness is a separate requirement.
    pub fn check(&self, value: &Value) -> Vec<SemanticIssue> {
        let mut issues = planning::artifacts::schema("feature_guard_applicability", value);
        if !issues.is_empty() {
            return issues;
        }
        issues.extend(selection::check_selection(
            value,
            &self.guard()["definition"],
            &self.body["guard_focus"]["definition_sha256"],
        ));
        let active = self.assurance().active_requirements();
        self.assurance()
            .traces(value, "/traces", &active, &mut issues);
        self.assurance()
            .citations(array(value, "citations"), "/citations", &mut issues);
        issues.extend(crate::operator_question::check_array(value, "questions"));
        issues
    }
}

#[cfg(test)]
mod diagnostics;
