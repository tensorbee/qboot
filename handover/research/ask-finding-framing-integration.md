# Small reviewed framing operation for AskFinding

Read-only integration map, 6 November 2026. No code edits, builds, tests or model
calls. Uses the current Engine/review seams and the isolated work's shared
four-field OperatorQuestion: question, why (including recommendation reason),
proposed_default exactly equal to an offered choice, and 2–6 options.

## Keep the current action; replace its unsafe conversion

`Engine::run(Command::AskFinding)` currently calls synchronous
`conduct.rs::ask_finding` (around 1091). It resolves `review::panel` by artefact
and displayed finding index, checks `verified()`, then calls
`finding_questions`. That helper invents question/default wording from claim/fix.
Replace that fallback with a small async framing operation; retain the existing
Ask me instead button and resulting canonical ad-hoc question.

1. Make `ask_finding` async and await it in Engine dispatch. Resolve from a fresh
   `Project::load`, not just the watcher's cached project. `review::panel` sorts
   findings and selects the latest *critiqued* attempt, which need not be the
   ledger's last attempt. Use its displayed selection to find the exact immutable
   finding and originating attempt; do not index `ledger.attempts.last()` directly.
   Pin source run ID, attempt artifact hash, finding hash and ledger bytes.
2. Preserve scope from that source ledger (`vision`, etc., or `story:STORY-NNN`).
   Check `layer_of(ledger.scope)` agrees with the requested layer. Never replace a
   story scope with `layer_key(layer)` when publishing the question. Unsupported
   execution scopes need an explicit supported resolver, not a guessed scope.
3. For real displayed-selection freshness, extend AskFinding with the expected
   review run ID and selected finding hash, supplied by the existing panel UI.
   An index alone cannot distinguish a newly replaced panel. Keep the same user
   interaction; reject a mismatched binding and ask the UI to reload. Pinning only
   after receiving an index protects the in-flight call but not stale clicks.
4. If the selected finding already has valid structured framing from an accepted
   review, copy it verbatim after currentness checks. Fix-only or old string-only
   findings instead run the reviewed framer. Do not overwrite old FindingRecords,
   use a fix as the default, fabricate yes/no options, or rewrite the parent review.

## Reuse one normal review kind

Add one `Kind::QuestionFraming` (`question_framing` schema/role), with a focused
`conduct/question_framing.rs` helper. Reuse `review::Spec` and the existing
`Engine::review` wrapper; this keeps bounded repair, progress/model events,
cancellation, ledger/report/pending storage and escalation UI. Add its dispatch
to `Kind::of`, `spec`, `accepted` and resume handling rather than creating a second
review framework. A persisted binding alongside its pending artefact identifies
the original finding on retry; load and revalidate it instead of resolving a new
current index. Do not make this a QuestionBatch: framing does not advance rounds,
update coverage, or select new interview categories.

- `begin()` supplies the existing one-model-task guard and Cancel token;
  `client()` supplies the configured Qwen client. Failure/offline leaves the
  original finding unchanged. The source finding is input data, not an instruction
  to execute its suggested fix.
- Author inputs are the literal selected finding/legacy wording, its verified
  evidence identity, the exact relevant artefact and requirement/contract context,
  and the four-field contract. Use required, nontruncatable slots and charge actual
  rendered messages. The author proposes choices; it neither implements a fix nor
  answers on the operator's behalf.
- `precheck` uses the shared schema/OperatorQuestion validator. `verify` checks the
  bound source/metadata still match. `critique` renders the complete four fields
  and uses mandatory blind faithfulness/prose review against the bound context.
  Evidence allowed for the framing is documentary evidence, not fabricated code
  counterexamples. Repair receives the same literal context and contract.
- A blocking decision raised by the framing's own review must prevent publication.
  General `review::run` intentionally treats `asks()` separately from repair
  findings. Add a narrow framing-kind rule so such a finding stops/escalates;
  do not accept and recursively invent another operator question. Do not allow
  an override to bypass missing/invalid framing or stale evidence.

## Evidence and freshness without requiring all layers approved

Do not use `StageInputs::capture` as the sole witness: it requires all design
layers approved, while AskFinding operates during interviews/design review.
Extract/reuse the non-Sprint0 metadata capture already in `conduct::spec`:
catalogue currentness, catalogue metadata, actual registered member bytes,
state/ID allocator tokens and `context::{declared_inputs,inputs_observed,
merge_inputs}`. Add explicit source ledger/pending artefact/binding tokens.
`execution::require_current` already validates metadata even for a non-execution
scope. Include absence/population tokens where relevant and the exact new prompt
and contract inputs; arbitrary prompt customizations cannot drop them.

A historical `Verdict::Verified` is not fresh evidence of a current defect. The
source ledger's active state.review record must still match. Bind the actual
reviewed candidate corresponding to the selected critique's artifact_hash and
check current registered outputs/inputs. `FindingRecord.evidence` is a human
display string; it is not always lossless structured evidence. Do not parse it
back into a trusted evidence object. New findings can retain the original evidence
JSON; legacy ones can use the exact retained candidate and original verified
record as historical evidence. If that candidate cannot be recovered, or a later
repair superseded it, require a fresh ordinary review before framing. Do not
silently frame an already settled finding from an earlier critiqued attempt.

For acceptance, hold the existing publication lock, reload, revalidate the exact
binding/current review and `require_current`, then build one
`DiagramNewQuestion` from the validated OperatorQuestion and publish it through
the existing shared `playback::add_questions` writer plus `apply_reviewed` and
`record_inner`. That writes the same canonical Question, ad-hoc block, ID allocator,
generated index and provenance-aware review outputs. Category remains source
lens; framing's why remains its complete explanation. Capture a source-binding
reference on the new question for reproducibility/deduplication. Repeating Ask on
the same exact binding should return its existing Q ID rather than allocate a
second question. No new question tracker or automatic design approval is needed.

## UI and focused tests

`app/src/lib/drafting.ts::askFinding` currently uses `send(null, ...)` and displays
“Added” for any truthy outcome. Change it to a model busy state and toast success
only for successful question publication; an Escalated outcome must retain the
normal review UI and must not say a question was added. Inspector/DocumentReview
buttons and Q shortcut keep working, with the usual modelBlocked/read-only gates.
Pass the displayed panel run/hash through all call sites. An existing valid framed
finding need not incur a redundant author call.

Extend `tests/interview.rs::analysis_findings_that_need_a_decision_wait_in_the_panel`
and the drafting Q shortcut browser test. Cover: structured direct copy; fix-only
and legacy string reviewed framing; correct story scope; exact options/default/why
in row and block; original ledger unchanged; no fix-derived default; dropped
evidence rejection; stale displayed index/run; source artefact/ledger/allocator
edit during author or critique; superseded critique; missing retained candidate;
offline/cancel/failed framing publishes no Q; retry keeps original binding;
repeated Ask is idempotent; escalation does not show “Added”; free text still works.
