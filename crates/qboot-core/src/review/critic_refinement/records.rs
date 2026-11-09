//! Reconstruct logical evidence from the original and actual field responses.
use super::*;

pub(in crate::review) fn replay(
    lens: &str,
    original_call: &str,
    original: &Value,
    artifact: &Value,
    context: &EvidenceContext,
    record: &CriticRefinement,
) -> Result<Value, CoreError> {
    let fail = || {
        CoreError::Refused("critic refinement bindings, original limits or evidence differ".into())
    };
    if record.fields.is_empty()
        || record.fields.len() > 32
        || record.output_limit == 0
        || record.original_attempts == 0
        || record.original_attempts > record.output_limit
        || record.original_transport_retries > record.transport_limit
        || original["lens"].as_str() != Some(lens)
        || schemas()?
            .validate(FINDINGS, original)
            .is_none_or(|issues| !issues.is_empty())
    {
        return Err(fail());
    }
    let mut calls = std::collections::BTreeSet::from([original_call]);
    let mut used_outputs = record.original_attempts;
    let mut used_transport = record.original_transport_retries;
    let mut logical = original.clone();
    for field in &record.fields {
        let remaining = remaining_budget(
            AttemptBudget {
                output_attempts: NonZeroU8::new(record.output_limit).ok_or_else(fail)?,
                transport_retries: record.transport_limit,
            },
            used_outputs,
            used_transport,
        )?;
        let plan = edits::Plan::build(&logical, &admission(&logical, lens, context)?)?.first();
        if field.call_id.is_empty()
            || field.call_id.len() > 160
            || !calls.insert(&field.call_id)
            || field.role != ROLE
            || field.field_path != plan.path()?
            || field.prior_response_hash != super::super::artifact_hash(&logical)
            || field.artifact_hash != super::super::artifact_hash(artifact)
            || field.inputs_hash != FeatureCritic::input_hash(context)?
            || field.attempts == 0
            || field.attempts > remaining.output_attempts.get()
            || field.transport_retries > remaining.transport_retries
            || field.response_json.len() > 256 * 1024
            || field.plan_hash
                != super::super::artifact_hash(&serde_json::to_value(&plan).map_err(|_| fail())?)
            || field.packet_hash != packet_hash(lens, artifact, &logical, &plan, context)?
            || field.schema_hash
                != super::super::artifact_hash(schemas()?.bundled(SCHEMA).ok_or_else(fail)?)
        {
            return Err(fail());
        }
        let patch: Value = serde_json::from_str(&field.response_json).map_err(|_| fail())?;
        let canonical_patch = serde_json::to_string(&patch).map_err(|_| fail())?;
        if field.response_json != canonical_patch
            || field.response_hash != super::super::artifact_hash(&patch)
            || schemas()?
                .validate(SCHEMA, &patch)
                .is_none_or(|issues| !issues.is_empty())
            || patch.get("cannot_correct").is_some()
        {
            return Err(fail());
        }
        logical = apply_checked(&logical, &plan, &patch, lens, context)?;
        if field.logical_response_hash != super::super::artifact_hash(&logical) {
            return Err(fail());
        }
        used_outputs = used_outputs.checked_add(field.attempts).ok_or_else(fail)?;
        used_transport = used_transport
            .checked_add(field.transport_retries)
            .ok_or_else(fail)?;
    }
    if record.logical_response_hash != super::super::artifact_hash(&logical)
        || !admission(&logical, lens, context)?.is_empty()
    {
        return Err(fail());
    }
    Ok(logical)
}

pub(in crate::review) use replay as logical_response;

#[cfg(test)]
mod tests;
