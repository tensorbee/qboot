# Remaining question producers: publication follow-up

This is the next implementation design after the reviewed RunRound slice in
`../work-in-progress/question-generation-continuation/`. It grants no execution
or typed-input activation authority. Existing product choices remain unchanged.

The current narrow owner accepts only a real `question_batch` ledger. It cannot
be reused by changing a ledger kind to fit another producer. Keep the single
pending slot, descriptor-relative staged mechanics and exact before/after recovery.
Extend the operation/receipt origin types explicitly as each producer is added.

| Producer | Current concrete path | Required complete transition |
| --- | --- | --- |
| Analysis contradictions | `conduct::accepted(AnswerAnalysis)` → `interview::apply_analysis` | All stores/views, coverage, IDS, new adhoc questions, ledger/report and STATE; preserve existing questions' generation when only lifecycle state changes. |
| Playback questions | `conduct::accepted(DiagramSet)` → `playback::apply_scoped` | IR, text, notes, retained diagram history, playback metadata, question files/IDS, ledger/report and STATE; include guarded removals of dropped diagrams. |
| Document questions | `conduct::accepted(SpecDraft)` → `drafting::apply` | Draft documents and their question/IDS outputs, saved candidate, ledger/report, all document review records, layer transition and STATE. |
| Automatic finding questions | `conduct::finding_questions` after accepted document/planning operations | Actual verified finding prompts and source-run/attempt/finding identities, final questions/view/adhoc/IDS and STATE; include them in the parent's frozen transition when that parent owns their creation. |
| Reviewed framing | `publish_framed_question` → `question_changes` | Exact bound source finding and real framing review, question outputs, retained candidate, ledger/report and STATE. |
| Direct verified finding | `ask_finding` branch with a complete existing `question_prompt` | Authorized operator selection and exact source finding; deterministic stable operation identity, no fabricated accepted model review. |

Add analysis next. Its existing renderer changes answered-question lifecycle
status as well as allocating contradiction IDs. The RunRound preparer's current
strict rejection of every old-row change must become an explicit lifecycle check:
unchanged semantic context, canonical reference, generated block and provenance
references preserve the old pair. A meaning/reference/block change requires a
successor pair. Do not weaken this into accepting every changed existing row.

Freeze each producer's actual buffers once, then derive pairs from its final
question-store and round/adhoc buffers. Derive the generated-ID population from the
actual transition and require exact pair coverage. Retain the real source-review
kind, scope, candidate, metadata observations and authority; accepted overrides
keep their real reason/status. Framework origins bind the actual authorized
command/source selection instead of copying a model ledger.

The generic owner needs explicit removal before/after tokens for playback. Archive
original diagram history before removing its canonical files; preserve foreign
edits and update both ledger removals and STATE ownership. Recovery population
checks must account for recorded additions and removals without adopting either.
An empty producer result is valid and still commits its real metadata.

Keep the new STATE sequence/head witness synchronized with each committed journal
prefix. The stable operation ID avoids a receipt/STATE hash cycle and must never
select the current question. Canonical rows plus exact answer_ref remain the sole
selector. Init-backed anchors and existing V1 information bytes/hashes retain
their meanings; production generation/typed activation stays off until all these
producer paths and recovery tests pass.

For every added producer, use its real Engine command and normal mock author/review
path. Interrupt at every output/removal/checkpoint boundary. Verify exact recovery,
read-only preservation, no repeated model request, idempotent historical retry,
known-prefix loss, unchanged old pairs and decorated new blocks. Re-run existing
analysis/playback/framing workflows and code/plan recovery. Follow with typed
answer/clear/correction, durable volunteered-information routing and event-aware
analysis as specified in `typed-answer-generation-stages-20261106.md`.

Before production activation, also test whole-project Git/archive handover and
permission restoration against immutable evidence. Current development generation
objects use private modes; do not silently rebase any recorded pending transition
when transport changes those modes. Keep committed lookup and pending write
permission requirements explicit.
