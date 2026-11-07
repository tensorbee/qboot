# Private approved-plan authority seam

This is a partial Sprint 0 execution refactor toward the feature workflow in spec
16. It does not implement feature LLD/planning, registries, sprint review or close.
The preceding complete Sources/audit checkpoint remains immutable at
`../source-history-and-audit-rulings/`.

`AcceptedPlan` and `TaskRef` have private constructors/fields and cannot be
deserialized. Admission validates actual approval, original replayed inputs,
inherited freezes and exact plan/card hashes. A task card is parsed from the same
bytes whose hash was checked. All member reads share a finite byte budget; failed
lookups exhaust it. No current directory is adopted as a new baseline.

The plan borrows one loaded `Project`; a task handle cannot be supplied with a
second snapshot, including one loaded at the same root. Current consumers are
synchronous and operation-local. They do not retain a handle across writes or
awaits. A settled-input fence is an observation, not an atomic filesystem snapshot;
existing before/after model and publication witnesses remain mandatory.

Task views and code-completion checks reuse one resolved plan rather than taking
redundant whole-tree snapshots for every accepted row. Shared acceptance still
requires card/state identity. The task-state loader now rejects a decoded task ID
that disagrees with its filename. A two-existing-task regression reproduced the
previous completion-predicate error before this fix through real planning,
approval, red-first, freeze and implementation review.

Validation before integration used a fully isolated source tree/build cache:
357 core unit tests, 67 code-loop/planning/execution/interview tests and strict
Clippy pass. Seven new focused cases cover proposal-vs-approval, exact membership,
backlog substitution, outside edits, shared quota, project/snapshot identity and
retained task identity. Independent debit-removal, root-only snapshot matching and
shared-task identity mutations all fail at runtime; restored hashes are recorded.
The original refusing-admission stub failure and a setup compiler error are kept
separately; the compiler error is not counted as red-first evidence.

Only the five listed Rust files were copied into the working tree after checking
their predecessor hashes against the 717-source checkpoint. Full CI, app fixtures
and native/Linux renewal after integration are separate checks; see HANDOVER.md
for their current status. No Qwen call, original-pilot retry or Git action belongs
to this refactor. Accepted Qwen helper count remains six.

## Integrated validation

Full CI passes in 639.7 seconds: 357 core unit, 41 interview, 17 code-loop,
19 worker unit, five worker Engine, 51 UI unit and 232 browser/performance checks.
Offline Linux passes 429 selected tests and strict Clippy with all 335 inputs
hash-matched and networking disabled. Native build: 2m52s, 24.45 MiB, strict
local ad-hoc verification and two real embedded-worker PDF/DOCX jobs.

The initial integration CI failed only late native watch-observation positives.
The retained diagnostic reproduces initialization-era FSEvents arriving after an
inventory. Test-only explicit revalidation now uses fresh receipt/head selections
and exact raw-byte checks under one original deadline, retrying only precise
observation refusals. A deterministic real-worker barrier proves the branch.
Selection negatives reach the exact admission refusal; separately removing the
head or receipt predicate actually launches the child and fails at runtime.
No production epoch rule, deadline, guard or screenshot threshold was weakened.
Twelve Sources baselines renew only real extractor/receipt hash metadata after
the policy fingerprint changes. The fixture semantic comparison has no non-digest
changes. See native-watch-revalidation/ and the retained original failed CI/source.

The frozen source also records the user's clarified priority in specs16/17:
Qwen-led interview, reviewed LLD and qboot-generated precise microtasks. Those
feature/knowledge workflows are not claimed implemented by this resolver seam.
New question-framing/UI changes and typed-argv runner experiments remain isolated
and outside this checkpoint. There is no ninth Qwen helper fixture or pilot retry.
