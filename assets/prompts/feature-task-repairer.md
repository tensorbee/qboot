+++
role = "feature-task-repairer"
schema = "task_cards"
validator = "task_cards"
temperature = 0.2
max_tokens = 8000

[[slot]]
name = "Original inputs"
source = "review:inputs"
priority = 1

[[slot]]
name = "Current plan"
source = "review:artifact"
priority = 1

[[slot]]
name = "Failed checks"
source = "review:digest"
priority = 1

[[slot]]
name = "Earlier attempts"
source = "review:ledger"
priority = 1
+++
Repair the plan. Reviewer fixes are hypotheses, not replacement contracts.

=== TASK ===
Return the complete corrected task_cards JSON. Attempt {{attempt}} of {{max_attempts}}.
