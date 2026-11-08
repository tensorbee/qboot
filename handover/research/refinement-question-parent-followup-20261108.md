# Test-list and task-card publication follow-up

Internal implementation note, 8 November. The story-split slice is frozen under
validation; do not change its source inputs while that run continues. M11 remains
open and production generation/typed activation stays off. This note records the
next existing producer gap, not a new product policy or completed capability.

TestList and TaskCards still use accept_planning followed by finding_questions
and a separate readiness transition. A verified critic decision can therefore
create a canonical question outside the complete planning save. These are genuine
model-reviewed planning parents; retain their actual test_list/task_cards kind,
story scope, artifact key and source review run. They must not borrow a wireframe
ledger or manufacture an accepted framing review.

The current test-list writer reads the story from disk and replaces only Test
list. The task-card writer allocates new TASK IDs, renders actual card files,
replaces the story's Tasks section, persists IDS and removes previously linked
card files. Both should expose a pure rendering step accepting exact retained
story bytes; reuse it for normal saving and replay. Capture those originals and
all removal subjects before the author starts. Do not reopen a partially saved
workspace to establish a new baseline.

The complete parent must include final story/card files, author-owned Drafted
outcome, actual retained candidate, ledger/report and per-artifact review records.
Collect verified critic questions before rendering their shared canonical store,
view and adhoc buffers. For TaskCards, questions allocate after the actual TASK
allocations; persist a single final IDS buffer containing both populations. An
accepted draft and a question semantic fingerprint confer no plan approval.

Readiness can reuse the frozen backlog inputs introduced for wireframes, overlaying
the exact final story and question outputs before deciding FinishRefinement. Keep
the same default priority and walking-skeleton population. New critic questions
must be included before that decision. Preserve an existing Review state, and do
not mint Approved or execution-plan state. Freeze STATE and generation checkpoint
last, after any exact guarded removals.

Task removals need an additional ownership check: an old Tasks link is not enough
to delete any TASK file in the project. Retain and parse each referenced original;
its ID and story marker must match the selected story. Missing, unregistered or
other-story originals stop before a model call or deletion. New candidate task
keys/dependencies must be checked before allocation to avoid replay panics.

Required controls: actual Engine Refine routes; critic-only and no-question saves;
real TASK/Q allocator order; every write/removal/checkpoint interruption; exact
human-section retention; historical retry after later answers; outside edits to
subjects or readiness inputs; missing retained originals/payloads; wrong-story
removal links; unregistered target collisions even when observed in the prompt;
missing required source population with a consistent envelope checksum; genuine
explicit override preserving source status/reason; existing planning/code-loop
regressions. Use positive and negative controls for new ownership checks.

After complete modeled planning parents, the direct selected-finding branch needs
its own explicit framework origin, not a fake model Ledger. The producer census
also records the legacy AnswerCategory input path and remaining lifecycle, mode
restoration, typed intake and event-aware analysis work before activation.
