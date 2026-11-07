# M10 backlog and refinement report

M10 implementation, full CI and the two-story real-model demo are finished.
On 5 November 2026 the user explicitly selected option 1 for Q-STY-013: import
and reuse the approved API types through pilot_app_core, signatures unchanged.
The answer passed normal analysis and blind review on attempt 1. Both stories
are now Carded with no open questions. Final full CI passed in **237.5 seconds**;
the completion changed pilot data and handover documentation only. M10 awaits
milestone approval at that checkpoint. The user approved M10 on 5 November 2026;
M11 may proceed. Backlog approval remains blocked by
four genuine G8 coverage gaps in later stories, listed below.

## Implementation and checks

Rust core owns backlog files, scoped story interviews, derived status, display
ordering, wireframe/test/task generation, G8/G9/G10 and approval/staleness. New
`planning` modules separate artifact writes and gates. Changes to `conduct`,
`context`, `interview`, `project`, `playback`, `gates`, `validators`, `evidence` and
`review` keep model outputs behind deterministic checks, blind critique, bounded
repair and escalation. Stories use testability/scope lenses; wireframes use
faithfulness, test lists edge_cases, and task cards completeness.

The Tauri adapter exposes typed planning commands and story views. React provides
the board/list and five refinement tabs, scoped questions, diagram selection,
test expansion, task line/context budgets and review panels. Dragging changes
rank only; explicit priority remains 1–5 and status comes from gates. Empty Tests
and Tasks are allowed initially, becoming required at Ready/Carded respectively.

Re-splits preserve IDs for unchanged normalized titles, metadata, refinement and
human-owned sections. Additional real-demo fixes protect exact-scope requirement
supersession/assumption retirement, resolve AC captions in both diagram renderers,
accept raw AC IDs as aliases only within the current story, and supply the carder
with the actual existing-file inventory. Regression assertions cover these paths.

| M10 acceptance criterion | Result |
| --- | --- |
| G8 detects an uncovered lifecycle transition | PASS in fixtures and the actual pilot |
| G10 sends an oversized card back once, then escalates | PASS in integration tests; actual cards also escalated after the permitted revision |
| Reordering persists; cross-column dragging refused; drag never assigns status | PASS in engine and UI tests |
| Board/list, every refinement tab and drag snapshots | PASS: 16 new screenshots at both required sizes; 15 new WebKit/axe tests; existing baselines unchanged |
| Full CI on final source | PASS in 237.5 seconds: 206 core unit tests, 12 planning integration tests, other workspace tests, bindings, 40 Vitest, 194 Playwright and schemas |
| Real-model two-story refinement through task cards | PASS: both stories Carded, zero open questions, 5 accepted cards, 39 tests and 10 wireframes |
| Milestone boundary | Completion proof and recovery bundle refreshed; user approved M10 on 5 November 2026 with the disclosed G8 gaps |

CI first caught a stale generated fixture after the text-caption fix. Regeneration
changed only the wireframe text legend from `AC1 (not found)` to its real criterion.
The subsequent complete CI passed; no test was weakened or deleted. Earlier full
CI runs passed in 166.9, 191.6, 152.0 and 358.2 seconds before later fixes. Tooling:
Rust 1.97.1, Node 24, pnpm 11.8, cargo-insta 1.49 and WebKit.

## Pilot state and decisions

The fresh pilot was restored from the approved M9 archive. Vision, architecture
and contracts remain approved with their original hashes. The M9 pilot and its
resume archive were not edited. A final continuation bundle for this checkpoint
is `pilot-m10-resume.tar.gz` with its SHA-256 file; the earlier
`pilot-m10-progress.tar.gz` remains unchanged as the recovery baseline.

The user selected three epics: Onboarding & Access Control, Progress Tracking,
and Reliability & Observability. P1 STORY-001 is invitation/email sign-in; P2
STORY-002 is checklist updates/coordinator view. Reset, stuck users/digest, email
queue/retry, health, recovery and logging remain later slices. Eight stories are
the initial plan, not a fixed-count requirement. The initial prerequisite graph
was retained as an explicitly recorded agent working assumption after an optional
question, not claimed as an individually confirmed user choice.

After six refinement options were presented, the user said “keep going”. The agent
explicitly proceeded with the recommendations: no additional numeric email limit;
full rollback for a rejected full-queue enqueue; `/sign-in?token=...`;
`EMAIL_ALREADY_EXISTS`; serialized transaction commit order; and HTTP 400 for an
existing inactive step. This is recorded as an interpretation of continuation,
not six individually explicit option selections. Other answers came from the
frozen contracts, including reusable tokens until 14-day expiry.

Both interviews have five confirmed categories and no open questions. Recorded
G3 closes used the user's existing authorization, bypassing only the
zero-new-requirements condition. No M10 model-review override was used.

| Story | Current result |
| --- | --- |
| STORY-001 invitation/sign-in | Carded; 5 wireframes; 17 tests assigned exactly once to TASK-001/002 |
| STORY-002 checklist/coordinator view | Carded; corrected TASK-006/007/008 accepted; 5 wireframes; 22 tests; no open questions |

Current wireframe runs are `20261030182940-diagram_set-7d78` and
`20261030190456-diagram_set-dfb6`. Current test-list runs are
`20261030192356-test_list-c1d4` and `20261030193032-test_list-2337`.
All ten rendered text views resolve their legends and fit within 75 columns;
older cached TXT files were refreshed from accepted IR through core rendering.

The final 5 November check passes G4/G5/G6/G7/G11/G13 and required-priority G9
readiness. G10 passes for all five cards. G13 reports 28 reviewed artifacts;
G11 confirms all three upstream approvals are unchanged. G8 correctly reports
four transitions belonging to later stories:
`queued_to_retrying`, `retrying_to_failed_max`, `done_to_pending_reset`, and
`in_progress_to_pending_reset`. No tests were manufactured in P1/P2 to claim
coverage of those later implementations. The pilot backlog is in Review and has
not been approved. No Sprint 0 or pilot implementation command ran.

## Demo evidence and reproduction

Screenshots are mock-fixture UI checks, distinct from the real-model file demo:
[board](../app/e2e/__screenshots__/backlog.spec.ts/backlog-board-large.png),
[list](../app/e2e/__screenshots__/backlog.spec.ts/backlog-list-large.png),
[drag](../app/e2e/__screenshots__/backlog.spec.ts/backlog-drag-large.png),
[story](../app/e2e/__screenshots__/backlog.spec.ts/refine-story-large.png),
[questions](../app/e2e/__screenshots__/backlog.spec.ts/refine-questions-large.png),
[wireframes](../app/e2e/__screenshots__/backlog.spec.ts/refine-wireframes-large.png),
[tests](../app/e2e/__screenshots__/backlog.spec.ts/refine-tests-large.png),
[tasks](../app/e2e/__screenshots__/backlog.spec.ts/refine-tasks-large.png).
Each has a matching small-size baseline.

Verify and extract the final bundle into a fresh directory, then use the development
driver from the repository root. These reads do not rerun model generation:

```sh
shasum -a 256 -c handover/pilot-m10-resume.sha256
mkdir -p /tmp/qboot-m10-final-review
tar -xzf handover/pilot-m10-resume.tar.gz -C /tmp/qboot-m10-final-review
./target/debug/examples/planning_try /tmp/qboot-m10-final-review/pilot-m10 STORY-001
./target/debug/examples/planning_try /tmp/qboot-m10-final-review/pilot-m10 STORY-002
./target/debug/examples/planning_try /tmp/qboot-m10-final-review/pilot-m10 /tmp/qboot-m10-final-review/commands/backlog-gates.json
```

Both story summaries now say `carded`; G9 and each card's G10 pass. Overall backlog
approval checks report `approved:false` with precisely the four G8 gaps above.
`evidence/m10-completion-proof.json`, `STORY-001-completed.json`,
`STORY-002-completed.json` and `backlog-gates-completed.log` record the current
result. Earlier checkpoint evidence, including `card-followup-awaiting-answer.json`,
is retained as history. The current test-list, wireframe and card runs and all
failed attempts remain in the bundle.

## Completion on 5 November 2026

The user's explicit option 1 is recorded in `evidence/Q-STY-013-user-choice.json`.
The prepared SetAnswer command initially refused because STORY-002's interview
was closed. The normal Refine/Interview command reopened it; SetAnswer then saved
the approved answer. Normal IngestAnswers run
`20261105102810-answer_analysis-6225` passed deterministic checks and the blind
contradiction review on attempt 1, without a review override. It recorded the
choice as story-scoped R-STY-016–018, superseding or retiring no upstream entry.
The interview was closed again using the existing recorded G3-close authorization;
the only failing G3 condition was that the analysis added three requirements.
No contracts, task cards, test lists or wireframes were changed.

The restore exposed 872 AppleDouble metadata sidecars from the old macOS archive.
Their magic bytes were verified before removing them from the restored copy.
They had caused false unreviewed-file failures and upstream invalidation. A typed,
locked recovery helper restored only the original three upstream approval records
after matching each artifact list, every artifact hash and the complete original
approval hashes. Current backlog state, answer analysis and review records were
retained. Source, before-state backups, removed-metadata manifest and verification
logs are in `tools/restore_metadata_approval.rs` and `evidence/macos-metadata-*`.
The refreshed archive omits metadata sidecars and native helper binaries. A fresh
restore was checked again before delivery; the progress and M9 bundles are unchanged.

The two additional model calls took 40.404 and 17.135 seconds, each one HTTP
attempt. M10 totals are now 75 completed client logs / 81 HTTP attempts and
approximately 9225.7 seconds summed client time. This remains a human-assisted
demo. The separate 5 November source check passed Rust workspace tests, 40 Vitest
tests, TypeScript, frontend lint and formatting; it did not rerun Playwright or
the complete CI pipeline. No application source changed during completion.

## Approved specification correction

`task_cards.tests[].covers[]` has `maxLength: 40`, while `test_list` permits full
lifecycle references up to 92 characters. The already-approved reference
`transition:auth-token-lifecycle/active_to_expired` is 49 characters. The carder
truncated it to obey the task schema, then failed exact test matching and trace
validation. Valid cards cannot satisfy both schemas in this state.

The proposed fix replaces the task-card length-only rule with the exact test-list
reference pattern, in both the specification and shipped copy. A regression
checks real 49-character and maximum 92-character references, and rejects malformed
or 93-character references. The applied patch is retained in the bundle at
`evidence/task-covers-schema-proposal.patch`. The user selected the matching-pattern recommendation. The patch is now applied,
all 12 planning tests pass, and both demo drivers were rebuilt with the embedded
schema. The 49/92-character positive cases and malformed/93-character negative
cases pass. Final full CI after this approved fix passed in237.5 seconds (`evidence/ci-final.log`).

Specification edits are limited to the previously approved `scope` and
`completeness` enum additions and this newly approved cover-reference alignment.

Task run `20261030193516-task_cards-4853` reached its automatic cap after two
attempts. The first had 22 deterministic failures; revision removed invented tests
and nonexistent context paths, leaving two failures from the truncated lifecycle
reference. After the approved schema correction, an agent-authored proposal preserved
all 17 tests exactly once, restored the exact signatures without an invented
Repository argument, specified SQLite/SMTP/HTTP composition and existing context
files. Manual attempt 3 escalated with 14 verified completeness findings, including
positive “No issue” observations. A fresh normal review of that same prior candidate
accepted manual attempt 4 with no verified blocker. No override was used.

TASK-001 invitation estimates 300 changed lines and 11,038 context tokens;
TASK-002 HTML sign-in estimates 250 lines and 10,635 tokens, each against an
18,214-token budget. The first story is Carded. The second story used an assignment hint of 15 update, 5 view and 2 latency cases.
Run `20261030214816-task_cards-4204` passed on automatic attempt 2. Completeness
review identified two truncated edge-case notes; the revision added complete
follow-on sentences and the second review returned no findings. The original
fragments remain alongside the complete sentences. No finding was overridden.

| Card | Changed-line estimate | Context tokens / budget | Tests |
| --- | ---: | ---: | ---: |
| TASK-001 invitation | 300 | 11038 / 18214 | 10 |
| TASK-002 sign-in HTML | 250 | 10635 / 18214 | 7 |
| TASK-006 progress update | 220 | 13246 / 18214 | 15 |
| TASK-007 coordinator list | 160 | 12027 / 18214 | 5 |
| TASK-008 HTTP routes/latency | 250 | 12178 / 18214 | 2 |

A later clarification save raced with first-story acceptance. The exact accepted
artifact was restored from a backup matching the ledger's canonical SHA-256
`9f5d6a037de6d7d3a30a0a9d6e905033e3ae663f9081761b6b71e404dc5f01b2`.
The persisted cards already matched it. Later clarification proposals remain separate
and unapplied; they are not claimed as reviewed. Defects-only reviewer guidance was
written after that acceptance and applies to subsequent calls. The timing and recovery
are audited in `evidence/task-review-timing.json`.

## Model results and interventions

The local model is Ollama `qwen3.8:27b`, reasoning disabled, configured context
32768. Pilot-only budget_ratio is 0.8 after repairs could not fit at 0.6; no model
service definition changed. Repairer output was restored from the old pilot's
6000 to shipped 8000. Playback and wireframer were raised to 8000 after truncation;
test-lister to 6000. The interview round cap was restored from 1 to default 6.
Shipped prompt defaults were not changed.

The audit preserves model work and agent-authored corrections separately:

- Backlog answers replaced the model's horizontal/P0 plan with the user-selected
  vertical slices. Queue capacity 100 and health warning above 20 stayed independent.
  Story-set run `20261030132643-story_set-d9d5` needed trace, digest/performance,
  observable outcome and retry-counter corrections; manual attempt 7 passed both
  lenses. A helper bug injecting `documents:null` was fixed.
- Playback initially truncated/timed out with no accepted output. Supplying the
  accepted backlog as mandatory input fixed the missing context. Meta-level review
  answers required reopening and re-splitting; the re-split copied the prior content
  but missed 19 traces. Agent-added matching planning traces passed both lenses in
  `20261030150633-story_set-66a8`, while preserving STORY-001–008 IDs.
- Story analyses passed first attempt with seven/eight scoped requirements. The
  second incorrectly superseded frozen R-CON-011 with R-STY-015. The dependent call
  was stopped; new scope validation and writer guards prevent recurrence. A typed
  Rust recovery helper restored only that record from the checksum-verified baseline
  and reinstated prior contracts approval only after every artifact hash matched.
  The invalid analysis ledger and legitimate story decisions remain preserved.
  This was recovery, not a new contract approval or review override.
- Human wireframe corrections removed invented step names and an unsupported action,
  added visible Start/Mark Done/terminal states, and restored error/empty variants
  dropped by regeneration. A complete five-frame proposal passed normal author and
  faithfulness calls, with one repair grouping dashboard steps by user. Pilot
  reviewer guidance clarified presentation versus JSON payload; required behavior
  and evidence rules were retained. No severity or finding was overridden.
- Original test lists passed with 17/22 cases. Human corrections narrowed irrelevant
  traces, corrected token/duplicate IDs, made the enqueue condition explicit, changed
  a two-user race to two requests by the same owner, and supplied a reproducible
  measurement protocol. That protocol uses 100 warm-up/500 measured requests at
  concurrency 50, retaining the original 200/500 ms p95 targets; these are agent-chosen
  test-harness parameters. Revised lists passed normal reviews. Two dangling prose
  fragments were then removed without changing cases or assertions.
- Card generation exposed guessed file paths, invented/duplicate tests and a public
  signature change. The permitted automatic revision stopped at the remaining schema
  inconsistency. The file-inventory source fix and first-story human proposal address
  those issues; the proposal passed ordinary review as recorded above.

At the 30 October checkpoint there were 73 completed M10 client-call logs / 79 HTTP
attempts, totalling 9168.2 seconds of client elapsed time, not wall-clock duration. Roles:
5 answer-analyst, 3 interviewer, 3 playback, 12 repairer, 33 reviewer, 2 story-splitter, 5 task-carder, 4 test-lister, 6 wireframer. Cancelled calls without completed
client logs may be absent. This was substantially human-assisted and does not
establish unattended convergence.

## Limitations and housekeeping

The real backlog diagrams still show epics as disconnected nodes rather than
membership groups, and an unlabelled checklist-to-dashboard edge leaves its role
boundary ambiguous. The authoritative backlog/contracts specify membership and
permissions correctly. Epics renders as a list because it is too wide. Evidence
validation can drop malformed findings and cannot prove the logical truth of a
model's contradiction claim; the AC alias defect was fixed, but semantic review
limits remain. M9's separately disclosed compilation/layout limitations remain.

An extra agent inspection found that the initially accepted TASK-003 placed ownership
rejection before nonexistent-user lookup despite T22's404, TASK-005 omitted an explicit
latency-test path, and incomplete edge-case fragments remained. A complete human
proposal corrected these issues, preserved every test/cover/signature, specified
adapter token validation and stopped forcing a potentially unsuitable SQLite index.
New run `20261030220107-task_cards-e489` passed deterministic checks, then exceeded
review context because the full proposal was duplicated in an author hint. The hint
was restored to its names-only form; normal manual attempt2 fit20323/22214 tokens
and accepted the corrected cards as TASK-006/007/008. No budget or review rule changed.

The reviewer raised one verified clarification as Q-STY-013 and dropped nine
unsupported findings. The question asks about types already defined in the frozen
API file, which is present in the card's context. The recommended answer imports
those exact existing types through pilot_app_core without changing signatures.
Automatic approval review rejected recording that answer, treating it as a product
decision requiring explicit user choice and citing the user's question preference.
Options were presented; no workaround or manual question-store edit was attempted.
The user subsequently chose option 1 on 5 November; the normal reviewed completion
and final gate results are recorded above.
See `card-followup-awaiting-answer.json`, the proposal and follow-up audit.

The task limit stays 300 changed lines plus the effective context budget. These
are planning estimates; real pilot task implementation and performance targets
have not been executed. Accepted card estimates are not validated by implementation.

Only main exists; no unused worktree was found. Inactive incremental cache batches
of 3.9, 4.1, 4.6 and a final2.6 GB were removed after completed builds, plus an 8 KB temporary
pnpm index. Binaries and evidence were retained. No M10 Docker resources were
created or removed; the last inventory showed the same two running unrelated
projects and no stopped stack. A Docker disk-usage read hung and was stopped,
without changing Docker data. No recurring cleanup job was created.
