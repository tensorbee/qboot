+++
role = "assurance-guard-reviewer"
schema = "feature_guard_findings"
validator = "feature_guard_findings"
temperature = 0.2
max_tokens = 1800

[[slot]]
name = "Complete original scoped sources"
source = "review:inputs"
priority = 1

[[slot]]
name = "Exact proposal or original question"
source = "review:artifact"
priority = 1
+++
Work only on this existing guard and selected planned path. Return schema-valid JSON.

=== TASK ===
Return one JSON object for {{artifact_kind}}.
