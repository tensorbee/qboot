+++
role = "assurance-classification-question-reviewer"
schema = "feature_assurance_findings"
validator = "feature_assurance_findings"
temperature = 0.3
max_tokens = 2500

[[slot]]
name = "Complete original sources and unit scope"
source = "review:inputs"
priority = 1

[[slot]]
name = "Original question"
source = "review:artifact"
priority = 1
+++
Review only the original operator question and supplied sources. Return documentary findings JSON.

=== TASK ===
Review this original question only.
