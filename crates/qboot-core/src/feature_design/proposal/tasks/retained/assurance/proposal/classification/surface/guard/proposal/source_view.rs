//! Checked source-frame preparation; runtime integration remains gated.
use serde_json::{Map, Value, json};
#[cfg(test)]
mod binding_tests;
mod catalogue;
mod framing;
use catalogue::Catalogue;
#[cfg(test)]
mod id_tests;
#[cfg(test)]
mod reference_tests;
#[cfg(test)]
mod tests;

const LIMIT: usize = 256 * 1024;
const GROUPS: &[&str] = &[
    "approved_documents",
    "assurance_registries",
    "guidance",
    "manifest_declarations",
    "repository_sources",
];
const REFERENCE: &str = "engine_source_blocks";
fn invalid(message: &str) -> String {
    format!("guard meaning source view: {message}")
}
fn object(value: &mut Value) -> Result<&mut Map<String, Value>, String> {
    value
        .as_object_mut()
        .ok_or_else(|| invalid("expected an original source object"))
}
fn verify(path: &str, hash: &str, text: &str) -> Result<(), String> {
    crate::fsio::confined::validate_relative_path(path).map_err(|e| invalid(&e.to_string()))?;
    if crate::hash::sha256_hex(text.as_bytes()) != hash {
        return Err(invalid("original source text and version hash differ"));
    }
    Ok(())
}
fn source_text(
    row: &mut Map<String, Value>,
    identity: Value,
    texts: &mut Catalogue,
) -> Result<(), String> {
    if row.contains_key(REFERENCE) || row.contains_key("engine_text_block") {
        return Err(invalid(
            "original source collides with the engine reference",
        ));
    }
    let text = row
        .remove("text")
        .and_then(|v| v.as_str().map(str::to_owned))
        .ok_or_else(|| invalid("original source text is missing or not UTF-8 text"))?;
    let ids = texts.add(identity, text)?;
    row.insert(REFERENCE.into(), json!(ids));
    Ok(())
}
fn document(row: &mut Value, texts: &mut Catalogue) -> Result<(), String> {
    let row = object(row)?;
    let path = row.get("path").and_then(Value::as_str);
    let hash = row.get("sha256").and_then(Value::as_str);
    let text = row.get("text").and_then(Value::as_str);
    if !matches!(
        row.get("basis").and_then(Value::as_str),
        Some("approved" | "observed")
    ) {
        return Err(invalid("original source basis is unknown"));
    }
    match (path, hash, text) {
        (Some(path), Some(hash), Some(text)) => verify(path, hash, text)?,
        _ => {
            return Err(invalid(
                "original source identity or complete text is missing",
            ));
        }
    }
    let identity = json!({"path":row["path"],"sha256":row["sha256"],"basis":row["basis"]});
    source_text(row, identity, texts)
}
fn skill(row: &mut Value, texts: &mut Catalogue) -> Result<(), String> {
    let row = object(row)?;
    match (
        row.get("definition").and_then(|v| v["path"].as_str()),
        row.get("definition").and_then(|v| v["sha256"].as_str()),
        row.get("text").and_then(Value::as_str),
    ) {
        (Some(path), Some(hash), Some(text)) => verify(path, hash, text)?,
        _ => {
            return Err(invalid(
                "observed skill identity or complete text is missing",
            ));
        }
    }
    let identity = json!({"path":row["definition"]["path"],"sha256":row["definition"]["sha256"],"basis":"observed"});
    source_text(row, identity, texts)
}
fn unframed_source(value: &Value) -> bool {
    match value {
        Value::Object(row) => {
            (row.contains_key("path")
                && row.contains_key("sha256")
                && row.contains_key("basis")
                && row.contains_key("text"))
                || row.values().any(unframed_source)
        }
        Value::Array(rows) => rows.iter().any(unframed_source),
        _ => false,
    }
}
/// Preserve every input value. Only two known duplicate engine protocol labels
/// are omitted from text and fixed by this version; all originals remain held.
fn prepare(original: &Value) -> Result<(Value, Value, Catalogue), String> {
    let original_json = serde_json::to_string(original).map_err(|e| invalid(&e.to_string()))?;
    if original_json.len() > LIMIT {
        return Err(invalid("complete original inputs exceed the byte bound"));
    }
    let mut packet = original.clone();
    let root = object(&mut packet)?;
    if root.remove("protocol") != Some(json!("qboot-guard-applicability-inputs-v1")) {
        return Err(invalid("unsupported original guard protocol"));
    }
    let inputs = object(
        root.get_mut("inputs")
            .ok_or_else(|| invalid("missing inputs"))?,
    )?;
    if inputs.remove("protocol") != Some(json!("qboot-assurance-model-inputs-v3")) {
        return Err(invalid("unsupported original input protocol"));
    }
    let guards = inputs
        .remove("guards")
        .filter(Value::is_array)
        .ok_or_else(|| invalid("missing original guard observations"))?;
    let mut texts = Catalogue::default();
    let sources = object(
        inputs
            .get_mut("feature_sources")
            .ok_or_else(|| invalid("missing source corpus"))?,
    )?;
    for group in GROUPS {
        if let Some(rows) = sources.get_mut(*group) {
            for row in rows
                .as_array_mut()
                .ok_or_else(|| invalid("source group is not an array"))?
            {
                document(row, &mut texts)?;
            }
        }
    }
    let story = sources
        .remove("approved_story")
        .filter(Value::is_string)
        .ok_or_else(|| invalid("complete original approved story is missing"))?;
    let story_source = sources
        .get_mut("approved_story_source")
        .ok_or_else(|| invalid("approved story identity is missing"))?;
    if story_source["basis"] != "approved" || story_source.get("text").is_some() {
        return Err(invalid(
            "approved story identity has an invalid basis or text collision",
        ));
    }
    object(story_source)?.insert("text".into(), story);
    document(story_source, &mut texts)?;
    let skills = inputs
        .get_mut("skills")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("missing original skill observations"))?;
    for row in skills {
        skill(row, &mut texts)?;
    }
    if unframed_source(&packet) || unframed_source(&guards) {
        return Err(invalid(
            "an unsupported citation-ready source shape remains",
        ));
    }
    Ok((packet, guards, texts))
}
pub(super) fn render(original: &Value) -> Result<String, String> {
    let (packet, guards, catalogue) = prepare(original)?;
    let packet_json = serde_json::to_string(&packet).map_err(|e| invalid(&e.to_string()))?;
    let guard_json = serde_json::to_string(&guards).map_err(|e| invalid(&e.to_string()))?;
    let texts: Vec<_> = catalogue.parts.iter().map(|p| p.text.clone()).collect();
    let frame = framing::encode(&packet_json, &guard_json, &texts);
    if frame.len() > LIMIT {
        return Err(invalid(
            "complete rendered source view exceeds the byte bound",
        ));
    }
    Ok(frame)
}

/// Resolve only original-corpus spans; no model source identity or quote fields.
pub(super) fn resolve(original: &Value, response: &Value) -> Result<Vec<Value>, String> {
    prepare(original)?.2.resolve(response)
}
