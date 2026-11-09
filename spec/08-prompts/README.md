# 08 — Prompt pack

One file per role. Shipped in `assets/prompts/`, copied into the project's
`.qboot/prompts/` at `init` so the user can tune them per project. qboot always loads
the project copy; Settings › Prompts › "Reset to default" restores it (per role or all).

These are **first drafts**. Expect to tune them against your Qwen during M5–M10;
keep the regression fixtures (spec/13) in step with every change.

## File format

```
+++
role = "interviewer"
schema = "question_batch"          # resolves to .qboot/schemas/question_batch.schema.json
temperature = 0.5
max_tokens = 3000
validator = "question_batch"       # semantic validator name in qboot-core

[[slot]]
name = "Intake"
source = "file:docs/intake.md"
priority = 1

[[slot]]
name = "Coverage"
source = "coverage:{layer}"
priority = 1
+++
<system prompt text>

=== TASK ===
<task template with {{placeholders}}>
```

- Front matter is TOML between `+++` lines.
- The body before `=== TASK ===` is the system message.
- The text after it is appended to the user message under `# Task` with
  placeholders filled. Unknown placeholder → load error (fail fast at startup).

### Slot sources

Slot sources take parameters in single braces (`{layer}`, `{story_id}`), filled from
the same values as the task placeholders.

| Source | Content |
| --- | --- |
| `file:<path>` | file contents (missing file → slot omitted unless priority 1 → error) |
| `glob:<pattern>` | concatenated files with `### <path>` headings |
| `intake` | `docs/intake.md` |
| `conventions` | `CONVENTIONS.md` |
| `lessons` | `lessons.md` (truncate: tail) |
| `coverage:{layer}` | rendered coverage table for the layer |
| `requirements:upto:{layer}` | active requirements of approved layers + this layer, `ID — text` one per line |
| `assumptions:active` | active assumptions, `ID — text` |
| `questions:open:{layer}` | open questions for the layer |
| `questions:answered:{layer}` | all answered questions with answers (truncate: summary-line-per-item) |
| `round:last:{layer}` | last round's questions with answers |
| `round:new:{layer}` | the questions not yet analysed (still open in `questions.toml`), from the last round and `adhoc.md`, with answers: after `Reopen` only the new answers |
| `docs:approved` | approved layer documents (truncate: head, priority 2) |
| `docs:{layer}` | this layer's documents |
| `diagrams:{layer}` | rendered `.txt` diagrams of the layer |
| `diagram_ir:{layer}` | IR JSON of the layer (for redraw) |
| `diagram_notes:{layer}` | user notes per element |
| `categories:{layer}` | the fixed category list |
| `story:{story_id}` | the story file, plus its test list when present |
| `contracts:for:{story_id}` | contract docs whose IDs the story's traces cite, plus the IR (with element ids) of every state diagram for entities those contracts define, so tests can cite `transition:<diagram>/<id>` |
| `wireframes:{story_id}` | rendered wireframes of the story |
| `review:inputs` | the priority-1 slots of the role that authored the artifact under review (what it must honour), never interview transcripts or the author's reasoning |
| `review:artifact` | the artifact under review, rendered as a document (Markdown, `.txt` diagram plus IR, or code files); section order shuffled per lens call with a per-run seed (spec/15 §5.4) |
| `review:digest` | failure digest (spec/15 §6.3) or verified findings of the current attempt |
| `review:ledger` | one line per earlier attempt: change summary and failure signature |
| `review:spec_ref`, `review:disputed_test`, `review:dispute` | test auditor only (spec/15 §4.3) |
| `tests:frozen` | frozen test files of the task, read-only (spec/15 §4.3); `(none)` outside the code loop |
| `task:{task_id}` | the task card |
| `task:files:{task_id}` | current contents of the files the task card lists |
| `stub:{task_id}` | the generated not-implemented stub for the task's contract signatures |

Missing content: a `file:`/`glob:` source with no file is an error only at priority 1.
A **derived** source (everything not `file:`/`glob:`) that has nothing to show (round 1
has no `round:last`, a first attempt has no `review:ledger`) renders `(none)` and is
never an error. `{layer}` in a slot source accepts any scope (spec/03 §3c), so the
interviewer and answer analyst serve story interviews unchanged; `categories:story`
gives the story category list.

### Placeholders

`{{layer}}`, `{{layer_code}}`, `{{batch_size}}`, `{{round}}`, `{{max_task_lines}}`,
`{{project_name}}`, `{{project_type}}`, `{{story_id}}`, `{{required_diagrams}}`,
`{{required_headings}}`; review roles add `{{lens}}`, `{{lens_instructions}}` (the
lens text from spec/15 §5.2), `{{artifact_kind}}`, `{{attempt}}`, `{{max_attempts}}`,
`{{task_id}}`, `{{test_name}}`.

`schema = "@artifact"` / `validator = "@artifact"` (repairer only) resolve at call
time to the schema and validator of the role that authored the artifact.

## Roles

| File | Role | Schema |
| --- | --- | --- |
| `interviewer.md` | Asks the next batch of questions for a layer or story | question_batch |
| `answer-analyst.md` | Turns answers into requirements, assumptions, coverage | answer_analysis |
| `playback.md` | Draws the layer's understanding as diagram IR | diagram_set |
| `spec-writer.md` | Writes layer documents as traced blocks | spec_draft |
| `assurance-planner.md` | Proposes classifications, applicable guidance and guard duties for exact retained tasks without promotion or plan/code authority | feature_assurance |
| `assurance-critic-corrector.md` | Corrects one engine-selected invalid classification-critic field with complete original sources and shared retry limits, or reports that the unchanged claim cannot be supported | feature_critic_correction |
| `assurance-question-reviewer.md` | Complete option projection and prose review of one unanswered assurance question, with all original sources | question_assessment |
| `assurance-repairer.md` | Bounded correction of assurance drafts from complete sources and the exact failure digest; no policy or execution authority | feature_assurance |
| `assurance-reviewer.md` | Blind assurance and named-question review with complete sources and literal evidence | review_findings / question_assessment |
| `assurance-skill-planner.md` | Proposes applicability of one exact observed skill for one planned path, preserving all original feature sources | feature_skill_applicability |
| `assurance-skill-reviewer.md` | Five blind literal-evidence reviews of the one-skill proposal; no code or coverage claim | feature_skill_findings |
| `assurance-skill-repairer.md` | Repairs the bounded proposal from original sources, failures and history | feature_skill_applicability |
| `assurance-skill-question-reviewer.md` | Independent prose/meaning review of an original applicability question; recommendations remain unanswered | feature_assurance_findings |
| `feature-designer.md` | Proposes a feature LLD from an exact approved-story packet, without changing approval or execution state | feature_design |
| `feature-task-planner.md` | Plans feature microtasks from the complete retained design and source packet without duplicated legacy context slots | task_cards |
| `feature-task-repairer.md` | Repairs bounded feature task plans with complete inputs, candidate, failures and history | task_cards |
| `feature-task-reviewer.md` | Reviews proposed feature tasks with complete sources, exact test ownership and planning-only evidence | feature_task_findings |
| `reviewer.md` | Reviews any artifact through one lens per call, blind, with checkable evidence (spec/15 §5) | review_findings |
| `repairer.md` | Fixes an artifact from a failure digest or verified findings (spec/15 §3.2) | the author's schema |
| `story-splitter.md` | Epics and stories from approved layers | story_set |
| `wireframer.md` | Wireframes for a story's screens | diagram_set |
| `test-lister.md` | Test list for a story | test_list |
| `task-carder.md` | Task cards for a story or Sprint 0 | task_cards |

Sprint 0 reuses `task-carder.md` with `{{story_id}} = sprint0`; the slot
`story:sprint0` resolves to all walking-skeleton stories plus the containers section
of `architecture.md`, and `contracts:for:sprint0` to the module-form contracts.

Code-loop roles, shipped in M11 for the Sprint 0 experiment (spec/15 §2, §4):

| File | Role | Schema |
| --- | --- | --- |
| `test-writer.md` | Writes a task's tests from the spec before any implementation | code_change |
| `implementer.md` | Implements a task against frozen tests | code_change |
| `test-auditor.md` | Rules on a disputed test, seeing only spec and test | test_dispute |

Other v2 roles (sprint planner, retro) are not part of v1 and must not ship as files
until v2.

## Rules applied to every prompt

- Output exactly one JSON object; no prose, no Markdown fences.
- Never invent IDs: create items with `tmp:N` keys; open questions with `?tmp:N`.
- Cite only IDs that appear in the context.
- When unsure, ask (questions) or tag `?tmp:N` — never fill a gap with a guess
  presented as fact.
- English, plain words, short sentences.

`question-framer` produces `question_framing` for a verified review finding that
has no complete current framing. Exact finding/candidate context is required and
untruncated. Faithfulness and prose review are mandatory, and a new unresolved
blocking decision cannot be accepted as completed framing. All question-producing
roles use the shared five-field framing contract; Vision interviews ask about
business intent before implementation choices.

## Opt-in Vision decision packets

`[interview].vision_decision_packets = true` enables the development packet workflow
for Vision only; absence means false. It selects the first unresolved canonical
category and freezes current intake, saved answers and required source versions.
Existing round and response limits are unchanged. This is not automatic feature
LLD/task generation or typed-answer activation.

An unmodified built-in interviewer uses the packet automatically. A customized
interviewer must declare an `interview:decision` slot; preparation replaces it with
the exact private packet file. Compatible additional literal/data sources remain
mandatory. Unsupported dynamic sources refuse. A literal `interview:decision`
reaching ordinary assembly refuses, including disabled mode, other scopes and
secondary roles; it must never silently become `(none)`. Repair/review prompts
receive the bound packet as mandatory `review:inputs`. Exact-question prose
assessments and their limitations are specified in spec/15.

`assurance-skill-meaning-reviewer.md` independently checks one fixed applicability field using `feature_applicability_meaning`. It receives all original sources and the complete candidate, never other reviewers’ verdicts. Unsupported meaning requires bounded repair; uncertain meaning stops. Style remains advisory.
