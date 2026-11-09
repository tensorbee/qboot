# Dedicated feature-task review continuation

M11 remains open. Latest fully verified local commit: c532ea6 (bounded private
assurance proposals and command dispatch). It passed full CI1666.2s, both523-core
passes453.53s/463.91s,61 UI/242 browser checks,20 source mutations and native macOS
build/signature/embedded PDF-DOCX smoke. Working tree was clean before this unit.

Current unit: specialise feature-task review for proposed plans, preserving five
mandatory lenses, full original inputs, literal evidence admission, exact planned
test ownership, stale-source checks and bounded escalation. No policy/approval
transition or model-default change is proposed. Generic legacy reviews remain.
The real-Qwen negative controls motivate this: false new-file/context requirements,
invented failing checks and unsupported language/fix claims, alongside a real
missing verification-mode setup. No real whole-feature or assurance success yet.

First action: add a controlled real-Engine regression expecting a dedicated
feature-task-reviewer role and complete inputs. Run it against the unchanged loader
before implementing the role. Preserve the actual failing output. Then add the
scoped prompt, role binding/policy witnesses, positive/negative regressions and real
Qwen controls. Keep the original SMTP pilot stopped; production/typed activation
off; accepted Qwen code helpers six. No operator question pending.

The new actual-Engine regression failed before implementation with five recorded
role mismatches (feature-task-reviewer expected, reviewer sent). This is an executable
role-dispatch red, not an API compile failure. After adding the scoped prompt,
loader role/schema checks and default-policy binding it passes (3.14s). It checks
full input text, preserved state/IDs, retained critic replay and original prompt
witness invalidation. The stale-edit branch now uses a valid modified prompt.
Existing controlled fixtures are being updated only for the intended task-review
actor; LLD and unrelated generic reviewers remain unchanged. No test assertions,
review lenses or evidence checks are removed.

Resume 9 November: all 11 feature-task proposal tests pass (15.86s), including
custom prompts that omit source/artifact slots, wrong role/schema refusal before
authoring, and rejected invented failing-check evidence with bounded retries.
The earlier scoped suite passed 40 tests; no source guard was relaxed. Strict
core/model all-target clippy is running (session 56375; clippy.log). Next is a fresh
real-Qwen settled synthetic diagnostic with the new reviewer, no manual target or
generated-card edits, followed by independent output review. No full qualification
for this uncommitted unit yet.

The first fresh real-Qwen trial ended after 488.156s, 22 calls / 26 attempts, no
reasoning output. Required wrap test intent was deleted by LLD repair and all five
LLD reviews accepted it: independent semantic review failure. Task precheck caught
duplicate ownership/destinations and Qwen repaired the card. The new task critic's
gaps unit repeatedly used missing_id for an already cited ID, so existing bounded
admission stopped the draft unreviewed. No assurance call or new helper success.
See research/qwen-feature-task-reviewer-20261109/independent-assessment.json.
All 484 frozen source inputs stayed identical. The owned model runtime was unloaded.

Follow-up schema unit: actual Engine regression first failed on old review_findings
schema dispatch (schema-dispatch-red.log,1.96s), then a dedicated literal-only
feature_task_findings schema was added. Author, task roles and limits unchanged.
Capture/replay choose the schema from engine stage, never retained hash data.
First suite run passed10/11; the new request-shape assertion incorrectly inspected
oneOf rather than the documented server anyOf normalization. That assertion is
corrected, preserving its exact two-kind population requirement. No guard softened.

The new schema is now implemented and registered, with a sample and seven passing
model schema tests. New retained-task replay control and four existing critic-record
controls pass. Initial record-control compilation failed because its new fixture
missed the lens argument; corrected without changing production code. The third
command in that first wrapper was never reached (it also named a nonexistent test
target); the rerun uses the actual feature_proposals target. No failed run is reused
as qualification. Session 82670 is running the focused feature suites serially.
Next: run prove-schema-binding.py only after it completes, restore exact bytes,
rerun positive controls and strict checks, then a fresh real-Qwen control. Full CI
and native qualification still apply only to c532ea6.

Literal-only schema focused controls now pass: 43 feature/question regressions,
5 critic-record tests, 7 schema tests; restored critic controls, fmt, schema mirrors
and strict core/model all-target clippy also pass. Actual-source schema-hash bypass
mutation fails the cross-stage oracle; source restored exactly, source SHA
cfad320cdb31063d46eaf9c5c537d28b7589f3120e55713ef3f48e93387016b3.
The first mutation wrapper incorrectly expected a later generic-record assertion;
its raw failure is preserved. Corrected evidence wrapper passes with a separately
recorded child exit101 and proof JSON. No source/assertion guard was weakened.

Fresh real-Qwen trial started: research/qwen-task-literal-schema-20261109, session
shown in tool output. Its manifest freezes487 source inputs and archives18 exact
changed/untracked source files relative to c532ea6. Do not edit application/spec/
prompt/test source or overlap builds/tests while it runs. No full CI/native
qualification for this current unit yet. Next: inspect its actual outcome and
independently assess contract coverage, then implement complete task request caps
without silently removing normative inputs.

Active real-model session48825, qwen-task-literal-schema-20261109. Exact source
overrides are in source-overrides.tar.gz. An unapplied next-unit test draft is
task-budget-tests-draft.rs; it is NOT executed evidence. It covers custom author,
critic, repair and retry complete bodies/no-send logs. Review currently classifies
repair-side InputBudget as ModelFailure, unlike critic-side TooLarge; the draft
expects consistent TooLarge and will require a guarded correction. No application
source edits since the real-trial freeze.

Second real-Qwen trial ended312.516s,10calls/13attempts, all487 source inputs
unchanged. All three test intentions remained, task boundaries were repaired, and
faithfulness passed; gaps exhausted invalid source-only excerpts. This exposed our
new prompt's mismatch with the unchanged artifact-first evidence rule. Exact source
archive/raw calls and independent assessment retained. Runtime allocation unloaded.
Prompt/schema descriptions and sample are now corrected to candidate excerpts or
candidate/source contradiction pairs; no admission rule broadened. Task-budget
draft tests have been applied for executable red-first checks, not yet run.

Current next-unit implementation (unqualified): task author, critic, repair and
output-retry complete serialized requests now use input_limit Some(6000). All four
independent red controls failed on the original unbounded implementation. Repair
InputBudget now records TooLarge consistently with critic InputBudget. Formatting
whitespace removal alone left positive controls too large; task model_inputs now
removes only duplicate engine sources/approved_versions indexes, attaches visible
source SHA/basis and original_inputs_sha256, preserving every normative field/row/
source byte. Full originals AND exact model_inputs are saved in private task format
v2. Retained reader compares both against the original held design; rehashed model
substitution is tested. The new model_inputs.rs is bound into default policy.

A dedicated feature-task-planner uses one complete packet slot instead of redundant
legacy conventions/architecture/story/contract slots. Its actual-Engine role red
failed before implementation (planner-role-red.log). Default policy, asset pack,
developer trial hashes and scoped fixtures use it; legacy task-carder remains.
Reviewer/planner instructions and mandatory guidance are shorter with the same
constraints, explicitly forbidding code/test split cards and source-only excerpts.

Latest complete task suite:14/16 pass (concise-scoped-budget-controls.log). Remaining
controls: the original20-skill registry task request still stops TooLarge, and the
retry-boundary fixture became too small after prompt compaction. No registry count
or assertions removed, no token cap raised. Retry fixture now adds synthetic prompt
padding; it still asserts first actual requests<=6000 and refused retry>6000.
Large-registry diagnostic now retains the exact stop stage in assertion notes;
session31618 is running that focused test, log large-registry-budget-diagnostic.log.
Do not overlap builds or modify compiled source until it finishes. Next inspect
its measured request size and solve losslessly, rerun all16 tests, then all scoped
feature/schema/record tests, clippy/mirrors and source guard mutations. Prompt text
currently has a few missing spaces before numeric thresholds; correct naturally.

Task-budget-tests-draft.rs is now historical unapplied-draft evidence; applied tests
have since been split into independent author/critic/repair controls and adjusted
for the scoped planner. The two real Qwen trials predate these budget/projection/
planner changes; do not claim their outcomes qualify current source. No real-model
trial is running; owned model allocation was unloaded. Full CI/native validation
still applies only to c532ea6. Production/typed activation off, original SMTP pilot
stopped, accepted Qwen helper count six, M11 open. No pending operator decision.

All17 task controls now PASS23.87s (complete-budget-controls.log), including the
unchanged20-skill registry/256KiB assurance input control. Scoped task prose avoids
question-field checks absent from task_cards; all whole-task lenses and critic
question framing remain. Source-only real-input quote is rejected as candidate
evidence, with bounded retries. Rehashed author-role substitution genuinely failed
before its identity guard (planner-provenance-red.log); fixed with explicit expected
feature-task-planner role. Saved task model_inputs field and original inputs both
replay against the original held design. Private task format version2 is strict.

Two actual-source controls now PASS as negative proofs, restored exactly:
- tasks.rs source52a310d0fa4bca47448403646c6281b032c50b5ec08cf30828ec1da2609dd486;
  removing input_limit produces all3 independent author/critic/repair failures.
- tasks/model_inputs.rs source67baca8a6f85acda6f2785f4c0c74f2ef64d7b74de4d5380bb1b349da3976c8d;
  rewriting design summary fails complete normative comparison.
See task-source-guard-proofs.json, raw logs and byte-exact source backups. The
schema binding proof remains current for feature_critic.rs cfad320c... (unchanged).
Together with c532ea6's20 current-source proofs there are23 to recheck at full CI.

Source-restored final focused suites started: session from tool output, progress
final-focused-progress.json;49 feature/dispatch/question integration controls,
5 critic-record tests, schema mirrors (7tests), fmt and strict core/model all-target
clippy, serially. No full CI/native qualification yet. Next: inspect these results,
then a fresh real-Qwen diagnostic of the current scoped planner/bounded calls,
regenerate bindings/fixtures and review Sources snapshot differences, run fresh
complete CI/native qualification before committing. No live real-model run now.

Final focused validation now PASS:49 feature/dispatch/question integration tests,
5 critic-record tests,7 schema tests,fmt,strict core/model all-target clippy. Logs
and exact elapsed times are in final-focused-results.json. Both new actual-source
guard mutations and schema-binding mutation are restored exactly. No source edits
after that validation. Cleanup inventory: six running other-project containers,
31active volumes104.2GB, all images used, zero reclaimable cache; one active worktree;
no safe deletion candidates. cleanup-inventory.json records the observations.

Third fresh real-Qwen trial started: research/qwen-bounded-feature-planning-20261109
with scoped planner, corrected literal-first reviewer, v2 full-original/model-input
retention and complete6000-token task author/critic/repair/retry bounds. Its source
manifest and exact override archive pin current source. Session shown in tool output.
Do not modify application/spec/prompts/tests or overlap builds/tests/full CI while
this real-model run is active. It may take up to1200s. Inspect actual outputs and
meaning independently, preserve raw failure, then unload only owned model runtime.
Next: bindings/fixture audit, Sources screenshot review, fresh full CI/native run.
M11 remains OPEN; no new real-Qwen success yet. Full qualification/HEAD is c532ea6.

Continuation moved to ../logical-quote-evidence/RESUME-STATE.md after realQwen
revealed a genuine JSON logical-field quote mismatch. All current detailed state
and required proof renewals are there. Original23-proof set is partly stale after
that fix; do not claim all23 current until the listed renewals are complete.

Complete source-restored qualification now PASSES in feature-planning-qualification-1:
851 unchanged inputs; full CI 1,934.8s; both 529-test core runs 460.40s / 455.23s;
23 native controls per pass; 61 UI / 242 browser checks; p95 4ms, scroll 60.03fps,
max 38 rows; 27 exact current-source mutations. All 45 fixture exports audited,
10 PNGs / 20 hash-only bands reviewed. The 27.97 MiB app passes strict local ad-hoc
signature verification and embedded PDF 2-page / DOCX 3-paragraph jobs. Session
61518 ended successfully; no build/test/model job remains active. No native GUI,
other-desktop, general compiler/process-tree or distribution qualification claimed.
M11 open, production/typed activation off, original SMTP pilot stopped, helpers six,
whole-feature qualification false. Save authorized local checkpoint, update the main
handover, then continue smaller assurance composition and obligation preservation.
