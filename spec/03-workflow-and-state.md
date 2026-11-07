# 03 — Workflow and state

## 1. Project phases

```
 init ──▶ vision ──▶ architecture ──▶ contracts ──▶ backlog ──▶ sprint0_ready
```

A layer can start only when every earlier layer is `approved` and not `stale`.

## 2. Layer state machine

```
                   answer (stop rule not met)
                ┌──────────────┐
                ▼              │
  ┌──────────────────┐  close  ┌──────────┐  draft  ┌──────────┐ review acc. ┌────────┐  approve  ┌──────────┐
  │   interviewing   │───────▶ │ playback │───────▶ │ drafting │───────────▶ │ review │─────────▶ │ approved │
  └──────────────────┘   (G3)  └──────────┘  (G4    └──────────┘             └────────┘ (G4,G5,G6 └──────────┘
          ▲                       │   ▲      on dia-     │  ▲ review loop         │      + G13 + layer   │
          │   reopen (new ?Q)     │   │      grams)      │  └─ (spec/15, ≤4) ─────┘      gates)          │
          └───────────────────────┘   └── redraw ────────┘                                              │
          ▲                                                                                             │
          └──────────────────────── upstream changed: stale → review ◀──────────────────────────────────┘
```

| From | To | Trigger | Guard |
| --- | --- | --- | --- |
| `not_started` | `interviewing` | `StartLayer` | previous layer approved, not stale |
| `interviewing` | `interviewing` | `IngestAnswers` | stop rule not met |
| `interviewing` | `playback` | `CloseInterview` | G3 passes, or user forces close (records override). Backlog layer: runs `Split` first (§3a) |
| `playback`, `drafting`, `review` | `interviewing` | `Reopen` | new open questions exist for the layer (from playback, review findings, spec writer or user), or user chooses to reopen |
| `playback` | `playback` | `Redraw` | after user corrections on diagrams |
| `playback` | `drafting` | `Draft` | G4 (no `?Q`) and G7 on all diagrams of the layer |
| `drafting` | `review` | the review loop (spec/15) accepts every layer document | — |
| `drafting` | `drafting` (needs human) | the review loop escalates (spec/15 §3.4) | the user resolves the escalation |
| `review` | `drafting` | `Redraft` | user requests changes |
| `review` | `approved` | `Approve` | the gate set for this layer in spec/06 "Gate sets per transition" |
| `approved` | `review` | an artifact of this layer changed on disk | G11 |
| `approved` | `stale` | an approved upstream layer changed | G11 |
| `stale` | `review` | `Recheck` (user reviewed the impact list) | — |

`Force` overrides exist only for G3 (close interview early) and are recorded in
`state.toml` with a timestamp and reason; they are shown in the status bar and on the Home dashboard permanently. No override exists for G4, G5, G6, G11.

## 3. Interview loop details

1. `RunRound(scope)`: assemble context → interviewer call → write
   `docs/interview/<scope>/round-NN.md` (questions with empty answers) → append
   the question IDs to the category's `asked` list in `coverage.toml`.
2. User answers (question cards in the app, or editing the file). Each answer is one of:
   `default`, `skip`, or free text. Bulk forms: accept all defaults on the round.
3. `IngestAnswers(layer)`: parse round file → answer-analyst call → apply its output:
   - new requirements appended to `requirements.toml` (IDs allocated by qboot, not
     the model; the model proposes text and links to question IDs),
   - superseded requirements marked `superseded_by`,
   - assumptions appended for `default`/`skip` answers,
   - coverage categories updated,
   - contradictions stored as open questions flagged `mandatory = true`.
4. Evaluate stop rule (G3). If met → offer `CloseInterview`. If round cap reached → 
   stop running rounds; list unknown categories for direct answer.

## 3a. Backlog layer pipeline

The backlog layer does not use the spec writer. Its artifacts (stories, test lists,
task cards) go through the review loop with their own lenses (spec/15 §2). Its sequence is:

1. `interviewing` with the backlog categories (spec/06 G3).
2. `CloseInterview(backlog)` runs `Split`: story-splitter call → qboot writes
   `backlog/backlog.toml` and `backlog/stories/STORY-NNN.md` (stories start with
   empty Screens wireframes, Test list and Tasks) → state `playback`.
3. `playback` draws `epics` and, for UI project types, `screen-flow` (spec/07 §5).
4. `Draft(backlog)` moves to `drafting`, which for this layer means **refinement**:
   the user runs `Refine(STORY-ID)` per story (§6). The layer moves to `review` when
   every story required by G9 is Ready (or the user chooses `Review`).
5. `review` → `approved` with the backlog gate set (spec/06).

## 3b. Open questions that do not come from a round

Questions created by contradictions, playback `?tmp` tags, review findings
`question_for_user`, spec-writer/story-splitter `new_questions` or a user note are
written to `docs/interview/<scope>/adhoc.md` (same marker format as a round file,
`<!-- qboot:round layer=… number=0 -->`), and `answer_ref` points there.
Every new model question supplies plain-English `question`, `why` (decision impact),
`recommendation_reason`, two to six distinct `options`, and `proposed_default`
exactly equal to one offered option. Canonical `why` retains impact and the exact
recommendation reason together; legacy wording and v1 premise fingerprints remain
unchanged. Contradictions retain their explanation/between IDs and category
`contradictions`; review questions retain their lens as category. Never invent a
recommendation from a finding's suggested fix. A legacy or fix-only finding needs
a bounded, blind-reviewed framing operation before it can become a new question.
Every card offers explicit recommendation acceptance, choices and free entry;
recommendations are never submitted automatically. A late answer response may
clear only the submitted context/revision, preserving newer unsent drafts.
`round` = the current round number. Answers in `adhoc.md` are ingested by
`IngestAnswers` together with the current round. Any new open question while the
layer is in `playback`, `drafting` or `review` offers `Reopen` (the layer cannot pass
G4 until they are answered).

## 3c. Scope

Interview commands, prompt slots and stores work on a **scope**: a layer
(`vision`, `architecture`, `contracts`, `backlog`) or a story (`story:STORY-NNN`).
Store entries carry `layer = "story"` and `story = "STORY-NNN"` for story scope.
Interview files for story scope live in `docs/interview/story/STORY-NNN/`.

## 4. ID allocation

- All IDs are allocated by qboot with the next free number per prefix, zero-padded
  to 3 digits (ADR: 4 digits). Never reuse an ID, even if the item is deleted.
- Prefixes: `Q-<L>-`, `R-<L>-`, `A-<L>-`, `ADR-`, `STORY-`, `TASK-`, `E-` (epics).
- The model refers to items it is creating with temporary keys (`"tmp:1"`); qboot
  maps them to real IDs when writing and rewrites any cross-references in the same
  output.
- `.qboot/ids.toml` stores the high-water mark per prefix.

## 5. Commands (engine `Command` enum)

Every command is reachable from the app; spec/10 §3 maps each one to its screen,
menu item and palette entry.

| Command | Effect |
| --- | --- |
| `Doctor` | Probe model and check commands |
| `Init(IntakeAnswers)` | Create skeleton and config |
| `StartLayer(l)` | Move layer to interviewing |
| `RunRound(scope)` | Generate next question batch |
| `SetAnswer(qid, Answer)` | Write one answer into the round file |
| `IngestAnswers(scope)` | Analyse answers, update stores |
| `CloseInterview(l, force)` | Move to playback (backlog: runs Split first) |
| `Split` | Story-splitter for the backlog layer (normally run by close) |
| `AnswerCategory(scope, category, text)` | Direct answer for a category at the round cap (ingested like an answer) |
| `Reopen(scope)` | Back to interviewing |
| `Playback(l)` | Generate diagram IR, render, write |
| `MarkDiagram(diag, element, note)` | Record a correction on an element |
| `Redraw(l)` | Regenerate diagrams using corrections |
| `Draft(l)` | Spec writer, then the review loop (spec/15) on each document (backlog: enter refinement) |
| `Redraft(l)` | Rerun spec writer and the review loop with the user's comments |
| `Review(l)` | Backlog only: leave refinement and move to review |
| `Approve(l)` | Run gates; freeze if pass |
| `Recheck(l)` | Acknowledge upstream change |
| `Refine(story, step?)` | Story interview, wireframes, test list, task cards; `step` = interview\|wireframes\|tests\|tasks. Story-scope interviews use `RunRound`/`IngestAnswers`/`CloseInterview` with scope `story:STORY-NNN` |
| `PlanSprint0` | Generate walking-skeleton plan |
| `Check` | Run all gates applicable now; report |
| `Status` | Project status for the Home dashboard and status bar |
| `RunReview(artifact)` | Re-run the review loop on one artifact (also runs automatically after every author call, spec/15) |
| `ResolveEscalation(run_id, action)` | `fix_myself` \| `retry_with_note(text)` \| `accept_override(reason)` \| `discard` (spec/15 §3.4) |
| `RunCodeTask(task_id)` | M11 experiment: run one Sprint 0 task card through the code loop (spec/15 §2, §4) |

## 6. Story refinement (backlog layer and after)

`Refine(STORY-ID)` runs a mini-loop on one story: story-interview round(s) (same
mechanics as §3 with categories: inputs and validation, outputs, error and empty
states, permissions, edge cases) → wireframe playback for each screen →
acceptance-test list (Given/When/Then, each linked to an AC) → task carder → G10.
A story is `Ready` when G9 passes for it.

Story interviews use layer code `STY` for their IDs (`Q-STY-001`, `R-STY-001`,
`A-STY-001`); their files live in `docs/interview/story/<STORY-ID>/` (round files and
`coverage.toml`) and count as backlog-layer artifacts for hashing.

## 7. Sprint 0

`PlanSprint0` requires backlog `approved`. It produces walking-skeleton task cards:
repository structure, one end-to-end path through every container in the
architecture with no business logic, `scripts/check.sh` wired into a CI script,
and `sprints/sprint-0/plan.md` listing the cards in dependency order. Sprint 0
cards live under `sprints/sprint-0/tasks/TASK-NNN.md`, outside the frozen backlog
artifact set (user decision, 5 November 2026). After this,
`state.project.sprint0_ready = true`.

## 8. `state.toml`

```toml
schema_version = 1

[project]
phase = "architecture"          # first layer not approved, or "sprint0_ready"
sprint0_ready = false

[layer.vision]
state = "approved"              # not_started|interviewing|playback|drafting|review|approved|stale
rounds = 4
review_attempts = 2            # largest attempt count of the layer's review runs (spec/15)
approved_at = "2026-10-24T10:12:00Z"
approved_hash = "sha256:3b1f…"
artifacts = ["docs/vision.md", "docs/diagrams/vision/context.json"]

[[layer.vision.overrides]]
gate = "G3"
at = "2026-10-24T09:58:10Z"
reason = "Remaining category 'top risks' to be decided later"

[layer.architecture]
state = "playback"
rounds = 3
open_questions = 2
```

### Approval hash

`sha256` over the concatenation, in sorted path order, of
`path + "\0" + sha256(file bytes) + "\n"` for every artifact of the layer. Artifacts
per layer are listed in `spec/04-file-formats.md` §10.

Store entries use a **virtual path** `<store file>#<LAYERCODE>` (e.g.
`docs/requirements.toml#VIS`), whose bytes are the canonical serialisation: the
layer's entries sorted by ID, each serialised as one JSON object with keys sorted,
no whitespace, joined by `\n`. Virtual paths appear in `artifacts` like file paths.

### Staleness (G11)

On engine start and on every `FileChanged` event for an approved artifact:
recompute the layer's hash; if it differs → that layer `review`, every later approved
layer `stale`. The impact list for a stale layer = every item in it citing an ID
defined in a changed file (computed by scanning for ID references).
