# 06 — Quality gates

Every gate is a pure Rust function over the project store returning a `GateReport`:

```rust
pub struct GateReport { pub gate: GateId, pub passed: bool,
                        pub items: Vec<GateItem> }        // failures and warnings
pub struct GateItem  { pub severity: Severity,            // Error | Warning
                       pub message: String,
                       pub location: Option<Location> }   // file, line, col, element id
```

Reports are shown in the app's gate report sheet and written to
`docs/reports/<yyyymmdd-hhmmss>-<command>.md`. Gates never call the model.

Gates are the deterministic layer of the review system (spec/15): the review loop runs
the gates that apply to an artifact in its Precheck and Verify states, so most gate
failures are repaired before a human ever sees them. Gates that run commands (G12, the
code loop) use the review runner (spec/15 §6).

## G1 — Output schema
Defined in spec/02 §4–5. Applies to every model call.

## G2 — Context budget
Defined in spec/02 §6. Applies to every model call.

## G3 — Interview coverage (stop rule)

Passes when **all** hold for the layer:

1. no category has status `unknown`;
2. every `assumed` category has ≥1 active assumption as evidence;
3. no open question with `mandatory = true`;
4. the last ingested round produced zero new requirements.

`CloseInterview --force` is the only way past G3 when any condition fails; it records
the override (spec/03 §2).

Fixed category lists (add `security`, `privacy`, `audit` to every layer when intake
I8 ≠ `none`):

| Layer | Categories |
| --- | --- |
| vision | actors, goals, non-goals, success measures, external systems, constraints, top risks |
| architecture | containers, data stores, communication, deployment, trust boundaries, failure and recovery, observability, performance targets |
| contracts | entities and fields, ownership, lifecycles, module apis, error model, validation rules, persistence schema, external api shapes |
| backlog | epics, story list, priorities, dependencies, walking skeleton, acceptance criteria |
| story (refine) | inputs and validation, outputs, error and empty states, permissions, edge cases |

Round cap `[interview].max_rounds` (default 6): at the cap, `RunRound` is refused
and the UI shows the remaining unknown categories with a "Answer directly" action
(free-text per category → ingested like answers).

## G4 — No open questions on the layer
Zero `?Q-` tags in the layer's diagram IR files and zero `open` questions in
`questions.toml` for the layer. Each failure item points to the diagram element or
question.

## G5 — Traceability

Applies to layer documents, stories and task cards, and diagram IR.

- **ID regex** (also used for staleness impact scanning):
  `\b(R-(VIS|ARC|CON|BLG|STY)-\d{3}|A-(VIS|ARC|CON|BLG|STY)-\d{3}|A-INTAKE-I\d{1,2}|ADR-\d{4}|AC\d{1,2})\b`
- **Statement** = in Markdown parsed with pulldown-cmark, under any `##` heading:
  each paragraph and each list item. Exempt: headings, code blocks (but a code block
  must be immediately followed by a paragraph with a trace tag, or be inside a list
  item with one), front-matter markers, the `## Open questions` and `## Out of scope`
  sections (must be empty or traced), table header rows. Each table body row is a
  statement.
- **Exempt sections** (structural lists, not claims): story `## Screens`, `## Tasks`;
  task card `## Files touched`, `## Definition of done`, `## Context budget`. Story
  `## Test list` and task `## Tests` items need a tag (`[AC1]`, `[transition:…]` or an ID).
  The ID regex therefore also accepts `transition:[a-z0-9-]+/[a-z0-9_-]+` inside tags.
- A statement **passes** if it contains ≥1 trace tag in `[...]` whose IDs all exist
  and are active (superseded requirement → error "cites superseded R-… (now R-…)").
- **Diagram IR**: every node, edge, group, message, participant, state, transition,
  entity, relation and wireframe annotation has ≥1 tag (schema enforces); every tag
  resolves.
- Errors list file:line and the first 60 characters of the statement.
- `[gates].g5_mode = "error" | "warn"` (default `error`). `warn` exists for pilots
  and is shown persistently in the status bar when active.

## G6 — Template completeness
Required `##` headings in order, each with ≥1 statement, except headings marked
*(may be empty)*: story `Screens`, `Out of scope`, `Open questions`; task `Edge cases`;
any `Non-goals` (see below). A heading that may be empty must still be present.

| Document | Headings |
| --- | --- |
| vision.md | Purpose, Actors, Goals, Non-goals, Success measures, Constraints, Risks |
| architecture.md | Containers, Data stores, Communication, Deployment, Trust boundaries, Failure handling, Observability, Performance targets |
| ADR | Context, Decision, Alternatives, Consequences |
| contracts/*.md | either entity form: Fields, Owner, Invariants, Lifecycle, Errors — or module form: Signatures, Errors, Preconditions, Postconditions (front marker `form=entity|module`) |
| glossary.md | Terms (list items `**Term** — definition [trace]`) |
| STORY | Acceptance criteria, Screens, Test list, Out of scope, Open questions, Tasks |
| TASK | Files touched, Contract, Behaviour, Tests, Edge cases, Definition of done, Context budget |

`Non-goals` may contain the single statement `None. [A-…]` with a trace.

## G7 — Diagram render
Every IR file renders without layout error and the rendered text is ≤
`[diagrams].file_width` columns (default 78), the width files are written at.
The app draws the same layout as vector graphics with pan and zoom (spec/07 §1), so
G7 constrains only the text rendering.
On layout overflow the renderer tries: TB instead of LR → compact labels → list form
(spec/07 §6). List form passes G7 with a warning.

## G8 — Lifecycle coverage (backlog approval)
For every state diagram in contracts: every transition id appears in `covers` of
some test in some story's test list (`transition:<diagram>/<id>`). Failure lists uncovered
transitions per entity.

## G9 — Story readiness
A story is **Ready** when: ≥1 AC; every AC traced; a wireframe IR for every name in
`screens`; `## Open questions` empty; test list covers every AC. A story is
**Carded** when it is Ready and has ≥1 task card and all its task cards pass G10.
G9 passes for a story when it is Carded. Backlog approval requires every story with priority ≤ the
`[planning].ready_priority` (default 2) and every `walking_skeleton` story to be Ready.

## G10 — Task size and context
`est_lines ≤ max_task_lines` and the context estimate ≤ budget, where
estimate = tokens of `context_files` + CONVENTIONS.md + task card +
`[planning].implementer_prompt_tokens` (default 2,000, a reserve for the v2
implementer prompt), and budget = `floor(context_tokens × budget_ratio) −
[planning].implementer_max_tokens` (default 8,000) as in spec/02 §6. Failures go back to
the task carder once with "split this task"; second failure → shown to user.

## G11 — Freeze
Spec/03 §8. Runs on start and on file change.

## G12 — Skeleton builds
`scripts/check.sh` exits 0 in the project root. Run after `init` and before
`sprint0_ready`. Runs through the review runner (spec/15 §6) in a scratch workspace;
stream its output into the app's command output panel; time out after
`[checks].timeout_s` (default 600).

## G13 — Reviewed
Every artifact of the layer (or story) has review status `accepted` or `overridden`;
no override covers a failing deterministic check; no frozen test hash differs from
its ledger entry; and every active requirement of the layer is cited by a diagram
element or listed in `not_drawn` with a reason (G13a). Defined in spec/15 §8.

## Gate sets per transition

| Transition | Gates |
| --- | --- |
| interviewing → playback | G3 |
| playback → drafting | G4 (diagrams), G7, G13 (diagrams) |
| review → approved (vision, architecture, contracts) | G4, G5, G6, G7, G11, G13 (this table is authoritative; spec/03 refers here) |
| review → approved (backlog) | above + G8, G9, G10 |
| backlog approved → `sprint0_ready` | G12, G13 (task cards; code-loop runs when D17 is on) |
| sprint0_ready | G10 (sprint 0 cards), G12 |
