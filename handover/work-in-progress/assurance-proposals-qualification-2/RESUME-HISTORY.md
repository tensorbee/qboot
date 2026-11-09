# Assurance proposal qualification 2 — preparation

M11 open; last fully verified commit 43b0a04. Qualification-1 failed in the full CI
core test stage with a reproducible existing-test stack overflow. No native build
started. Raw failure and its frozen 811-input manifest are preserved.

Correction: public Engine::run awaits a boxed private run_command future. Same async
API, locking, cancellation and outcomes; stage-sized state stays on heap. The exact
original failed test passes unchanged (4.69s) with the same CI/test stack settings.
A resource regression requires the public future <=8KiB (before:25,160 inline bytes).
Removing only the actual heap boundary makes it fail at25,296 bytes. Source restored
exactly; dispatcher mutation joins the prior19 current-source proofs (20 total).
The earlier128KiB layout probe passed and was not a genuine red result; the later
thin-dispatcher8KiB bound is the new resource requirement and failed before the fix.

ACTIVE restored dispatch/feature suites in a unified exec session, log
../assurance-proposals/restored-dispatch-and-feature-controls.log. Inspect the latest
session ID from the turn; no full qualification has started here yet. After those
pass regenerate bindings, audit exact four role/schema additions, update/review any
new source-hash image deltas, freeze all source (now812 inputs expected), then run
run-qualification.py serially. No concurrent source edits/builds/tests/model work.

All three real-Qwen trials stopped before assurance (reasoning exhaustion, two-attempt
limit, and normal-default cycle). Independent assessments and unchanged-target proof
are retained. No new real assurance call or whole-feature success. Qwen runtime was
unloaded before CI; helper count six, SMTP pilot stopped, production/typed activation
off. No question pending. Keep first qualification and all raw evidence unchanged.

## ACTIVE QUALIFICATION 2 — frozen source

Restored regressions all passed: dispatch1, assurance9 (32.98s), feature design12
(3.65s), task7, operator questions10, total39. Original unchanged deep core regression
also passed after stack correction. No stack limit/environment was increased.

Bindings refresh session43061 ended, test passed22.98s. Worker bytes still
12,446,320 / SHA30b00411c757e0fdd27a93d18e4566a72da38d8d327f660340de9b6f68767b1a.
Exact structural fixture audit passes (four new roles and five init paths only,
remaining SHA/hash-key order changes). Full fixture SHA changed, so initial exact
image-review reuse was refused. Fresh Sources20 passed6.9s; both new RGB contact
sheets reviewed, 11 changed-relative-HEAD images /22 hash-text bands. Current image
bytes are identical to the prior review after fresh rendering. Assertions/masks/
tolerances unchanged. New temporary Pillow venv removed1128 files/25,107,893 bytes.
The pre-image-review manifest and refusal record remain preserved.

FINAL frozen population812 inputs, SHA:
027ff6e2bd3185cd7e253153b32550f311f0a6e2baf36f30f781127473664af8.
Final input bytes equal initial qualification-2 freeze (fresh screenshots did not
change PNG bytes). Qualification-1 remains failed/historical. Last verified commit
remains43b0a04.

ACTIVE unified exec session **47198**, qualification-2/run-qualification.py. It runs
full cargo xtask ci, verifies all frozen inputs, then serial app build/ad-hoc sign/
strict verify/embedded PDF-DOCX smoke/admission. Check progress.json and full-ci.log
in qualification-2. All prior sessions have ended. Do not edit application/spec/
test/config inputs or run concurrent builds/tests/model calls. Source-changing
follow-up must wait for complete evidence and saving this checkpoint.

20 current mutation proofs: nine older guard/protocol/native/audit, three renewed
packet, seven assurance proposal and one dispatcher heap-boundary proof. Finish
script verifies every exact source hash. If a stage fails, preserve logs and diagnose;
never assemble partial passes. M11 stays open, original SMTP stopped, production/
typed activation off, accepted Qwen code helpers six, whole-feature not qualified.
No operator question pending; no push/merge/tag or refreshed transfer bundle implied.
