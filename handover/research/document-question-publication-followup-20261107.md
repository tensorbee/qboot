# Document questions: complete-parent publication follow-up

This is an implementation design after the reviewed layer-playback continuation,
not new product approval or production activation. Preserve all settled behaviour.

The actual `conduct::accepted(SpecDraft)` path owns more than `drafting::apply`:
it writes draft files/questions, retains the exact model candidate for Redraft,
records the real review/report, records the same review against every written
document, advances review attempts and applies `Trigger::ReviewAccepted` from
Drafting. After releasing the publication lock, it currently creates automatic
questions from verified decision findings. The new parent must freeze that entire
transition together; do not stop after only the document renderer.

`drafting::apply` calls `playback::add_questions` for author questions, then allocates
real ADR IDs, renders canonical documents and preserves predecessor bytes under
`.qboot/docs/`. Current origin is `spec-writer`. Automatic finding questions have
origin `review` and retain `review_finding` / `review_source_run`. Keep those real
origins and the actual `spec_draft` ledger kind; do not relabel it as a round.

Do not naively concatenate two Changes batches. Both question producers write
questions.toml, its view and the same adhoc file; the second renderer would read
the old on-disk adhoc rather than the first frozen result. Collect the actual
question groups and render the canonical buffers once. Keep author temporary-ID
mapping distinct from critic prompts and preserve per-question source finding
identities. Derive generation pairs from those actual final buffers.

Preserve the existing Drafted outcome's author-question IDs while binding all
actual newly generated questions in provenance. Retain the original ordered
written-document list for historical retry. Review findings judged with an
explicit override do not silently become new automatic questions.

Before authoring, observe private review/candidate destinations, current generation
prefix and exact predecessor history destinations. Refuse unknown history collisions
and dirty/unregistered canonical destinations. Freeze actual candidate bytes (reuse
identical existing JSON bytes), actual mode and the final candidate metadata token.
Final STATE includes every document review record and the real layer transition;
checkpoint commits last. Approval remains a separate operation.

Use real Engine Draft/Redraft commands and normal mock author/critic plumbing.
Cover author plus critic questions in one operation, zero new questions, genuine
ADR allocation, decorated blocks, every output/checkpoint interruption, read-only
preservation, exact recovery without new calls, later answers, historical retry,
override, outside canonical/history edits and lost retained originals. Verify
whole-project Git/archive modes before production activation. Direct selected
finding questions still need an explicit framework origin, not a fabricated
accepted model ledger. Story wireframes need their own complete planning parent.

Implementation finding: the historical spec-writer origin is rejected by the
approved store format. The implementation uses its existing review value and
retains producer=spec-writer metadata; it does not extend the origin enum. The
actual shared question/ADR allocator defect is also fixed. See the document
continuation for separate actual red/green evidence and current validation state.
