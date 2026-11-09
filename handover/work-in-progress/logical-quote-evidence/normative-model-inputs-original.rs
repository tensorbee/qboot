//! Lossless task-call representation. Full original witnesses remain in the record.
use super::*;

pub(super) fn project(original: &Value, story: &str) -> Result<Value, CoreError> {
    let mut projected = original.clone();
    let corpus =
        crate::hash::sha256_hex(&serde_json::to_vec(original).map_err(|e| fail(e.to_string()))?);
    let sources = projected["sources"]
        .as_object_mut()
        .ok_or_else(|| fail("the complete feature source object is missing"))?;
    let index = sources
        .get("sources")
        .and_then(Value::as_array)
        .ok_or_else(|| fail("the original feature source index is missing"))?
        .clone();
    let approvals = sources
        .get("approved_versions")
        .and_then(Value::as_object)
        .ok_or_else(|| fail("the original approval witnesses are missing"))?;
    if approvals.values().any(|v| !v.is_string()) {
        return Err(fail("approval bookkeeping contains an unclassified value"));
    }
    sources.remove("approved_versions");
    sources.remove("sources");
    for field in [
        "approved_documents",
        "repository_sources",
        "manifest_declarations",
        "guidance",
        "assurance_registries",
    ] {
        let rows = sources
            .get_mut(field)
            .and_then(Value::as_array_mut)
            .ok_or_else(|| fail("a complete feature source population is missing"))?;
        for row in rows {
            let Some(text) = row["text"].as_str() else {
                continue;
            };
            let hash = crate::hash::sha256_hex(text.as_bytes());
            let path = row["path"]
                .as_str()
                .ok_or_else(|| fail("a visible source has no path"))?;
            if !index
                .iter()
                .any(|entry| entry["path"] == path && entry["sha256"] == hash)
            {
                return Err(fail("visible source and original version index differ"));
            }
            row["sha256"] = hash.into();
            row["basis"] = if field == "approved_documents" {
                "approved"
            } else {
                "observed"
            }
            .into();
        }
    }
    let path = planning::story_path(story);
    let text = sources
        .get("approved_story")
        .and_then(Value::as_str)
        .ok_or_else(|| fail("the complete approved story is missing"))?;
    let hash = crate::hash::sha256_hex(text.as_bytes());
    if !index
        .iter()
        .any(|entry| entry["path"] == path && entry["sha256"] == hash)
    {
        return Err(fail("approved story and original version index differ"));
    }
    sources.insert(
        "approved_story_source".into(),
        serde_json::json!({"path":path,"sha256":hash,"basis":"approved"}),
    );
    projected["original_inputs_sha256"] = corpus.into();
    Ok(projected)
}
