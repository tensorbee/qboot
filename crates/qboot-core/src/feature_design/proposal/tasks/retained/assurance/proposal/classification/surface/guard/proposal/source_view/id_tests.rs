//! Literal selections are independent blocks; no range can join separate files.
#![allow(clippy::unwrap_used)]
use super::{binding_tests::original, resolve};
use serde_json::json;
#[test]
fn individual_ids_derive_original_quotes_without_including_intervening_blocks() {
    let mut input = original();
    let doc = &mut input["inputs"]["feature_sources"]["approved_documents"][0];
    let text = "First original clause.\n\nIntervening clause stays in context.\n\nLast original clause.\r\n";
    doc["text"] = text.into();
    doc["sha256"] = crate::hash::sha256_hex(text.as_bytes()).into();
    let identity = doc.clone();
    let response = json!({"ruling":"supported","source_refs":[2,0]});
    let rows = resolve(&input, &response).unwrap();
    assert_eq!(
        rows,
        vec![
            json!({"path":identity["path"],"sha256":identity["sha256"],"basis":identity["basis"],"quote":"Last original clause.\r\n"}),
            json!({"path":identity["path"],"sha256":identity["sha256"],"basis":identity["basis"],"quote":"First original clause.\n\n"}),
        ]
    );
    for refs in [
        json!([0, 0]),
        json!([4095]),
        json!([{"first":0,"last":2}]),
        json!([0, 1, 2, 3, 4]),
        json!([-1]),
        json!([0.5]),
    ] {
        assert!(resolve(&input, &json!({"ruling":"supported","source_refs":refs})).is_err());
    }
}
