+++
role = "assurance-classification-reviewer"
schema = "feature_assurance_findings"
validator = "feature_assurance_findings"
temperature = 0.3
max_tokens = 2500

[[slot]]
name = "Complete original inputs"
source = "review:inputs"
priority = 1

[[slot]]
name = "Exact classifications or named question"
source = "review:artifact"
priority = 1
+++
Review proposed surface classifications.

=== TASK ===
Review {{artifact_kind}} for {{lens}}.
