# 05 — Output schemas

Every model role returns exactly one JSON object validated against one of these
JSON Schema (draft 2020-12) files. They are copied into `assets/schemas/` at build
time and into the target project's `.qboot/schemas/` at `init` (project copies may be
edited by the user; qboot validates the project copy against the built-in copy's
`$id` and warns if a required property was removed).

| Schema | Role | Semantic checks qboot adds (Rust, after schema validation) |
| --- | --- | --- |
| `question_batch` | interviewer | count ≤ `[interview].batch_size`; categories ∈ layer's category list; no question duplicating an open/answered one (normalised text similarity ≥ 0.9 → reject); every `between` ID exists |
| `answer_analysis` | answer analyst | every `sources` QID is in this round; every `default`/`skip` answer has an assumption; every free answer yields ≥1 requirement or an explicit `category_updates` entry; `superseded.old` exists and is active |
| `diagram_set` | playback drafter, wireframer | `not_drawn` lists exactly the active requirements of the layer no element cites, each with a reason (G13a); every edge/message/transition endpoint id exists in the same diagram; element ids unique per diagram; element ids from the previous version are reused for the same thing (warn only); every `?tmp:N` tag has a `new_questions` entry and vice versa; every trace tag exists; per-layer required diagrams present (spec/07 §5); wireframe annotation `line` < number of lines |
| `spec_draft` | spec writer | `form` present iff `doc` is `contract:*`; `doc` values allowed for the layer; required headings present (G6) and in order; every trace exists; `adr` docs have `adr_key` |
| `feature_assurance` | assurance planner | exact retained task/surface membership; active requirement traces; literal skill clauses/source citations; security/workflow guard duties; complete questions; proposed policy/assurance changes remain blockers |
| `feature_design` | feature designer | exact approved story and AC coverage in behaviour/tests; active in-packet traces; unique test names; literal citations with exact source hashes and approved/observed status; complete operator-question framing; upstream changes remain proposals |
| `feature_task_findings` | feature task reviewer | five mandatory task-plan lenses; literal candidate excerpts or candidate/source contradiction pairs only; no execution, missing-ID or counterexample claims; engine-owned schema identity is checked again on retained replay |
| `review_findings` | reviewer | `lens` is the lens requested; every finding's evidence verifies (spec/15 §5.1): excerpts found verbatim (whitespace-normalised), IDs exist and are active and in scope, `missing_id` not already cited, counterexamples compile and fail; unverified findings are dropped and logged |
| `code_change` | test writer, implementer, repairer (code loop) | every `path` is in the task card's files or declared new; no path outside the project; implementer/repairer: no frozen test file changed (`test_change` validator for the test writer: only test files, and red-first, spec/15 §4.2); `dispute` only from the repairer |
| `test_dispute` | repairer (inside `code_change`) | `test_name` is a frozen test of the task; `spec_ref` exists |
| `test_audit` | test auditor and audit repair | explicit `upheld`/`rejected` ruling for the exact frozen test/specification; upheld excerpt found verbatim in the cited text |
| `story_set` | story splitter | every epic used; `depends_on` acyclic; ≥1 story with `walking_skeleton = true`; every screen name unique per story |
| `test_list` | test lister | every AC of the story covered; for every state diagram of an entity the story touches, every transition covered by some story's test (aggregated in G8) |
| `task_cards` | task carder | `est_lines` ≤ `[planning].max_task_lines`; files under project root; `depends_on` acyclic; every story test name appears in exactly one task; context estimate ≤ budget (G10) |

`common.schema.json` holds shared definitions (`$defs`): ID patterns, tags, text
lengths and the `new_question` object.

## Sending schemas to the server

Servers need one self-contained schema. Before sending (`response_format`), qboot
**bundles** the schema: resolves every `$ref` (including into `common.schema.json`)
and inlines it, removing `$id`/`$schema` keys. The bundled form is cached per schema.

If the server rejects the schema (HTTP 400, or an error mentioning grammar/schema),
the client marks that schema `prompt-only` in `.qboot/capabilities.toml`
(`[schema_overrides]`) and retries in prompt-only mode; validation still runs locally.

## Naming of story wireframes

Wireframe diagrams in story scope are named `story-NNN-<screen>` (lowercase) and
stored in `docs/diagrams/story/STORY-NNN/<name>.json`, so screen slugs can repeat
across stories without collision.

## Temporary keys

The model never invents permanent IDs for new items. It uses `tmp:N` keys (and
`?tmp:N` tags for new open questions). qboot allocates real IDs, then rewrites every
reference in the same output before writing files.

## Shared operator decisions

All newly generated questions, including contradictions and reviewer decisions,
require question, decision impact (`why`), `recommendation_reason`, two to six
nonblank distinct options and an exact offered recommendation (`proposed_default`).
The shared semantic check rejects blank framing, nonmember recommendations and
reserved marker injection before publication. Free-text answers are always a UI
capability, independent of model choices. A review finding cannot supply both a
fix and a question. `question_framing` is the same complete question object for
reviewed framing of a verified source finding; it does not advance an interview
round or approve behaviour. Its source and displayed finding must remain exact.

The canonical why premise stores impact and recommendation reason verbatim in one
text field, so existing semantic fingerprints bind both without changing the
legacy v1 layout. Old records remain readable and acquire no fabricated framing.
Execution and question-framing reviews stop on unresolved blocking decisions.
Code/test publication and code resume independently enforce that stop.

`question_assessment` is the opt-in decision-packet prose-review protocol. It reuses
`review_findings` lens/findings definitions and requires a complete `question_checks`
projection. Coverage and option-local anchors are semantic admission checks; negative
projections are admitted once and independently become review blockers. See spec/15.
