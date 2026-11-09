# Bounded question review with complete source context

Active implementation design, not a completed feature or new approval policy.
Last qualified source:05f946a; handover:f3eb353. M11 open.

## Actual red

`repair-question-controls.log`: default/custom repair paths and other controls pass;
a single framed question makes whole-classification prose need6090 tokens.
Repeated default wording was shortened without dropping engine rules or source data.
`named-question-budget-diagnostic.log` now reaches the separate named assessment,
which needs6864 tokens (cap6000). The exact existing full question/projection
expectations remain in feature_assurance_classifications.rs. Do not increase the
cap, omit sources, remove the question assessment or relabel the draft reviewed.

## Proposed implementation

Keep the ordinary combined question path unchanged for legacy/design/full-assurance
callers. New classification questions use one logical unit with two blind actual
calls: an option projection and a wording/meaning critic. Both receive complete
original inputs, the selected original question and a parent candidate hash/pointer.
Neither sees the other's verdict. Retain both real call identities and raw responses;
never present an assembled logical DTO as one actual model response.

Use a strict question_projection schema for question_checks only, reusing the exact
existing check properties. Validate every option/primary label/extra commitment with
the existing ScopedCheck through a normalized internal DTO. Honest repair/uncertain
rulings remain admitted and derive blockers after admission. Invalid outputs retry
within existing client limits, then stop unreviewed. No author repair on an invalid
unadmitted review. The separate critic uses documentary findings with unchanged
severity; its negative findings and operator decisions retain their actual call ID.

A clean candidate approach is a nested one-attempt review::run unit:

- Add optional Spec.author_admission (None for all existing callers) so the projection
  receives normal client semantic retries before the one-attempt unit completes.
- Add Critique.literal_artifact (None elsewhere) so the nested critic's only candidate
  view is the original question, including exact logical strings, not projection
  rationale/labels. Render only that question. Keep complete source literals.
- Add optional Critique.question_projector (None elsewhere). Classification supplies
  a short projector and a short dedicated question-prose reviewer. Existing callers
  retain their combined question reviewer. Stage metadata/role/schema witnesses must
  include both templates before any author call.
- Add a dedicated internal feature question-unit kind: mandatory evidence admission,
  fixed documentary critic schema, one prose lens, no recursive question enumeration.
  The nested author is the projection; its precheck validates structure/anchors only.
  It must not treat an honest negative ruling as invalid or repair that ruling.
- Use max_attempts=1, no resume and no files written by the nested unit. A valid
  negative prose review returns its real findings to the outer classification loop;
  repair remains the outer classification author's job. Invalid evidence, a model
  failure, changed sources or missing critic maps to unreviewed outer work.
- Box the nested review::run await because this is async recursion. Preserve public
  Engine's existing bounded future and locking/cancellation/source witnesses.
- Bind unit inputs to original source text plus exact parent candidate hash and
  original question pointer. This prevents one question's passing response from
  substituting for another identical-text question. Show no other candidate fields.

AssessmentRecord can gain an optional skip-if-none split component. For a split
record, response_json/hash/schema_hash describe the ACTUAL projection response;
rule explicitly identifies split review. The extra component retains the real prose
FeatureCritic. Derive checks via an internal normalized combined DTO; do not save it
as raw model output. Input hash uses the explicit unit scope above. Legacy records
stay byte-compatible when the component is absent.

Classification replay must REQUIRE split records for every exact question pointer,
validate both responses against engine-selected schemas, reconstruct question-only
literal/evidence context, rederive blockers and require passing prose without changing
severity. Do not let retained data choose combined versus split validation. Require
all root author/critic, projection and prose call IDs nonempty/bounded/distinct.
Preserve exact full original/model inputs and canonical private file/mode checks.

## Required controls

The current one-question test should require both calls, one logical retained record,
full unchanged source context and<=6000 on EVERY actual request, no other candidate
field in question units, unchanged state/IDs, and a still-unanswered question/blocker.
Add missing/swapped/edited component, wrong pointer/parent/schema, stale sources,
invalid projection, invalid evidence, honest negative ruling and preserved major/
blocking prose findings. Missing half of a unit cannot pass. Partial failed units
remain raw call evidence and never become completed assessment records.

Then broader feature/question/dispatch/schema/fmt/clippy controls and fresh frozen
real Qwen as useful. Full assurance composition, skill/guard applicability/proof,
plan authority, execution and whole-feature qualification remain unfinished.
