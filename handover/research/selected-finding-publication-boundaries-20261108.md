# Selected-finding publication boundaries

Internal implementation continuation, 8 November 2026. This refines the producer
census; it grants no new approval. Complete TestList/TaskCards qualification is
running against frozen sources. Do not change those sources until it finishes.

## Existing operation

`Engine::ask_finding` in `conduct/question_framing.rs` validates the displayed
artifact/run/finding, the current source ledger and the exact original dependency
observations. `Binding` already retains the actual verified finding, scope,
attempt hash, documents and metadata. A complete `question_prompt` passes the
operator-question checks and is copied literally without a framing model call.
This branch still uses `apply_changes`; its source review is not a new review of
the copied question. A complete prompt can originate in an escalated review.
The dedicated reviewed-framing branch remains a separate genuine model producer.

## Small implementation units

1. Add an explicit serializable selection origin in generation provenance. Bind
   the real source artifact/run/attempt/finding, observed source status, immutable
   source ledger and binding objects, and original STATE hash. A stable operation
   ID derives from the selection identity, not from a fabricated review. Keep the
   old origin encoding/hash domain byte-for-byte when selection is absent. Reject
   mixed selected/model authorities and incomplete operator prompts. Independent
   controls must reject a retained source ledger with a different finding, run,
   artifact, scope, candidate or status.
2. Reuse `Prepared::capture` for actual producer question buffers and immutable
   row/block pairs; add an explicit selection finish path. Existing modeled
   `finish` and `matches_review` keep their real Ledger semantics. The selection
   path stores no new accepted ledger, review report or artifact-review record.
   Its receipt retains the observed source review rather than changing its status.
   Both paths bind their exact output population and original object bytes.
3. Add a dedicated bounded pending owner, sharing `publication::Batch` and the
   existing single `publication.json` slot. Give it a distinct dispatch tag. Freeze
   original questions/allocator/STATE, canonical row/view/adhoc output, selection
   binding and final generation journal/checkpoint. Reproduce the literal complete
   question from the retained binding during validation; do not reconstruct its
   wording from a claim or fix. Exact expected output paths, IDs and pair membership
   must match. Require current registered public-write authority independently of
   source observations. Keep STATE before checkpoint and preserve private modes.
4. Connect only the complete-prompt branch when anchored generation is enabled.
   Historical projects keep existing behaviour until production activation is
   qualified. Resolve committed selection membership before current-source checks
   for stable retry, so a later answer or changed review cannot create a duplicate
   or revert newer state. A row-shaped object or selection extra alone is never
   membership. Deduplication must resolve the actual committed origin/pair.
5. Wire writable recovery dispatch and activity/file-change refresh. Read-only
   opens preserve the pending slot. Every replay requires the same exact original
   source witnesses, except explicitly recorded completed output writes. Changed
   outside inputs refuse; never recapture a fresh baseline or reconstruct missing
   private originals. Reuse caller-owned read quota and admit the whole operation
   before installing the intent.

## Required executable evidence

Start with a genuine Engine review that leaves a complete verified decision for
explicit AskFinding selection; check that this call makes no extra model request.
Assert actual canonical row/block membership, unchanged source ledger/status,
no new approval/review record and the operator prompt's literal options/default/
recommendation. Cover both accepted and escalated source status when legitimately
reachable, with no invented review authority.

Exercise initial checkpoint, every write and completion, then repeat the same
selection after an answer and after a source review advances. Check exact output
bytes/modes, immutable originals and stable operation identity. Missing/tampered
binding or source ledger objects, changed/deleted dependency or source candidate,
wrong displayed run/index/finding, other-scope membership, injected row extras and
incomplete prompt must fail before further canonical writes. An independent
mutation must demonstrate a meaningful origin or source-authority guard. Existing
modeled framing, ordinary recovery and old receipt encodings remain regressions.

After this parent, the census still requires the legacy volunteered-category
route, semantic/reference successor pairs, settled-question reuse and real
whole-project Git/archive transport before production generation/typed activation.
This document does not qualify these later features or whole-feature Qwen code.

## Identifier admission before production activation

The refinement reds exposed TASK-1000 despite the canonical three-digit format.
The qualified refinement slice bounds task allocation. Audit the other canonical
prefixes before activating generation: a shared allocator formatting width is a
minimum width, not a maximum, and unchecked increment can overflow an imported
u32 counter. Use executable boundary reds and fallible admission before each
producer allocates its complete ID population. Keep the specified ID format;
changing that format would require a separate product decision. Do not describe
the task-only guard as a completed audit of every canonical ID producer.
