# Reviewed-round publication and question-generation continuation

M11 remains open. This continues `70fef88f1dd861641bce6b533e13fc3bb43247df`
on `m11-feature-design-proposals`. It does not restart the stopped SMTP pilot.

The production change makes one already-reviewed RunRound result recoverable for
catalogue-backed projects. The renderer runs once. Its entire output population
is frozen together with IDS, coverage, the real review ledger/report and STATE.
One versioned intent occupies the existing publication slot; no Sprint 0 approval
or execution history is invented. Read-only opening preserves the intent;
writable opening completes only its recorded before/after transition. Legacy
code/proposal decoding and payload reconstruction keep their existing behavior.

A new question-generation journal is exercised only through an explicitly
initialized development fixture. Production init passes `generation=false`.
Neither existing nor newly created production projects receive its marker or
anchors. Typed answer submission, correction, raw-input retention and activation
are still unfinished.

For that fixture, the real init plan creates the empty journal/checkpoint and
records both hashes in its initialization receipt. The actual final question-store
and round buffers produce immutable pair objects; the canonical rows carry the
review run and pair IDs. A bounded operation retains the complete producer and
metadata originals. STATE also witnesses the committed sequence and stable run ID;
a reset journal/checkpoint cannot silently create a new empty baseline. The stable
ID avoids a cycle with the receipt’s full STATE-output hash. The journal is published before canonical outputs; its
checkpoint follows them. Copying an object, adding a row reference or registering
a framework write does not create operation membership. Current canonical rows
remain the selector; the journal does not independently select a question.

The generation reader uses the Store's held root descriptor, bounded reads, exact
canonical ownership hashes and the committed initialization-bound prefix. It
checks operation membership, original producer buffers, current semantic context,
answer_ref and current block. Answer/status-only framework writes preserve that
binding. A repeated committed operation acknowledges its original outcome before
stale review checks and never restores an earlier answer or allocates another ID.

Recovery checks all required staged payloads and retained generation objects
before any additional rename. Before targets require their intact payloads;
after targets may have consumed them. Outside edits, missing objects/payloads,
links, changed object modes, foreign journal tails and an early checkpoint stop
recovery while preserving destinations and the pending record. Before the intent
is installed, every output must still equal its original baseline; matching
outside after-bytes cannot be adopted. These are guarded observations, not an
atomic compare-and-swap with an external editor.

Limits include a 16 MiB question intent, a cumulative 128 MiB publication read
budget, an 8 MiB/512-operation generation journal, 128 pairs per operation and
64 MiB shared reads for a generation lookup. Conservative refusal on a budget
limit is intentional; no packet or evidence is silently truncated.

## Evidence

- `atomic-round-runtime-red.log`: the original real RunRound ignored an injected
  publication interruption and returned success. The first green recovers it
  without another model request.
- `atomic-round-guard-red.log`: runtime failures independently demonstrate adoption
  of an outside matching target and earlier writes despite a missing later payload.
  The corresponding green covers both guards and all 15 ordinary write boundaries.
- `atomic-round-override-red.log`: a real critique-only operator override failed
  against stale original state metadata. Its green preserves the explicit reason,
  candidate, Overridden status and source authority. The separate fixture compile
  failure is retained and is not a behavioral red.
- `atomic-round-core-regression.log`: the complete core suite passed before the
  generation extension, including 389 unit tests and all integration suites.
- `generation-membership-red.log`: an actual reviewed round in an init-backed
  fixture originally had no generation operation/pair references.
- `generation-recovery-and-idempotence-red.log`: a committed operation retry failed
  after a later answer. `generation-recovery-and-idempotence-green-2.log` passes
  all eight focused checks, including all 17 generation write boundaries. The
  earlier attempted green failed on a fresh missing object directory; that raw log
  remains retained and is not claimed as a pass.
- `generation-complete-focused.log`: eleven focused checks pass, including empty
  batches, exact decorated contradiction blocks, inactive ordinary projects,
  copied pairs, missing evidence, links, modes and foreign/early metadata.
- `generation-membership-negative-green.log`: a valid newly retained replacement
  pair with the same semantics cannot borrow an old committed operation.
  Removing only its operation pair-membership comparison makes that independent
  runtime assertion fail in `generation-membership-mutation-red.log`.
  `generation-membership-mutation.json` records the restored exact source hash.
- `generation-prefix-rollback-red.log`: resetting both private generation files
  originally allowed an empty baseline. `generation-prefix-and-recovery-green.log`
  verifies its STATE prefix fix. `generation-final-focused.log` passes fourteen
  checks, including missing sequence/head and a held descriptor after root rename.
- `bindings-diff-audit.json`: all 45 generated exports reviewed; eight monotonic
  snapshot-version increments and SHA256/hash-key ordering differences only.
- `generation-dirty-round-red.log`: a valid actual model response originally
  registered outside meeting notes when a contradiction appended to an existing
  adhoc round. `generation-ownership-and-recovery-green.log` passes all fifteen
  focused checks after matching every affected round against its known ownership
  hash before retention/publication. The earlier fixture attempt dropped its mock
  server too soon and is not a valid behavioral red; its raw log is retained.
- `source-manifest.json`: 750 final input hashes captured after source restoration,
  the STATE-prefix fix and final generated-fixture refresh. `full-ci.log` is the
  current full validation run; check its exit before claiming full success. The
  stale-fixture failure and explicitly stopped pre-head-guard candidate remain
  separate, unchanged logs. The stopped candidate passed 398 core unit tests but
  was interrupted deliberately before source edits; it is not a complete CI pass.

Raw logs are retained byte-for-byte, including their original whitespace. The
historical feature-design full CI/native proof applies to its earlier manifest,
not automatically to these changed sources. No new local-Qwen coding helper or
whole-feature quality qualification is claimed; accepted helper count stays six.

## Verified current candidate

`full-ci.log` passes in 659.6 seconds: 401 core unit tests, 61 UI tests and
232 browser/performance checks, including p95 7 ms and 59.97 fps with at most
38 DOM rows. `full-validation.json` binds that result to all 750 matching source
inputs. The final fifteen focused controls include the affected-round ownership
regression. `final-membership-mutation-red.log` verifies the independent negative
again after all production guards; its exact restored source hash is recorded.

`native-validation.json` and `native-smoke.json` bind the same source manifest to
a 25.68 MiB macOS ARM64 bundle, strict local ad-hoc signature verification and
real app-embedded PDF/DOCX jobs (two/three units). Application SHA256:
`c8c3393138165f14c983c4008c24d09634c8d9ebf898567928b15940a073b812`.
Worker SHA256: `cc8960e9701c942519c36d44850311f5ab073bbb7f39b4f9d545dba8ecec79bf`.
This is development packaging, not GUI interaction, older hardware, notarization,
distribution or a renewed Linux/Windows claim.

All 45 regenerated fixture exports were reviewed: eight monotonic snapshot-version
increments; remaining changes are SHA256 values/hash-key ordering. Eleven Sources
baselines were inspected in both final contact sheets; changed pixels are limited
to receipt metadata/selected receipt labels. All twenty Sources checks pass.
Earlier images/logs remain separate and unchanged. No assertion, mask or tolerance
was weakened. Both disposable image-review caches were removed after inspection,
reclaiming about 150 MiB in total; active build caches and other projects remain.

## Next implementation dependencies

Extend the same complete-publication protocol to genuine analysis contradiction,
playback, document and reviewed-finding question producers. Lifecycle writes must
preserve pairs; semantic/reference/block changes need successor generation.
Legacy synthetic category answers remain volunteered information and must not
be laundered into asked-question provenance. Only after all producers and recovery
paths are covered may new-init generation/typed intake activation be enabled.

Then implement versioned answer/clear/correction commits and exact projections,
V1 information-journal compatibility, typed Engine/IPC/editor identities and
analysis consumption of successor input events. The detailed staged contract is
`../../research/typed-answer-generation-stages-20261106.md`.

Feature microtasks, independent skill/guard selection and receipts, automatic
Qwen implementation, sprint verification/review/close, cited source synthesis/wiki,
remaining UI and renewed platform/release acceptance remain M11 work. They are
not supplied by this backend generation slice.

## Resource upkeep

The current inventory has only the active qboot worktree. No qboot Docker stack
was created by these tests, and the six listed running containers belong to other
projects. They were preserved. The active volume reports about 1 TiB available;
there was no confirmed obsolete owned stack or worktree to delete this time.
