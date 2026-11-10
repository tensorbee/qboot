//! Engine-only lossless selected-value presentation, with no approval authority.
use serde_json::Value;

pub(super) fn render(candidate: &Value, field: &str) -> Result<Value, String> {
    let key = match field.strip_prefix('/') {
        Some(k) if !k.is_empty() => k,
        _ => return Err(format!("invalid field: {field}")),
    };
    if !matches!(key, "applicability" | "traces" | "reason" | "citations") {
        return Err(format!("unknown field: {field}"));
    }
    let object = candidate
        .as_object()
        .ok_or_else(|| "candidate must be a JSON object".to_string())?;
    let selected_value = object
        .get(key)
        .ok_or_else(|| format!("missing field: {field}"))?
        .clone();
    let other_fields = object
        .iter()
        .filter(|(k, _)| k.as_str() != key)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect::<serde_json::Map<String, Value>>();
    Ok(serde_json::json!({
        "selected_field": field,
        "selected_value": selected_value,
        "other_fields": other_fields
    }))
}
