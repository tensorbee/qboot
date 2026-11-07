//! An audit decision belongs to one immutable retained subject. The mutable
//! cache is a lookup hint, never authority to substitute a different subject.
use super::*;

/// Publish a lookup hint only after its ledger is durably recorded. A failed
/// initial model call may leave an unreferenced subject, never a dangling index.
pub(super) fn publish_hint(
    engine: &Engine,
    path: &str,
    expected: Option<&crate::fsio::confined::Inspected>,
    bytes: &[u8],
) -> Result<(), CoreError> {
    let current = crate::fsio::confined::inspect(engine.root(), path, 32 * 1024 * 1024)?;
    if current
        .as_ref()
        .map(crate::execution::publication::metadata_token)
        != expected.map(crate::execution::publication::metadata_token)
    {
        return Err(refused(
            "audit cache pointer changed; outside edits were preserved",
        ));
    }
    if current.as_ref().is_some_and(|file| file.bytes == bytes) {
        return Ok(());
    }
    engine.write(path, bytes)
}

pub(super) fn subject_path(run: &str) -> String {
    format!(".qboot/review/{run}.audit.json")
}

pub(super) fn bound_subject(
    root: &std::path::Path,
    ledger: &Ledger,
) -> Result<AuditInput, CoreError> {
    let path = subject_path(&ledger.run_id);
    let expected = ledger.metadata_inputs.get(&path).ok_or_else(|| {
        refused("audit has no original subject witness; it cannot be adopted on resume or reuse")
    })?;
    let file = crate::fsio::confined::inspect(root, &path, 32 * 1024 * 1024)?
        .ok_or_else(|| refused("retained audit subject is missing"))?;
    if crate::execution::publication::metadata_token(&file) != *expected {
        return Err(refused(
            "retained audit subject changed; restore the original subject before resuming",
        ));
    }
    let input: AuditInput =
        serde_json::from_slice(&file.bytes).map_err(|e| refused(e.to_string()))?;
    if input.run_id != ledger.run_id {
        return Err(refused("retained audit subject belongs to a different run"));
    }
    Ok(input)
}

pub(super) fn check_ruling(
    value: &Value,
    expected: &Dispute,
    spec_text: &str,
) -> Vec<SemanticIssue> {
    let mut errors = crate::planning::artifacts::schema("test_audit", value);
    match serde_json::from_value::<Dispute>(value.clone()) {
        Ok(ruling) if ruling.test_name == expected.test_name && ruling.spec_ref == expected.spec_ref
            && matches!(ruling.ruling.as_deref(), Some("upheld" | "rejected")) => {
            if ruling.ruling.as_deref() == Some("upheld") && (ruling.spec_excerpt.trim().is_empty()
                || !crate::evidence::normalise(spec_text).contains(&crate::evidence::normalise(&ruling.spec_excerpt))) {
                errors.push(code_loop::issue("code.audit_excerpt", &expected.spec_ref,
                    "an upheld ruling must quote the cited specification verbatim"));
            }
        }
        _ => errors.push(code_loop::issue("code.audit", &expected.spec_ref, format!(
            "Return an explicit ruling (upheld or rejected) for test {} and specification {}. A repairer dispute without a ruling is not an audit decision.", expected.test_name, expected.spec_ref))),
    }
    errors
}
