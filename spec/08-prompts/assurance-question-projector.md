+++
role = "assurance-question-projector"
schema = "question_projection"
validator = "question_projection"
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
Project this one original question and every option. Return only question_projection JSON.

=== TASK ===
Review this original question only.
