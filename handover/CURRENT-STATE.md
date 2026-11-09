# M11 current state — 9 November 2026

Unqualified continuation after the saved checkpoint: smaller assurance surface
classifications are being implemented. See [active work](work-in-progress/assurance-classification/RESUME-STATE.md).
The validation below applies to the saved source commit, not these later edits.

M11 is open. Qualified application source: `05f946abda5928c560938f76fe981e8200b640f3` (`05f946a`).
Branch: `m11-feature-design-proposals`. Local commits are authorized; push, merge,
tag and a refreshed transfer bundle are separate actions.

Read this file first. Earlier checkpoint narratives remain in the other handovers
for history; they do not supersede this state or authorize replaying old commands.
No build, test or model process is active at this checkpoint.

## What is qualified

Private feature task proposals use dedicated planner, repairer and reviewer prompts.
All complete serialized author, critic, repair and output-retry requests enforce the
unchanged 6,000-token input cap, including schema and history. Custom prompts cannot
omit required source, candidate, failure or history slots. Task proposals check
estimated limits, exact planned test identities/ownership, dependencies and source
freshness; they do not establish actual executed line counts or test results.

Private task format v2 retains full original inputs and the exact lossless model
representation. Only duplicate engine indexes are omitted from model text; normative
source content stays intact. Reopening checks both representations, the planner on
the first attempt, the dedicated repairer on later attempts and the engine-owned
literal-evidence schema. Rehashed role/schema/source substitutions are refused.

Feature critics can quote exact logical JSON string values, including quotation
marks. JSON escaping no longer causes a genuine quote to be rejected. Candidate
fields stay separate; source values cannot become candidate excerpts; question
reviews stay inside their original pointer. Retained replay binds the same source
views with a versioned rule. No fuzzy matching or arbitrary document unescaping.

[Full qualification](work-in-progress/feature-planning-qualification-1/qualification.json):

- 851 unchanged source/configuration/validation inputs; full CI passed in 1,934.8s.
- Both 529-test core passes succeeded: 460.40s and 455.23s; 23 native guard controls
  per pass. All 61 UI and 242 browser/performance checks passed.
- Observed keypress p95: 4ms; scrolling: 60.03fps; maximum DOM rows: 38.
- 27 deliberate current-source guard mutations failed their independent controls;
  original bytes were restored exactly. This is developer evidence, not live guard
  promotion or trusted proof reuse in a managed project.
- All 45 fixture exports audited; only three new prompt roles, three initialization
  prompt paths and one schema path are structural additions. Other differences are
  hashes/key order. Ten Sources PNGs / 20 bands reviewed as exact hash-text changes.
- The 27.97 MiB macOS app passes strict local ad-hoc signature verification and real
  embedded PDF (two pages) / DOCX (three paragraphs) jobs. Native GUI interaction,
  other desktops, general compiler/process-tree execution and distribution signing
  are outside this evidence.

Source manifest SHA256:
`fb213a5247ef7c34e43a1413435f829610edccdc388eee93c0e3438869394ed7`.
The manifest records the source predecessor c532ea6; its exact file hashes establish
what was tested before the new source commit was created.

## Actual Qwen result

[Latest frozen trial](research/qwen-scoped-task-repair-20261109/independent-assessment.json):
247.179s, 14 call records / 16 logged attempts, 15 with HTTP output; all 494 source
inputs unchanged. Qwen's dedicated task repair corrected the new-file path marker,
and all five task critics ran. Gaps rejected two invalid quotations before a
corrected third. Two real missing overflow-check execution settings remained major
advisories: existing policy sends only blocking findings to automatic repair.
A reviewed private draft is not an execution-ready or approved plan.

Assurance authoring then stopped before HTTP at 7,201 estimated input tokens
(cap 6,000). No assurance output or target code was generated. No generated design,
card or target was manually repaired. The owned model allocation was unloaded;
installed weights remain. Model defaults were not changed by the diagnostic.

Accepted real-Qwen code helpers: six. Whole-feature Qwen-only qualification: false.
Production generation and typed-answer activation: off. Original SMTP pilot: stopped
and unchanged; do not restart it until the smaller-task workflow is ready and the
operator revisits that choice.

## Continue here

1. Implement [smaller complete assurance units](research/assurance-composition-budget-next-20261109.md).
   An offline classification-output prototype fits 5,283 estimated tokens with every
   source/user message unchanged. It is not implementation or an HTTP success.
   First preserve all original inputs, use small output schemas and enumerate every
   required unit in the engine. Qualify author, review, repair, retry, composition
   and retained replay without increasing caps or weakening checks.
2. Implement [required-obligation preservation](research/contract-obligation-preservation-next-20261109.md).
   An earlier real LLD repair deleted a required conditional test intention and all
   five critics accepted it. Exact task test-name ownership cannot recover a lost
   design obligation. Corrections of wrong/duplicate initial intentions still need
   evidence; do not blindly freeze every generated mistake.
3. Add explicit verification variants and qualify the confined compiler/process-tree
   boundary. Missing settings, skipped/zero tests or unavailable execution cannot
   count as a pass. Keep the approved restricted-copy/read-only-tool/local-service
   policy; no unrestricted fallback or access to originals/control sockets.
4. Finish independent skill/guard/fixture meaning and applicability review, promotion
   and proof ownership; exact feature-plan ID reservation, approval and recoverable
   publication; bounded execution packets/dependency outputs and serial execution;
   as-built evidence, sprint review and close.
5. Complete typed intake/lifecycle, cited synthesis and the guided document/answer
   conversation, then qualify ordinary owner intent/answers through a whole feature
   using Qwen alone. Frontier-authored helper cards or repaired targets do not qualify.

The detailed earlier checklist remains in [execution plan](M11-EXECUTION-PLAN.md).
The [unit record](work-in-progress/feature-task-repairer/README.md) links executable
reds, positive controls, exact source mutations and all actual model limitations.

## Settled operating choices

- Generated projects use `docs/` recursively for original documents/transcripts.
  Keep versions, source spans/timestamps and provenance; produce cited drafts for
  vision, HLD, LLD and wiki areas. Drafts do not approve policy or behaviour.
- Support Markdown, text, text PDFs, DOCX and timestamped transcripts; flag scans
  and audio for extraction. Qwen must ask about ambiguous source meaning.
- Every operator question uses plain English, useful options, an exact recommended
  option with a specific reason, and free-text entry. Never auto-select an answer.
- Run approved ready tasks automatically; stop for decisions, failed guards or
  exhausted repairs. Evolve domain/technology skills and checks; security/workflow
  duties need guards. Ask about changes to approved behaviour or policy.
- Code/configuration/guard work needs executable red-first checks. Documentation and
  skills need applicable guards plus citation, prose and meaning-preservation review.
  Invalid mandatory feature evidence retries within the existing bound, then stops
  unreviewed. Preserve severity and legacy blocking/advisory policy.
- Keep Sprint 0 cards in `sprints/sprint-0/tasks/`, linked from the plan, preserving
  backlog approval. Test disputes may contain no code files; ordinary changes must.
- Use exact source-checked small edits for large files. Copied-project restoration
  is an explicit action with a verified preview; read-only opens never repair files.
- Sprint close updates completion/design/sprint records. Git operations remain
  separately authorized actions. The four-theme switcher is already implemented.

Pilot endpoint/SMTP choices and older evidence are retained in
[transfer decisions](CLAUDE-TRANSFER.md); do not ask the operator to settle them again.

## Validation and cleanup discipline

Use stable Rust explicitly and serialize builds, source mutations and model trials.
Freeze sources during actual model runs; retain raw failures and exact source bytes.
Do not trim immutable logs to satisfy whitespace checks or combine partial failed
qualification runs into a pass. Run complete `cargo xtask ci` before a new verified
checkpoint and the relevant native checks when claiming packaged-worker evidence.

This unit removed its owned temporary Pillow environment (26,240,069 file bytes).
Docker reports no reclaimable resources: six other-project containers, all images
used and 31 active volumes. Only the active worktree exists. Preserve those resources,
installed weights, active caches, the stopped pilot, transfer bundle and raw evidence.
