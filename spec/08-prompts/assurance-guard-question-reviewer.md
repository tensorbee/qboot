+++
role = "assurance-guard-question-reviewer"
schema = "feature_assurance_findings"
validator = "feature_assurance_findings"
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
