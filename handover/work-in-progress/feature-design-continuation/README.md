# Feature design continuation, 7 November 2026

Working branch: `m11-feature-design-proposals`, based on transfer commit
`0999ef6c32f5d36e1851f0ce7b869c53ded0b8f3`. The five-file approved-story patch is
already applied here. Do not apply it again. The original transfer bundle/main
checkpoint is unchanged. M11 remains open.

## Implemented on this branch

- The borrowed approved-story resolver checks canonical membership, exact loaded
  and approved bytes, parsed anchors, bounded reads and retained witnesses.
- The feature packet binds approved story/ACs and recorded upstream documents,
  selected canonical stores, observed manifests/source/guidance and explicitly
  missing or unclassified assurance registries. Rust `crates/<member>/src/` and
  member manifests are included. Unregistered uploads are not promoted.
- Reads have a 128-file/16 MiB phase quota, 1 MiB per file, at most 512 inventory
  paths and 12,000 packet tokens. The final assembled prompt must also fit its
  model budget. Required inputs are not truncated. Unsupported files remain
  explicitly uninspected; no relevance or guard-applicability certification exists.
- `ProposeFeatureDesign` is a real typed Engine operation. A dedicated schema and
  prompt propose LLD behaviour/AC mapping, interfaces/errors, state/data, boundaries,
  dependencies, assurance notes, test intentions, citations, questions and upstream
  changes. Five mandatory blind lenses follow deterministic checks and bounded
  repair. All five lenses review the whole draft using ordinary findings. Each
  question also receives its own prose assessment with the original pointer and
  complete normative inputs. Passing and failing assessments retain the full
  candidate hash; publication requires exact coverage of every question.
- The complete packet/candidate/ledger/blockers are saved as one immutable private
  `.qboot/features/STORY-NNN/proposals/<run>.json`. Approved files, IDs, sprint state
  and Git refs are untouched. Review acceptance never grants implementation rights.
  Questions and upstream changes remain proposals, not operator answers.
- Feature review kind/scope pairing, original resume identity/witnesses and source
  freshness are checked. Custom author/reviewer/repairer templates cannot omit the
  packet. Reviewers must receive the candidate; repairers must receive the
  candidate, failures and history. Every role receives the exact story parameter.

## Verification and evidence

The approved feature evidence-admission guard is implemented. Two real runtime
regressions failed before it was wired; all twelve feature integration tests and
four admission unit tests now pass. A single-check dispatch mutation produced the
expected runtime failure, then exact source restoration passed. Invalid evidence
retries only that critic under the configured model-output limit. Exhaustion records
an unpassed, unreviewed attempt with completed lenses only; valid negative findings
retain their severity and operator-stop semantics. Legacy reviews retain their
existing rule. New full CI/native qualification is pending for this guard source.

The prior v4 macOS ARM64 app builds at 25.19 MiB, passes strict local ad-hoc
signature verification and completes real embedded-worker PDF/DOCX jobs (two and
three units). `question-units-native-validation.json` binds the earlier result to all 746
source inputs. The later `semantic-guidance-native-validation.json` binds the
same checks to the refined reviewer guidance. Pre-guard v4 app SHA256:
`bc235a6fcd5cd99cb4d0baf28cc8fe598c968bc11b2b66e3a7e184939c6b9669`.
Embedded worker SHA256:
`cc8960e9701c942519c36d44850311f5ab073bbb7f39b4f9d545dba8ecec79bf`.
This does not claim native UI interaction, notarization or Linux/Windows validation.

Focused controls pass: five execution, eight source, eight packet and nine proposal
integration tests; six private resolver/packet/publication tests; seven
question-assessment unit tests; five model-schema tests. The first current full CI
(`question-units-final-full-ci.log`) passed strict Rust lint, workspace tests,
snapshots, bindings, TypeScript and all 61 UI checks, then failed nine Sources
screenshots (220 browser checks passed; three did not run). All 36 failure files
are retained in `question-units-browser-failure/`. Visual inspection and exact
pixel audits establish that all eleven baseline changes from the original
checkpoint are confined to receipt/version metadata rows. Source content and
original document hashes are unchanged. The 20 Sources checks pass after renewal;
no assertions, masks or tolerances changed. Refined-guidance full CI passed in
`semantic-guidance-full-ci.log` (986.4 seconds including model wait): 382 core,
61 UI and all 232 browser/performance checks, p95 = 4 ms. This is the exact v4
source, before the newly approved guard. `run-quiet-ci.py` delegates every step to real tools
with unchanged arguments, delaying only browser launch until both serial probes
finish. Its orchestration record captures the exact temporary scheduling wrapper,
real pnpm version, child exit status and cleanup. No check is replaced or skipped.

Earlier logs remain historical: `whole-lld-full-ci.log` reached 231 browser passes
but missed the strict performance threshold at p95 = 16 ms (required < 16 ms).
A quiet rerun passed all 232 checks at p95 = 4 ms. The first broader v1 run also
failed receipt screenshots, and `full-ci-paused.log` was deliberately stopped at
the user's pause request. None is relabelled as a green full run for this source.

Actual runtime reds precede kind/scope, resume binding, duplicate packet-input,
Rust-workspace selection and schema registration fixes. Single-check mutations
removed final packet freshness, citation-version equality and accepted-question
review coverage; the unchanged negative controls failed, then exact original
source bytes were restored. Separate runtime reds cover whole-design/question
routing, per-question units and required candidate context in custom templates. The
manifests and raw logs distinguish runtime failures from the initial test-code
compile mistakes and sandbox socket refusal. No test assertion was weakened.

The new real-Qwen run is in
`../../research/qwen-feature-design-diagnostic-20261107/`. It uses a fresh synthetic
approved story and automatic qboot packet, not the original pilot or an end-to-end
owner-intent qualification. The first citation restriction triggered repair; the
repaired draft reached critique. All five lenses returned no findings.
Independent debug execution exposes a problem with its unqualified total-function
claim. The draft does acknowledge debug overflow panics; do not misreport that it
denied them. The run completed in 704.5 seconds with seven logical/transport calls
and saved a reviewed private proposal. Independent semantic quality failed; this
does not increase the six accepted coding helpers. The exact result is in
`independent-assessment.json`. The compact
source delta was applied in scratch and all 29 hashes verified; scratch was removed.

## Still required

This branch has no feature-proposal screen, canonical question promotion/answer
activation, feature microtask generation/approval/execution, classified skills and
guards, or sprint verification/review/close. Private draft questions are not a second
canonical question tracker. Proposal resume/recovery UI and retention of structured
review failures when freshness prevents proposal publication also need work; raw
model call logs retain those requests/responses. Linux/Windows qualification, native interaction and remaining release acceptance
are pending. The current local native package check above supersedes older native
build proof only for this exact source.

Renew broad checks, inspect any generated receipt/image changes, record independent
Qwen findings, then continue the LLD → microtask → approved execution path. Accepted
Qwen coding-helper count remains six. The original Sprint 0 pilot stays stopped
until the smaller-task workflow is ready and the operator explicitly revisits it.

The revised reviewer instructions distinguish approved contracts from observed
signatures and challenge universal claims. v2 fresh generation controls are complete
in `../../research/qwen-feature-design-review-v2-20261107/`: the ambiguous case
exhausted its bounded review and remained unreviewed; the explicitly settled case
was cancelled after the 1,200-second harness deadline during its second review.
That positive control is inconclusive. Its reviewer requested clearer integration
test placement even though conventions already covered it; blocking severity is
debatable. A later direct comparison proved that the repairer returned the author's
unchanged candidate. It did not add clarification. Separate evaluation-correction
records preserve and correct the earlier human assessment; raw logs are unchanged. Neither result is a new coding qualification.

v3 read-only controls are complete in
`../../research/qwen-feature-question-units-v3-20261107/`. The unchanged ambiguous
question was blocked in 79.7 seconds (one logical call, two transport attempts),
with original question pointer and the same required-input hash as v2. All five
whole-design lenses accepted the unchanged settled candidate returned by the v2
repairer in
557.0 seconds (five logical/transport calls). No author/repair call or proposal
publication occurred. The settled candidate lacks a named test intention for
wrapping with overflow checks disabled; these controls do not certify exhaustive
boundary coverage. Fixtures had synthetic preapproved contracts, not real operator
approval. Changes in prompts, scope and concurrent load prevent causal speed or
quality comparisons. Exact raw calls, independent assessments and apply/hash-verified
source deltas are preserved. Console `budget=0` in this development adapter means
unset display metadata; actual request budgets come from captured configuration.
Never rewrite the accepted v1 diagnostic or relabel these controls as frontier-level
quality. Accepted coding-helper count stays six.

The unchanged v1 bad candidate passed a further v3 whole-design regression in
`../../research/qwen-feature-semantic-regression-20261107/` (588.8 seconds): two
source-attribution findings were minor and no lens challenged universal total-return
claims. Independent quality failed. That result produced an actual runtime red
before refining the model's correctness/severity and evidence instructions; engine
severity semantics remain unchanged. The paired v4 controls are in
`../../research/qwen-feature-semantic-review-v4-20261107/`. The unchanged bad candidate
now stops as unreviewed in 829.5 seconds, five logical/transport calls, with a verified
blocking internal contradiction from the gaps lens. No timeout, author rewrite or
publication occurred. Some other blocking findings still have nonliteral evidence
and are dropped; some suggested fixes remain inadequate. This is one specific
regression pass, not general reliability. The explicit-contract contrast passed all five lenses in 672.9 seconds, five
logical/transport calls. It retains minor findings about placement and wrap-mode
coverage. Its previously noted absent wrap-mode test intention means it is not a
certified gold candidate.

A concrete next-gate proposal is
[`feature-review-evidence-admission-20261107.md`](../../research/feature-review-evidence-admission-20261107.md).
The operator approved bounded retry of invalid mandatory feature-review evidence,
then stopping as unreviewed if it remains invalid. The feature-scope exception is
now implemented and focused controls pass; full renewed qualification is pending.
Legacy reviews retain their existing rules. This choice is settled; do not ask again.


Resource cleanup is recorded in `../resource-cleanup-20261107/`: nine obsolete
containers, four qboot images and dangling cache were removed; host free space rose
about 111 GiB. No stale Git worktree was found. Preserve active/unknown data and
immutable evidence; reclaim only confirmed obsolete owned resources.

## Portable continuation checkpoint

The separately named incremental bundle `handover/qboot-m11-feature-design-20261107.bundle`
contains this branch's commits after `0999ef6c32f5d36e1851f0ce7b869c53ded0b8f3`.
It requires that baseline history; it does not replace the original self-contained
`qboot-transfer-20261107.bundle`. Copy both bundles and checksums. After cloning the
original bundle as described in `handover/CLAUDE-TRANSFER.md`, from the new clone:

```sh
shasum -a 256 -c ../qboot-m11-feature-design-20261107.bundle.sha256
git bundle verify ../qboot-m11-feature-design-20261107.bundle
git fetch ../qboot-m11-feature-design-20261107.bundle refs/heads/m11-feature-design-proposals:refs/heads/m11-feature-design-proposals
git switch m11-feature-design-proposals
git status --short
```

The paths assume the bundles sit beside the new `qboot/` directory. Copy the
optional `.bundle.verification.json` record as well; transport files are deliberately
ignored by Git to avoid recursive bundles and self-referential checksums. Rebuild tools
and dependencies on the destination. No old `/tmp` path or removed Docker image
is required. A bundle verification record and checksums are kept beside the bundle;
no push, merge, tag or pilot restart is part of this checkpoint.
