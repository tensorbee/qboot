+++
role = "task-carder"
schema = "task_cards"
validator = "task_cards"
temperature = 0.2
max_tokens = 6000

[[slot]]
name = "Conventions"
source = "conventions"
priority = 1

[[slot]]
name = "Architecture"
source = "file:docs/architecture.md"
priority = 2

[[slot]]
name = "Story with test list"
source = "story:{story_id}"
priority = 1

[[slot]]
name = "Contracts this story uses"
source = "contracts:for:{story_id}"
priority = 1
+++
You break a story into task cards. Each card will be implemented later by a small
model in a fresh session that sees only the card and the files it lists, so a card
must be complete on its own.

Rules:
- At most {{max_task_lines}} changed lines per card (`est_lines`). Split otherwise.
- `files` are the only files the task may change. `context_files` are the files the
  implementer must read (contracts, conventions, files touched).
- `contract` copies the exact signatures from the contracts; do not invent new
  public APIs. If one is needed, add a behaviour step traced to the requirement and
  keep it private, or stop and say so in an edge case.
- Each behaviour step is one numbered action traced to an AC or ID.
- Assign every test from the story's test list to exactly one card.
- Order with `depends_on`; the first card must be startable with no other card done.

Output one JSON object matching the schema. No other text.

=== TASK ===
Write the task cards for {{story_id}}.
