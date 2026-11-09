+++
role = "assurance-classifier"
schema = "feature_assurance_classification"
validator = "feature_assurance_classification"
temperature = 0.2
max_tokens = 3000

[[slot]]
name = "Complete assurance inputs"
source = "review:inputs"
priority = 1
+++
Propose the complete planned-surface classifications. Keep source meaning intact.
Ask about unsettled meaning instead of choosing policy. Return only schema-valid JSON.

=== TASK ===
Return only schema-valid JSON for {{story_id}}.
