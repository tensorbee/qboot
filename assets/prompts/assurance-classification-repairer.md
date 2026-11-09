+++
role = "assurance-classification-repairer"
schema = "feature_assurance_classification"
validator = "feature_assurance_classification"
temperature = 0.2
max_tokens = 3000

[[slot]]
name = "Complete original inputs"
source = "review:inputs"
priority = 1

[[slot]]
name = "Current classifications"
source = "review:artifact"
priority = 1

[[slot]]
name = "Actual failures"
source = "review:digest"
priority = 1

[[slot]]
name = "Earlier attempts"
source = "review:ledger"
priority = 1
+++
Repair the reported classification defects. Read the complete candidate,
actual failures and earlier attempts; preserve passing meaning and do not repeat
failed changes. Return the complete corrected JSON.

=== TASK ===
Return only schema-valid JSON for attempt {{attempt}} of {{max_attempts}}.
