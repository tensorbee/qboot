# Feature-design continuation, 7 November 2026

Implementation checkpoint: `d54179d769b5773278e99ec272ead7e6aefed668` on
`m11-feature-design-proposals`, based on transfer commit
`0999ef6c32f5d36e1851f0ce7b869c53ded0b8f3`. The resolver patch is already applied;
do not apply it again. Original main/transfer bundle is unchanged. M11 remains open.

The approved evidence-admission guard is implemented, passes focused checks and
live local-Qwen admission controls, and is included in the current native bundle.
Final guard CI passes in `evidence-admission-full-ci.log` (671.9 seconds): 386 core,
61 UI and all 232 browser/performance checks, p95 = 4 ms. All 747 source hashes match;
both diagnostic projects are unchanged and all temporary probe/CI wrappers are removed.
See `evidence-admission-verification.json`.

## Implemented boundary

- A borrowed approved-story resolver binds exact canonical Backlog membership,
  approved bytes, loaded raw hashes, parsed anchors and retained freshness witnesses.
- A literal feature packet includes story/ACs, selected canonical stores, recorded
  approved upstream documents, observed manifests/source/guidance and explicitly
  missing or unclassified assurance registries. Rust workspace member sources and
  manifests are included. Unregistered uploads are never promoted.
- Packet reads have 128-file/16 MiB phase quotas, 1 MiB per file, 512 inventory paths
  and 12,000 packet tokens. The final prompt must also fit. Normative inputs are
  never truncated. Unsupported paths remain uninspected; relevance selection and
  guard applicability are not certified. G11/StageInputs have separate capture rules.
- Typed `ProposeFeatureDesign` runs deterministic coverage/citation/question checks,
  five blind whole-design lenses and one independent assessment for each original
  `/questions/N`. Only the proposed candidate narrows for question units; required
  inputs remain complete. Passing assessments bind the complete candidate version.
- Custom prompts must retain the packet, reviewers must receive the candidate, and
  repairers must receive candidate/failures/history. Original scope/resume/source
  witnesses are retained rather than recaptured after outside edits.
- Mandatory feature critics validate allowed evidence and literal bindings before
  admission. Invalid evidence retries the same critic within the existing model
  output limit. Exhaustion stops unreviewed without author repair. Valid negative
  reviews remain negative; reported severity and legacy review rules are unchanged.
  Question check evidence derives from that exact response and selected unit only.
- Interrupted feature records are unpassed and list completed whole-design lenses
  only. Publication requires every question assessment and all five lenses on the
  exact accepted candidate. One immutable private record retains packet, candidate,
  ledger and blockers; it writes no canonical IDs, approved design, sprint or Git.
  Review acceptance is never implementation authority.

## Current verification

All twelve Engine feature-proposal tests and four admission unit tests pass.
Runtime red-first checks and single-check dispatch removal demonstrate enforcement;
exact restoration passes. Valid negative/operator-decision and negative question
assessment cases are admitted without retrying them until pass. Strict core/all-target
lint and generated bindings pass. The earlier two needless-borrow lint diagnostics
are preserved separately from the corrected pass.

All 45 fixture exports are structurally accounted for: hashes/receipt-key ordering,
one real role and two initialization paths. Eleven Sources baseline changes are
confined to receipt/version metadata rows; both contact sheets were visually reviewed.
All 20 Sources checks pass. No assertion, mask or tolerance was changed. Raw logs
and captured Playwright error contexts retain their original whitespace; the explicit
whitespace audit verifies every other committed file without normalizing evidence.

The final 25.21 MiB macOS ARM64 app passes strict local ad-hoc signature verification
and real embedded-worker PDF/DOCX jobs (two and three units).
`evidence-admission-native-validation.json` binds 747 matching inputs to source
checkpoint `d54179d`. App SHA256:
`f7cf83364260359ce137cdf5eb052263b99db7d1a66c653dd67cb41a7a3e850a`.
Embedded release worker SHA256:
`cc8960e9701c942519c36d44850311f5ab073bbb7f39b4f9d545dba8ecec79bf`.
This is development packaging, not native interaction, notarization or distribution.

`run-evidence-ci.py` runs real `cargo xtask ci`, delegating all pnpm calls to the
real executable with unchanged arguments. Only browser launch waits for both serial
model controls; no check is replaced or skipped. The orchestration record retains
the exact scheduling wrapper, tool version, child exit and temporary cleanup.

Historical v4 guidance source passed full CI in 986.4 seconds including model wait:
382 core, 61 UI and 232 browser/performance checks, p95 = 4 ms. Its exact source delta
reconstructs all 746 manifest hashes. Earlier failed receipt screenshots, the
p95 = 16 ms failure, quiet p95 = 4 ms rerun, compile mistakes, socket refusal and
user-paused run are preserved and never relabelled as current full success.

## Qwen evidence and limitations

- [v1 generation](../../research/qwen-feature-design-diagnostic-20261107/): automatic
  packet, bounded repair and five empty reviews saved a reviewed draft, but independent
  quality failed. The draft asserts unsupported approval/total-return claims while
  acknowledging debug panic. An exact-source overflow control disproves total return.
- [v2 generation](../../research/qwen-feature-design-review-v2-20261107/): sparse policy
  ambiguity stops unreviewed at the repair cap. The settled control times out during
  its second review. The repairer returned the author's unchanged candidate; it did
  not add clarification. Separate correction records preserve the original mistaken
  human assessment and prove equality; raw calls are unchanged.
- [v3 units](../../research/qwen-feature-question-units-v3-20261107/): the ambiguous
  question is blocked; the unchanged settled candidate passes five lenses. A separate
  [known-bad regression](../../research/qwen-feature-semantic-regression-20261107/)
  still passes incorrectly, with two minor findings and missed total-return claims.
- [v4 guidance](../../research/qwen-feature-semantic-review-v4-20261107/): an actual
  runtime failure precedes the targeted instruction change, with engine severity
  semantics preserved. The unchanged bad draft is rejected in 829.5 seconds with a
  verified internal contradiction; the explicit-contract contrast passes in 672.9
  seconds, retaining minor placement/wrap-test findings. Some other blocking findings
  have nonliteral evidence and are dropped under the then-current rule.
- [v5 admission](../../research/qwen-feature-evidence-admission-v5-20261107/): one
  faithfulness unit per unchanged candidate, same frozen executable, no publication.
  The bad case's invented quote is rejected; one retry supplies a valid blocking
  finding and remains negative (68.1 seconds, one logical/two transport calls). The
  explicit-contract contrast passes that unit without retry (141.6 seconds). The
  temporary executable is removed. These partial controls cannot establish whole-LLD
  acceptance; the normal Engine still requires all five lenses and every question.

These use synthetic preapproved projects, not real operator approval or held-out
features. The settled candidate lacks a named wrap-mode test intention and is not
certified gold. Local identity is observed, not a weight pin or Doctor qualification.
Concurrent compilation/load makes timings unsuitable for causal comparisons. Console
`budget=0` is unset development-adapter metadata; captured requests/configuration are
authoritative. Accepted Qwen coding helpers remain six. No target code is rewritten.

## Remaining work

Feature UI, canonical question promotion/typed answers, approved microtask generation
and execution, selective skills/guard registries, independent microscope and sprint
verification/review/close remain open. Preserve exact displayed/proposal/input
witnesses. Structured failure-ledger retention after freshness/cancellation and
resume/recovery UI need work; raw calls survive. Linux/Windows, native interaction
and remaining release acceptance are unqualified for this source.

The evidence stopping-rule choice is settled: bounded same-unit retry, then
unreviewed stop; valid negatives and legacy rules are preserved. Do not ask again.
The [guard design record](../../research/feature-review-evidence-admission-20261107.md)
and [source review](source-review-20261107.md) explain its limits. Literal citations
and repeated critics do not prove meaning. Continue toward explicit contract claims
and qboot-generated precise tasks, then a fresh owner-intent → Qwen-only feature
qualification. The original Sprint 0 pilot stays stopped until the smaller-task
workflow is ready and the operator explicitly revisits it.

Resource cleanup is recorded in `../resource-cleanup-20261107/`: nine obsolete qboot
containers, four images and dangling cache were removed, recovering about 111 GiB
at that check. No stale worktree was found. Other projects and unknown/data volumes
were preserved. Temporary proof trees, frozen probe and CI wrappers are removed;
retain active caches, immutable evidence, pilot and original bundle.

## Restore the portable continuation

`handover/qboot-m11-feature-design-20261107.bundle` carries this branch after baseline
`0999ef6c`. It requires the original self-contained `qboot-transfer-20261107.bundle`;
keep both and their checksums. Clone the original as described in
`handover/CLAUDE-TRANSFER.md`, then from the clone:

```sh
(cd .. && shasum -a 256 -c qboot-m11-feature-design-20261107.bundle.sha256)
git bundle verify ../qboot-m11-feature-design-20261107.bundle
git fetch ../qboot-m11-feature-design-20261107.bundle refs/heads/m11-feature-design-proposals:refs/heads/m11-feature-design-proposals
git switch m11-feature-design-proposals
git status --short
```

These paths assume bundles sit beside the new `qboot/` folder. Copy the optional
`.bundle.verification.json` record too. Transport files are ignored to avoid recursive
bundles/self-referential hashes. Rebuild on the destination; no `/tmp` path, local
binary or deleted Docker image is required. No push, merge, tag or pilot restart
is part of this checkpoint.
