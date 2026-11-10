//! Captured selection fields only. No provenance, review or authority.
use super::*;
pub(super) fn check_selection(
    value: &Value,
    definition: &Value,
    definition_hash: &Value,
) -> Vec<SemanticIssue> {
    let mut issues = Vec::new();
    if text(value, "guard_id") != text(definition, "id") {
        issues.push(issue("/guard_id", "guard_id must match the definition id."));
    }
    if value["definition_sha256"] != *definition_hash {
        issues.push(issue(
            "/definition_sha256",
            "definition_sha256 must match the supplied canonical definition hash.",
        ));
    }
    let status = text(value, "applicability");
    let traces = array(value, "traces");
    let questions = array(value, "questions");
    let reason = text(value, "reason");
    if reason.trim().is_empty() {
        issues.push(issue("/reason", "reason must contain non-whitespace text."));
    }
    let definition_traces = array(definition, "traces");
    for trace in traces {
        if !definition_traces.iter().any(|t| t == trace) {
            issues.push(issue(
                "/traces",
                "every candidate trace must appear in the definition traces.",
            ));
            break;
        }
    }
    match status {
        "applicable" => {
            if traces.is_empty() {
                issues.push(issue("/traces", "applicable requires nonempty traces."));
            }
            if !questions.is_empty() {
                issues.push(issue("/questions", "applicable requires zero questions."));
            }
        }
        "not_applicable" => {
            if !traces.is_empty() {
                issues.push(issue("/traces", "not_applicable requires zero traces."));
            }
            if !questions.is_empty() {
                issues.push(issue(
                    "/questions",
                    "not_applicable requires zero questions.",
                ));
            }
        }
        "uncertain" => {
            if !traces.is_empty() {
                issues.push(issue("/traces", "uncertain requires zero traces."));
            }
            if questions.len() != 1 {
                issues.push(issue(
                    "/questions",
                    "uncertain requires exactly one question.",
                ));
            }
        }
        _ => {
            issues.push(issue(
                "/applicability",
                "applicability must be applicable, not_applicable or uncertain.",
            ));
        }
    }
    issues
}
#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;
