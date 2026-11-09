//! Unknown validation protocols must never look like successful validation.
use qboot_core::planning::artifacts::schema;
use serde_json::json;

#[test]
fn unknown_planning_schema_fails_closed_with_its_identity() {
    let name = "unregistered_planning_output";
    let issues = schema(name, &json!({"unchecked": true}));
    assert!(
        issues
            .iter()
            .any(|issue| issue.code == "planning.schema" && issue.message.contains(name)),
        "An unknown schema must produce an explicit validation failure, got {issues:?}"
    );
}

#[test]
fn known_planning_schemas_keep_validating_each_supplied_value() {
    for _ in 0..3 {
        assert!(
            schema(
                "feature_skill_findings",
                &json!({"lens":"prose","findings":[]})
            )
            .is_empty()
        );
        assert!(
            !schema(
                "feature_skill_findings",
                &json!({"lens":"prose","findings":[],"unchecked":true})
            )
            .is_empty()
        );
    }
}
