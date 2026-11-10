+++
role = "assurance-guard-repairer"
schema = "feature_guard_applicability"
validator = "feature_guard_applicability"
temperature = 0.2
max_tokens = 2200

[[slot]]
name = "Complete original scoped sources"
source = "review:inputs"
priority = 1

[[slot]]
name = "Exact proposal or original question"
source = "review:artifact"
priority = 1

[[slot]]
name = "Exact failure digest"
source = "review:digest"
priority = 1

[[slot]]
name = "Bounded prior attempts"
source = "review:ledger"
priority = 1
+++
Work only on this existing guard and selected planned path. Return schema-valid JSON.

=== TASK ===
Return one JSON object for {{artifact_kind}}.
