# Volunteered categories and typed intake boundaries

Internal continuation design, 8 November 2026. The selected-finding sources are
frozen under CI; do not change them during that run. This note records the next
implementation dependencies, not a delivered workflow or a new approval.

## Actual legacy path

`conduct::answer_category` accepts a known category only at the round cap, then
calls `interview::answer_category`. That helper invents an answered ad-hoc question
("What should the design say about ...?"), allocates Q, trims the supplied text,
and feeds ordinary answer ingestion. It has no actual displayed model question,
choices or generation pairing. Giving that row an invented generation receipt
would misrepresent volunteered information as a question answer.

The existing `knowledge::store::inputs` journal is explicitly information-only.
InformationRequest already binds stable request/input IDs, exact raw bytes and an
expected previous event. Commit handles idempotence, predecessor CAS, immutable
source capture and recovery. These are useful data primitives, not a complete
Engine/UI route or an answer-projection transaction. The journal currently has
no AnswerBinding. InputEntry::evidence_version deliberately passes None for it.

The current `answer_analysis` schema requires QIDs for requirement sources and
default/skip assumptions. Its prompt asks for new question answers only. Merely
replacing AnswerCategory's writer with commit_information would leave volunteered
information outside the actual analysis loop. Passing INFO IDs as fake QIDs, or
inventing a synthetic question to fit that schema, is not an acceptable bridge.

## Coherent implementation units

1. Finish generation lifecycle and whole-project transport prerequisites before
   production activation. Meaning/reference changes need explicit successor pairs;
   status-only bookkeeping must keep the original semantic pairing. Real Git and
   archive restore must preserve or explicitly restore private modes without
   rebasing pending fingerprints, losing objects or resetting known heads.
2. Add an initialization-backed typed-input activation contract and known input
   prefix. Preserve legacy receipt/event encodings when new fields are absent.
   Existing data-only retention is not proof of canonical answer membership.
   Typed requests bind the actual generated row/block pair and the fingerprint
   seen when editing began; never substitute current values on submission.
3. Extend committed input events/projection with explicit answer, correction and
   clear operations, alongside information. Keep raw Unicode/whitespace originals.
   Clear is a durable event, not deletion of history or an empty information
   request. Predecessor CAS and stable request IDs must cover retries/navigation.
   Freeze canonical answer/store/status views and the event commit in one bounded
   recoverable owner. Independent source intake must not bypass a pending canonical
   projection through a second uncoordinated write path.
4. Add coherent Engine commands and scoped UI drafts for volunteered information.
   A category/layer is a routing hint, not a fabricated question or approval. The
   client supplies a stable request ID for the actual submit action. Correcting an
   input retains its source identity and names the expected predecessor event.
   Keep every option, recommendation and custom-answer path in plain English.
5. Add event-aware analysis under a compatible new schema/prompt contract. Pin a
   bounded explicit set of committed input events with exact citation versions;
   preserve real QID sources for actual answers and distinguish information/doc
   provenance. Retain review, meaning/prose/citation checks, category evidence and
   analysis cursor as one complete save. A request retry or failed analysis must
   not lose input or double-apply requirements. Process independent input without
   pretending that every source belongs to the current interview layer.
6. Switch the cap-category action only when the new information and analysis path
   works end to end. No synthetic Q allocation, read-only question block or made-up
   recommendation is needed for volunteered text. Receipt alone does not confirm
   coverage, close an ambiguity or change approved intent. Reviewed analysis and
   normal approval/invalidation rules still control those effects.

## Required executable controls

A genuine round-cap interaction supplies text and produces one durable information
receipt with no QID allocation or invented question. A retry preserves the same
request/event, a correction requires the actual predecessor, and raw originals
remain byte exact. Actual answers, defaults, skips and clears retain the exact
question/pair/fingerprint seen by the operator; stale meaning or location refuses
without replacing their draft. Copied rows/objects or reset journals cannot grant
membership. Exercise all event/projection writes, read-only opening and writable
recovery, competing pending owners, foreign edits and missing private evidence.

The real model context must contain the selected committed event versions and
citations, not a renamed QID or hand-written answer shim. Verify no-input, new-info,
correction, clear, multi-layer routing, analysis retry and later-source cases.
Unverified model inferences cannot become owner decisions. Requirements/coverage
advance only through the reviewed result; approved upstream changes keep existing
approval gates and downstream invalidation. Preserve old ordinary-project behaviour
until the complete new route is qualified and deliberately activated.

## Transport decision boundary

Git commonly loses private read/write modes while retaining executable bits.
Do not weaken existing 0600 guards to make copied projects open. Inspect the actual
project export/tracked-file closure and immutable receipts, restore only evidenced
canonical private modes through an explicit bounded import/repair operation, and
verify existing pending before/after tokens unchanged. Read-only open must never
repair. Missing provenance cannot be recreated from a matching-looking row or a
fresh empty journal. A real Git/archive test must establish these properties;
a folder-copy simulation alone is insufficient.

Whole-feature Qwen-only implementation qualification, cited wiki synthesis, feature
LLD promotion/microtasks, evolving skills/guards and sprint review/close remain
separate required work. Do not restart the stopped SMTP pilot from this note.

## Next implementation constraints from the actual input APIs

The 8 November allocation qualification leaves these sources unchanged. The
following are implementation dependencies, not delivered operations or approval
to activate the incomplete flow.

`TextSource::capture` and `InformationRequest::new` both reject blank text. An
answer clear can contain empty or whitespace-only raw bytes, so it must not be
smuggled through information intake, given invented extracted text, or represented
by reusing the prior answer's positive citation. Retain its exact raw bytes and
question binding in an explicit clear event. A clear withdraws the current answer;
it supplies no supporting factual passage. Existing nonempty extraction rules
and old source/receipt hashes must stay intact.

The current input event/checkpoint structures use version 1, deny unknown fields
and require a nonempty UTF-8 receipt for every event. A compatible answer-capable
event must explicitly distinguish answer, information and clear operations. Old
version-1 encodings and hashes remain readable unchanged. New evidence versions
must bind the committed event and actual AnswerBinding, not only the raw receipt.
Repeated identical text under a changed premise is a different answer version.

Use small implementation units with executable boundaries:

1. Initialization-backed input activation and a known durable prefix. Ordinary
   opening cannot create an absent anchor, reset history or adopt a manually
   written checkpoint. Production activation remains off during this unit.
2. Compatible event decoding, exact raw/binding retention, request idempotence and
   predecessor checks for answer, correction and clear. Positive and tampered
   replay controls must cover both old information events and new event types.
3. One recoverable owner for the event, current-input checkpoint, canonical round,
   question/status views and known prefix. Do not commit an input through the
   independent information writer while another owner is projecting its answer.
   Test every write boundary, outside edits, missing originals and read-only open.
4. Engine requests and scoped UI drafts that retain the request ID, predecessor,
   semantic fingerprint and pair/reference seen when editing starts. Navigation,
   reload or submit cannot silently refresh that context and overwrite the draft.
5. Event-aware analysis that selects exact committed versions, treats a clear as
   withdrawal, and retains the real analysis cursor with the reviewed canonical
   changes. Switch the category-cap action only when information reaches this
   same complete flow without allocating a synthetic question.

The generation journal currently permits status changes alone for an existing
question. A meaning/reference successor needs its own genuine reviewed producer
and retained predecessor before activation. Old answer events remain historical
evidence; they cannot become answers to the successor premise merely because the
question ID or raw answer text stayed the same.
