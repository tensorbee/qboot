//! Engine-only lossless selected-value presentation, with no approval authority.
use serde_json::Value;

pub(super) fn render(candidate: &Value, field: &str) -> Result<Value, String> {
    let _ = (candidate, field);
    Err("selected-value presentation is not implemented".into())
}
