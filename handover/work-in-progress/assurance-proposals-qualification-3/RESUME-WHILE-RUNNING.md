# Active M11 continuation

M11 remains open. Last fully verified commit: `43b0a04` on
`m11-feature-design-proposals`. The assurance proposal implementation and dispatcher
stack fix are uncommitted. No operator question is pending.

## Active process

Unified exec session **90145** runs `run-qualification.py` serially: full
`cargo xtask ci`, source recheck, macOS app build, local ad-hoc signing, strict
signature verification, actual embedded PDF/DOCX smoke and evidence admission.
Read `progress.json`, `full-ci.log` and `run-qualification.log`, then poll that session.
The driver PID is **47202**, recorded with its exact argv in `owned-process.json`.
Verify argv again before signaling it. On an explicit pause, TERM reaches the
handler, which stops its current child process group and preserves completed logs.

Do not edit application/spec/test/configuration inputs or run concurrent builds,
tests or model calls. All earlier sessions ended. No other agents are active.
The Qwen runtime loaded by these diagnostics was unloaded; installed weights remain.
Any stage failure stops the sequence. Preserve it and diagnose; partial runs are
never combined into a pass.

Frozen population: **812 inputs**. Final manifest SHA256:
`027ff6e2bd3185cd7e253153b32550f311f0a6e2baf36f30f781127473664af8`.
Use `capture-final-inputs.py --check` to verify the complete population and bytes.

## Current implementation

Typed private assurance proposals bind exact retained feature design/task versions,
complete original sources, observed skills/guards and every planned write surface.
They have deterministic citation/population/coverage checks, five mandatory blind
critics, separate named-question assessments and bounded repair. Every complete
serialized assurance request has a 6,000-estimated-input-token cap. Draft review
provides no skill/guard promotion, executable proof, approved plan or code authority.

Public `Engine::run` now boxes a private command future, preserving its async API,
locking and cancellation. A resource regression bounds its inline future to 8 KiB.
The prior future occupied 25,160 bytes. Removing only the heap boundary makes the
regression fail at 25,296 bytes. Exact source restoration is recorded.

Focused evidence passed: dispatch 1, assurance 9, feature design 12, feature tasks 7,
operator questions 10 (39 total). The original deep core test passes unchanged after
the stack fix (4.69s), with no stack-limit increase. The first qualification failed
that same test with a reproducible stack overflow. Its 811-input freeze, raw CI
failure and focused reproduction remain in qualification-1 and the parent unit. Qualification-2 passed the workspace
Rust tests but stopped before snapshots because cargo-insta was missing.
The initial exploratory 128-KiB layout check passed; it is not claimed as a red test.

The admission script checks **20 current-source mutations**: nine earlier native/
registry/protocol/audit proofs, three renewed packet proofs, seven assurance proposal
proofs and the dispatcher boundary proof. Original raw logs/backups remain unchanged.

## Bindings and images

Bindings refresh passed (22.98s). Prepared debug worker: 12,446,320 bytes,
SHA256 `30b00411c757e0fdd27a93d18e4566a72da38d8d327f660340de9b6f68767b1a`.
All 45 fixture exports differ from HEAD only in the four exact new prompt statuses,
four prompt init paths, one schema init path, hashes and hash-key ordering.
Nine legacy fixtures without prompt copies preserve their existing customised=true
status; init-based fixtures contain defaults and report false.

Fresh Sources checks passed (20 tests, 6.9s). Both exact RGB contact sheets were
reviewed: 11 images changed relative to HEAD, confined to 22 source-hash text bands.
Qualification-2 rendered and reviewed them again. Qualification-3 verifies exact
unchanged fixture and PNG bytes and reuses only that bound visual evidence; it reruns
complete CI. Assertions, masks and tolerances are unchanged. The temporary image tool was removed (1,128 regular files,
25,107,893 logical bytes). Initial/final qualification-3 source bytes are identical.

## Real-Qwen results and next work

Three synthetic Engine diagnostics stopped before assurance: reasoning exhaustion
(380.792s, 3 calls), a two-attempt diagnostic stop (371.396s), and a normal-default
cycle at task attempt 3 (427.276s, 19 calls / 23 requests). No generated design/task
or target code was manually rewritten. The supported no-thinking control completed
LLD reviews but did not establish reliable task-critic meaning. Independent assessments
and exact driver sources are retained in the three qwen-assurance research folders.
A separate host compiler oracle disproved the primitive-addition replacement claim
in both explicit overflow modes; this is no confined qboot compiler qualification.

After complete CI/native qualification succeeds, inspect and admit the evidence,
update the main handovers and save an authorized local commit. Then continue the
small task-review/execution slice described in
`handover/research/feature-task-critic-followup-20261108.md`. The next unit must wait
until this source is qualified and saved. Production generation and typed activation
stay off, the original SMTP pilot stays stopped, accepted Qwen code helpers remain
six, and whole-feature Qwen qualification remains outstanding. No push, merge, tag
or refreshed transfer bundle is implied. Historical continuation notes are retained in the preceding qualification folders.

## Qualification-3 prerequisite correction

The original temporary cargo-insta installation was absent. Pinned cargo-insta
1.49.0 is now installed normally at /Users/atulsharma/.cargo/bin/cargo-insta, SHA256
f9a9336ec27d700fe6f51c30392389cd31bcd9446b77bc89a66d1779d8038f3d.
Its owned temporary compile output was removed (691 files /178,439,641 logical bytes).
The installed tool remains for ongoing CI. Evidence is retained in qualification-2.

A tested preflight now runs before compilation/extraction: required executable paths,
Cargo/Rust/compiler component/pnpm versions and pinned cargo-insta availability.
Its missing-tool, failed-probe and pinned-version controls pass. tool-preflight.json
records real versions and binary provenance; no stub/replacement is used. No app
source changed for this correction. The frozen812-input manifest and all20 source
proofs remain current. Qualification-2 is a failed whole run and is not combined
with this fresh run. No new source/binding/image regeneration was needed; exact
visual reuse bindings are recorded separately.

ACTIVE session90145 / driver47202 is in full CI. All prior sessions, including
47198 and installer90114, ended. Read current logs before any new action. If the
run completes successfully, execute publish-checkpoint-notes.py only after checking
qualification.json/native-validation.json, then save the authorized local commit
and continue feature-task reviewer work. No push/merge/tag or new transfer bundle.
