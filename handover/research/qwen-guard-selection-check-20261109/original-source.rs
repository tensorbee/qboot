//! Captured selection fields only. No provenance, review or authority.
use super::*;
pub(super) fn check_selection(
    _value: &Value,
    _definition: &Value,
    _definition_hash: &Value,
) -> Vec<SemanticIssue> {
    Vec::new()
}
#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;
