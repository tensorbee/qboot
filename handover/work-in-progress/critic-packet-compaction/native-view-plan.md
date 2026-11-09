# Next source unit: engine-selected generation schema views

Implemented after two genuine Engine runtime reds. Full qboot-model tests, both
Engine schema-view integrations and 20 refinement units pass. Live diagnostics and
current-source mutation/broad qualification are recorded separately below.

Original motivation: the prior actual trial has eligible_ids:[] but
Qwen still emits cited R-CON-001. Both explicit-choice trials are preserved as
failures. The engine rejects them. Do not sample unchanged calls until favourable.

Keep the canonical request schema, strict validation, semantic admission, role,
original output/transport budget and complete-request input cap unchanged. Add an
optional typed per-call generation view. Native mode sends its self-contained
schema; prompt-only mode shows that schema. It is a generation hint, not new
admission authority: strict replies still validate against the canonical schema
and existing semantic guards. A mock server ignoring the view must follow the
original correction/retry path, which keeps existing tests meaningful.

Only register compatible known pairs. Suggested enum SchemaView has
ClassificationLiteral (base feature_assurance_findings) and CriticRefusal (base
feature_critic_correction). New bundled schemas are subsets: literal findings
retain original lenses/constraints and only excerpt/contradiction evidence;
refusal has only required cannot_correct, with the original string constraints.
Reject mismatched canonical names or missing view schemas before HTTP. Keep old
API signatures, calling the same private options path with view=None. A new
bounded per-call options struct avoids changing every ChatRequest/CallLimits
initializer or sharing mutable global view state. Record optional schema_view in
CallLog with serde default/skip-empty for backward compatibility. The exact wire
schema remains in every attempt log. Base schema hashes remain admission hashes;
a generation view can never make an invalid base response pass.

Apply ClassificationLiteral only when no active in-scope uncited ID exists AND
there are no current failing checks. Those missing_id/check forms are already
inadmissible; all other contexts retain the original view. Apply CriticRefusal
only for the selected missing-ID evidence field when eligible_ids is exactly
empty. Still make a real bounded model call; do not synthesize a response. A
forced refusal shape is not an independent model discovery or a passing review.

Add a genuine Engine runtime red that inspects actual native schema kinds and
refusal-only properties before implementation. Use the existing original actual
candidate/gaps fixture, with scripted empty/refusal controls clearly labelled.
Client controls must cover native and prompt-only view, unchanged strict base
validation (including ignored view), no per-call leakage, original budget/input
limits, backwards-compatible logs and rejected incompatible/unknown views. Copy
schemas to spec/05-schemas and assets; validate fixtures and subset constraints.
Keep project init/copy schema exports accurate; update fixture audit only for the
exact new schema paths plus source hashes.

Then one fresh component diagnostic against the unchanged original failed
candidate/critics should return the refusal-only form under native grammar. Label
16 replayed fixtures versus the new call. After that, a separate fresh author/five
critic classification trial may test whether literal-only generation prevents the
known false missing-ID route. Preserve every earlier failure and do not claim
whole-flow or whole-feature qualification from these scoped trials.

Current source before this next unit: independent eligible wrapper passes three
request/scope integrations and 19 refinement units; canonical rehashed-receipt
scope test passes. Qwen eligible function is rejected after its original two
attempts, actual-CoreError E0308 counterexample retained; no code from it adopted.
The wrapper is primary-written. Earlier one-line packet compaction and model-view
function were actual Qwen contributions pending broad current-source qualification.
Eight source mutation cases are prepared but not run. No model/build/test is active
at this note's creation. Bindings and full workspace lint predate recent changes;
full current-source CI/native and complete 45-test rerun are pending. M11 open,
activation off, original SMTP pilot stopped, no operator question pending.
