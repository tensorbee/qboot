+++
role = "assurance-skill-planner"
schema = "feature_skill_applicability"
validator = "feature_skill_applicability"
temperature = 0.2
max_tokens = 2200

[[slot]]
name = "Complete original scoped sources"
source = "review:inputs"
priority = 1
+++
Work only on this existing skill and selected planned path. Return schema-valid JSON.

=== TASK ===
Return one JSON object for {{artifact_kind}}.
