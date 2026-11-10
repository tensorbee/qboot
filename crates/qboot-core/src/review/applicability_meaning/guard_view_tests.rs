//! Frozen consumer controls for a Qwen-produced presentation helper.
#![allow(clippy::unwrap_used)]
use super::guard_view::render;
use serde_json::{Value, json};
fn candidate() -> Value {
    let value: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../qboot-testkit/fixtures/feature_tasks/guard-proposition-candidate.json"
    )))
    .unwrap();
    value["candidate"].clone()
}
#[test]
fn every_selected_value_and_other_field_roundtrips_without_interpretation() {
    let mut original = candidate();
    original["applicability"] = "not_applicable".into();
    original["traces"] = json!([]);
    original["selected_value"] = "shadow data must not replace the real enum".into();
    original["future"] =
        json!({"unicode":"café 👩🏽‍💻\r\n", "selected_field":"/wrong", "large": "界".repeat(10_000)});
    for field in ["/applicability", "/traces", "/reason", "/citations"] {
        let before = original.clone();
        let view = render(&original, field).unwrap();
        assert_eq!(view.as_object().unwrap().len(), 3);
        assert_eq!(view["selected_field"], field);
        assert_eq!(&view["selected_value"], original.pointer(field).unwrap());
        let key = field.strip_prefix('/').unwrap();
        let mut restored = view["other_fields"].as_object().unwrap().clone();
        assert!(
            restored
                .insert(key.into(), view["selected_value"].clone())
                .is_none()
        );
        assert_eq!(Value::Object(restored), original);
        assert_eq!(original, before);
    }
    original["reason"] = Value::Null;
    assert_eq!(
        render(&original, "/reason").unwrap()["selected_value"],
        Value::Null
    );
}
#[test]
fn unknown_nested_missing_or_nonobject_selection_refuses_without_mutation() {
    let original = candidate();
    for field in [
        "applicability",
        "",
        "/guard_id",
        "/citations/0",
        "/other",
        "/reason~1x",
    ] {
        assert!(render(&original, field).is_err(), "{field}");
    }
    for bad in [
        Value::Null,
        json!([]),
        json!("text"),
        json!({"reason":"only one field"}),
    ] {
        let before = bad.clone();
        assert!(render(&bad, "/applicability").is_err());
        assert_eq!(bad, before);
    }
}
