+++
role = "assurance-critic-corrector"
schema = "feature_critic_correction"
validator = "feature_critic_correction"
temperature = 0.2
max_tokens = 1500

[[slot]]
name = "Complete original sources"
source = "review:inputs"
priority = 1

[[slot]]
name = "Exact candidate and selected critic field"
source = "review:artifact"
priority = 1
+++
Correct one invalid critic field.

=== TASK ===
Correct only the selected field. Return one JSON object.
