# Complete-publication read admission

This continues the fully verified `a88cb5f` checkpoint. M11 remains open. The
previous 750-source CI/native qualification is preserved in the sibling
`question-generation-continuation/`; it does not automatically qualify these
subsequent changes.

A real RunRound with 24 registered reference documents exhausted the cumulative
128 MiB read quota after some outputs had been published. Reopening repeated
already-completed consistency checks and could exhaust the quota again before
finishing. `read-population-red.log` demonstrates the actual pending result;
`legacy-fixture-recording-red.log` retains the capture run. The model returned one
valid batch; this was a writer resource-admission defect, not a model failure.

The owner now measures one full consistency pass with its existing shared quota,
accounts for before/after size growth, remaining consistency checks, per-write
observations and final verification/cleanup, and refuses an operation that cannot
finish before installing an intent or renaming an output. Completed outputs need
no replayed write/check; all nominal fault checkpoints remain. Remaining writes
still receive fresh whole-transition checks. Final verification still checks
every recorded result. This is bounded I/O admission, not an atomic comparison
with an external editor; outside edits can still interrupt safely.

Recovery decodes the same intent buffer already charged to the quota, preserving
the v1 encoding. A captured real pre-fix intent recovers its four remaining
outputs with no model attached. The original archive is immutable. The portable
archive removes only macOS AppleDouble/xattr transport metadata; every logical
project byte and mode is verified unchanged in `legacy-fixture-proof.json`.
The recovery test checks its fixed SHA256 before extraction.

`read-admission-portable-green.log` passes all 17 focused publication controls,
including the original 15 ordinary and 17 generation interruption boundaries,
source ownership, invalid membership, prefix reset, held-root reads and retries.
`read-admission-clippy.log` passes strict lint before the fixture-only portability
change. `core-regression.log` passes the broader core suites at that quota checkpoint,
including 403 unit tests. The subsequent analysis continuation has a separate
409-unit/core integration pass. Typed/generated production activation stays off;
analysis/playback/framing producer coverage and the rest of M11 remain open.

The framework now emits a recovery notice only if a pending record actually
exists. A resource refusal before publication is reported through its normal
error instead of telling the operator to reopen a nonexistent recovery record.
No source, test, assertion, mask or tolerance was weakened. All raw failures and
the original captured archive remain unchanged.
