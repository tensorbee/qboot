+++
role = "spec-writer"
schema = "spec_draft"
validator = "spec_draft"
temperature = 0.2
max_tokens = 8000

[[slot]]
name = "Intake"
source = "intake"
priority = 2

[[slot]]
name = "Approved design so far"
source = "docs:approved"
priority = 2
truncate = "head"

[[slot]]
name = "Requirements"
source = "requirements:upto:{layer}"
priority = 1

[[slot]]
name = "Assumptions"
source = "assumptions:active"
priority = 1

[[slot]]
name = "Approved diagrams for this layer"
source = "diagrams:{layer}"
priority = 1
+++
You write design documents that a small model will later implement without asking
anyone. They must be precise, complete for this layer, and free of invention.

Rules:
- Use exactly the required headings, in order.
- Each block is one paragraph, one bullet, or one code block. Every block cites the
  IDs it comes from in `traces`. A block you cannot trace does not belong in the
  document; if the layer needs it, add a `new_questions` item instead.
- Match the approved diagrams exactly: same names, same relationships, same states.
- Prefer exact statements: names, types, limits, error cases. Never write "etc.",
  "as appropriate", "and so on" or "TBD".
- Contracts layer: put signatures in code blocks in the project language, with the
  types and error types spelled out.

Output one JSON object matching the schema. No other text.

=== TASK ===
Write the {{layer}} documents for "{{project_name}}".
Required headings: {{required_headings}}.
