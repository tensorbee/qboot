# M9 architecture and contracts report

Contracts were approved on 30 October 2026 at 08:50:47 UTC after the user
explicitly authorized a recorded one-run human override of model-only findings.
G4, G5, G6, G7, G11, G13 and actual D6 compilation passed. Qwen's review did not
converge: the override, extensive human edits and known implementation/diagram
limitations remain visible in this report and the pilot records. The user approved
the M9 milestone on 30 October 2026 with these deviations disclosed. M10 has not
started.

The candidate, ledgers, full request/output logs and verification evidence are
preserved in `pilot-m9-resume.tar.gz` with `pilot-m9-resume.sha256`. The original
`pilot-m9.tar.gz` and its checksum are unchanged.

## Implementation

The saved M9 implementation adds architecture/contracts interview categories and
headings, ADR allocation and reuse, entity/module contract forms, glossary support,
layer-wide context, `contracts:for` groundwork, the `interface_consistency` lens,
and warn-only Rust signature compilation. Core modules include `gates`, `drafting`,
`project`, `context`, `conduct`, `validators`, `review`, and `contracts_check`.
The contracts review key is `docs/contracts`, not a main Markdown file.

React's approval dialog renders the engine's layer-specific reports and D6
warnings; the inspector uses the layer's draft key. Rust-derived TypeScript
bindings and fixtures were regenerated in the saved implementation. Development
examples are `draft_try` and `playback_try`. This continuation changed only pilot
files, prompts, evidence and handover/report artifacts; no application source,
specification, test, binding, or screenshot baseline was changed.

## Acceptance checklist

| Criterion | Result |
| --- | --- |
| Mock architecture/contracts approval, ADR/glossary writes, review lenses, and stale propagation after approved vision changes | PASS in continuation CI |
| Rust contract signatures extracted and compiled against stubs, warn-only | PASS: current candidate has two Rust blocks and seven module/browser functions; only DateTime and Utc were stubbed |
| Real pilot architecture | PASS: approved 2026-10-27 23:16:26 UTC, frozen hash unchanged |
| Real pilot contracts | PASS with user-authorized human review override; approved 2026-10-30 08:50:47 UTC. Model convergence itself FAILED after six attempts |
| Full CI on this machine | PASS in 465.1 seconds: fmt, clippy, workspace tests, insta, bindings, lint, format, typecheck, 40 Vitest tests, 179 Playwright tests, schemas; no baseline updates |
| D6 inside review-loop Verify as specified | FAIL: implementation currently runs it at approval. Actual approval-time D6 and a standalone check of the preserved scratch crate both passed |
| Conditional lifecycle/cross-module diagram enforcement | FAIL in engine: ER minimum only. The pilot prompt explicitly requested and generated seven diagrams |
| M9 milestone approval | APPROVED by the user on 30 October 2026 with the listed deviations disclosed; no M10 work |

## Approved contracts and user decisions

Review: `20261029231406-spec_draft-8057`, artifact `docs/contracts`, status
`overridden` with the user authorization and reason saved in state.toml and the
ledger. Its stored JSON and approved files contain API, browser HTML sign-in,
database, email-queue and glossary documents. Its independent schema validation returned no issues. Both
Rust blocks compiled with Rust 1.97.1, stubbing only DateTime and Utc. This proves
compilation of the extracted signatures and declared types against stubs, not a
working implementation or real timestamp-library integration.

The user selected these pilot choices:

- Coordinator-only POST /api/progress/{user_id}/reset resets all five steps,
  including completed steps, as a separate exception to ordinary progress updates.
- Invitation emails contain a sign-in link that establishes the SameSite=Strict
  authentication cookie, using the existing 14-day AuthToken expiry.
- GET /health is public and returns only overall health. Operational details stay
  in logs; the frozen architecture's database/queue/age failure conditions remain.
- Queue capacity is 100 emails; reject an additional enqueue with HTTP 503 when
  100 are already queued. The unhealthy threshold above 20 is separate.

The first three were recorded as Q-CON-011 through Q-CON-013 through AskFinding,
SetAnswer and reviewed answer analysis. Q-CON-014 preserved the original five
endpoints alongside reset; active R-CON-024 through R-CON-031 capture the complete
API list and flows. The capacity choice was recorded as a human refinement of the
pending queue invariant and error contract, with its decision evidence preserved.
No machine-owned requirement/assumption/question/state store was edited by hand.

The human candidate also makes the Rust/HTTP boundary explicit: authenticated-user
context is an internal argument, HTTP response wrappers carry status and headers,
HTML sign-in is separate from the six JSON REST operations, and public health has
a binary response with no internal metrics. Glossary terms use the required list
format. These contract edits were written by the agent acting as the human; they
are not evidence of Qwen generating a correct bundle unaided.

## Real model environment and results

Destination: Ollama `qwen3.8:27b`, digest
`aaee06c39dcf2437cde036998d960e1fc1494b8191be7cc9657d01e509097813`,
Q4_K_M, llama.cpp runner. The source handover recorded MLX; this is a different
execution environment. A tiny readiness probe served 32,768 tokens, but actual
review calls used a server context of 262,144. qboot's configured context and
budget stayed at 32,768, with reasoning_effort = none. No Ollama service settings
or model definition were changed. D5 stayed the same model in separate blind calls.

CI used Rust 1.97.1, Node 24.16.0, pnpm 11.8.0, cargo-insta 1.49.0, and WebKit
27.2 / Playwright revision 2370. The initial development drivers were built with
Rust 1.99.0; the independent schema/compilation helper used Rust 1.97.1.
Linux packaging and Linux visual baselines remain unverified.

Continuation call logs since 2026-10-29 21:42 UTC contain 48 client calls / 49 HTTP
attempts: 37 reviewer, seven repairer, two answer-analyst, one spec-writer and one
playback call. Client elapsed time totals 3,695.4 seconds, excluding human waiting,
source-pilot calls and the tiny readiness probe. The real pilot was substantially
human-assisted and did not converge unattended.

| Review stage | Result |
| --- | --- |
| Original pending draft, human attempt 4 | Same semantic artifact as source attempt 3; all five lenses completed in 256 seconds, three verified blockers, cycle escalation |
| Original pending draft, human attempt 5 | Agent added reset/token/transition/stuck clarifications; five lenses completed in 346 seconds, four verified blockers, no_progress |
| First user-decision analysis | Accepted after two model repairs, 255 seconds; human inspection then caught loss of the original five endpoints |
| API-list preservation analysis | Accepted in 74 seconds, adding R-CON-024 through R-CON-031 |
| Regenerated seven diagrams | Accepted after four attempts, 1,209 seconds; one incomplete-JSON retry, 14 initial deterministic coverage failures, and three model repairs |
| New compact contract author | 2,657 output tokens; omitted three forms. Repair 2 corrected them; five lenses found four blockers. Repair 3 omitted forms again and escalated |
| New contract human attempt 4 | Forms, glossary, signatures, sign-in and retry corrections; compiled against three stubs. Five lenses completed in 191 seconds and escalated with five model-only blockers |
| Human attempt 5 | Explicit HTTP/user-context boundary and binary health; compiled against two stubs. Five lenses escalated with four blockers, including an undefined queue capacity and logically inconsistent critiques |
| Human attempt 6 after capacity choice | Schema, G5/G6 Verify and compilation passed; five lenses completed in 547 seconds and escalated with 12 model-only blockers |

The latest critics include claims that a full queue of 100 might not exceed the
health threshold of 20; that HttpResponse<String> is a second standalone type
rather than an instantiation of the declared generic; and that async Rust
signature-only module functions are pure and cannot perform their stated effects.
Other findings repeat distinctions already stated in the artifact. Location of
quoted evidence is not proof that these claims are logically sound. The full
findings remain in the ledger, without manual severity changes or deletion.

## Human interventions in this continuation

1. Verified and restored the original archive to /tmp/qboot-m9/pilot-m9, inspected
   state/ledger/pending JSON, and performed a tiny local model readiness probe.
2. Reformatted pending JSON before Fix it myself to trigger the watcher, without
   restarting the author accidentally. Old-run attempts 4 and 5 are preserved.
3. Corrected forms, API signatures, glossary and later reset/token/transition/stuck
   details as described above. One seven-trace paragraph exceeded the schema's
   six-tag limit; removed its redundant tag and independently validated the JSON.
   The manual resume precheck had not caught that limit.
4. Asked the user the three design questions, recorded the selected answers
   through engine actions, and reopened the interview. IngestAnswers was blocked
   by the unresolved document review. Archived the whole human draft and ledger,
   then deliberately discarded old run 20261027235126-spec_draft-90bf. This was an
   intentional restart after new user decisions; the earlier human work survives.
5. Inspected the accepted analysis and found R-CON-007 replaced without preserving
   its five endpoints. Set the pilot round cap to one to use the supported direct
   AnswerCategory action, recorded Q-CON-014, and ran another reviewed analysis.
6. Closed contracts again with G3 override reason `Contract categories are covered
   for the pilot.` at 2026-10-29 22:51:25 UTC. This is not a review override.
7. Tuned only pilot prompts: requested lifecycle/cross-module diagrams; required
   explicit forms, compiling signatures, nonduplicated trace arrays and a compact
   contract bundle; reduced spec-writer and repairer output allowances from 8,000
   to 6,000 tokens to leave more prompt budget. Shipped prompts were unchanged.
8. Inspected the seven accepted diagrams. ER, invitation/sign-in, and progress
   sequences use list fallback with warnings. The progress reset from InProgress
   was repaired. Clipped literal route labels and the missing successful-email
   outcome remain known review/diagram limitations, not fixes to claim.
9. Submitted two human corrections of the new contract bundle through Fix it
   myself, independently schema-checking/compiling before review. Added the
   separate browser module, proper declarations and glossary, explicit transport
   wrappers, actor context and validation mappings. No deterministic check was
   overridden and no pending artifact was manually declared accepted.
10. Tuned the pilot reviewer with generic consistency guidance: require actual
    incompatibility, omit findings that themselves say consistent/no change,
    distinguish allowed choices from contradictions, and use the stated
    Rust/HTTP/JSON mapping. Critic temperature, lenses, evidence validators,
    deterministic gates and tests were unchanged. The next review still failed.
11. Asked the user about queue capacity, recorded the selected 100-email limit,
    clarified the retry_count range and health wording, and submitted human
    attempt 6 to all five lenses.
12. Recomputed upstream hashes after the user decisions and again for the final
    candidate. They match the source handover exactly. Requested an explicit user
    strategy decision before any exception to the model-blocker override rule.
13. The user selected option 1, explicitly authorizing a recorded human override
    for this run and subsequent approval-gate checks. Applied it through the engine
    ResolveEscalation/AcceptOverride action, with the per-run spec/15 exception and
    failed model convergence stated in the reason. Did not edit ledger severities
    or bypass any deterministic failure.
14. Ran ApprovalGates, inspected every row including D6, then ran Approve. Both
    checks passed; the latter froze 14 artifacts at 08:50:47 UTC. Preserved the D6
    scratch crate and independently ran cargo check --offline against that portable
    source. Verified all three approval hashes and that backlog remains not_started.

## Verification and evidence

Upstream hashes remain:

- Vision: sha256:a7757389e73518f15c0dce6d0f18c006eddc5f941fd5e0d0fcef48effec7fb0f
- Architecture: sha256:d1e5fbf1a2427e2ea5827c99fe6cc508b53a5cc426a29f6680fcc5c52020637e

Relevant evidence inside the continuation archive:

- qboot-m9-ci-resume.log: passing full CI, 465.1 seconds.
- m9-contracts-resume.log and m9-contracts-human-edit-review.log: old draft resumes.
- m9-user-decisions-ingest.log and m9-api-list-preservation-ingest.log: reviewed
  user-answer analyses and preserved API surface.
- m9-contracts-diagrams-after-decisions.log: seven-diagram generation/review and
  rendered results.
- m9-contracts-draft-after-decisions.log and m9-contracts-8057-*-review.log:
  current bundle, human submissions and critiques.
- m9-8057-final-candidate-schema-compile.log: schema issues [], two blocks compile,
  DateTime/Utc stubs, no compiler problems.
- m9-upstream-hashes-final-candidate.log, m9-all-approved-hashes.log and
  continuation-call-summary.json.
- m9-contracts-user-authorized-override.log and user-authorized-review-override.txt:
  explicit user authorization and recorded exception.
- m9-contracts-final-gates.log and m9-contracts-final-approval.log: actual gate
  results and approval hash.
- d6-approved-scratch/: portable extracted Rust source and stub types;
  m9-portable-approved-scratch-check.log: successful standalone cargo check.
- user-approved-decisions.json, before-edit artifacts/ledgers, pilot prompt
  backups, and helper source. All real model call requests/outputs remain in the
  pilot's .qboot/log/calls directory.

The helper only calls existing public engine/validation functions. On another
machine, adjust its Cargo.toml dependency paths to the checkout before building.
The full CI and real model calls ran sequentially. No screenshot baselines changed.

## Final demo result

The user-authorized override was recorded through the existing driver and engine
before running these commands:

```sh
QBOOT_LAYER=contracts ./target/debug/examples/draft_try /tmp/qboot-m9/pilot-m9 gates
QBOOT_LAYER=contracts ./target/debug/examples/draft_try /tmp/qboot-m9/pilot-m9 approve
```

Both returned: G4 passes (no questions), G5 passes (37 statements), G6 passes
(five documents), G7 passes (three list-fallback warnings), G11 passes (two upstream
layers unchanged), G13 passes (nine reviewed artifacts), and **D6 Contracts compile
(warn-only): two code blocks compile, two stub types**. There were no D6 compiler
warnings or skips. The two stub types were DateTime and Utc.

Approval wrote `docs/reports/20261030-085047-approve-contracts.md` and froze 14
artifacts under contracts hash
`sha256:3960650d5823c4e43f19694804a02430566a03793a1348064547d9ac53dbc8bd`.
The review status remains overridden, visibly carrying the full user-authorized
reason; the 12 model findings remain in the ledger. This is human approval after
failed model convergence, not automatic acceptance.

Vision and architecture hashes still match the values above. Backlog remains
not_started and sprint0_ready is false. The project phase now points to backlog
as the next unapproved layer; no M10 command or implementation work was performed.

## Earlier human actions

These actions from the source pilot remain part of the M9 demo account:

- Accepted defaults for Q-ARC-001 through Q-ARC-006 and Q-ARC-008 through Q-ARC-010.
  Answered Q-ARC-007 that A-VIS-010 duplicated A-VIS-006. The later own-layer
  retirement rule prevents architecture analysis from changing frozen vision.
- Answered Q-ARC-011 that polling and email retries have independent timers;
  Q-ARC-012 that health fails above 20 queued emails or a 30-minute oldest email;
  Q-ARC-013 and Q-ARC-015 that retries use 5/10/20-minute delays with at most three
  retries; Q-ARC-014 and Q-ARC-016 that health also fails when the database is
  unreachable. Repeated questions motivated `contradiction_answered`.
- Forced architecture closes with reason `Architecture categories are covered for
  the pilot.` at 21:53:06, 22:01:17, and 22:29:20 UTC on 27 October. These were
  separate G3 close overrides, not review overrides.
- Retried architecture run `20261027220617-spec_draft-c157` with note `Give every
  adr document an adr_key such as tmp:1.` Discarded diagram run
  `20261027222922-diagram_set-aa82` after no progress and generated a fresh set.
  Vision was reapproved after the cross-layer retirement bug changed its frozen
  assumption hash. Architecture was approved at 23:16:26 UTC.
- Accepted defaults for Q-CON-001 through Q-CON-006. Answered Q-CON-007 that the
  five steps are fixed in code, Q-CON-008 that the three-day stuck threshold is
  independent of retries, Q-CON-009 with AuthToken fields and 14-day expiry, and
  Q-CON-010 with EmailQueue fields, nullable last_error, and retry_count 0–3.
- Forced contracts closes with reason `Contract categories are covered for the
  pilot.` at 23:23:58 and 23:35:46 UTC on 27 October.
- Started an earlier form-only human fix without a completed resume. On 29
  October the agent converted the API document to module form, added five Rust
  signatures, kept database/email documents in entity form, and corrected glossary
  metadata and formatting. Human attempt 3 hit the first-token timeout. A second
  invocation was stopped at the user's transfer request before recording an
  additional attempt.

## Spec issues and limitations

1. D6 is warn-only and currently runs at approval, not in Verify as spec/15 requires.
   This milestone cannot claim full Verify integration.
2. Answer analysis may retire only its own layer's assumptions. The saved spec/04
   already reflects this rule, which protects approved upstream hashes under G11.
3. Missing-ID coverage is scoped to the current layer. Contradiction evidence may
   still cite active upstream IDs.
4. `contradiction_answered` rejects re-asking a question answered by the same analysis.
5. TooLarge preserves the artifact and budget explanation when repair or review
   cannot fit. It does not solve limited-context convergence. The source repair
   needed about 12,239 tokens against an 11,660-token budget.
6. ADR redrafts with the same normalized title reuse their number; new ADRs allocate
   a new number.
7. `docs/contracts` is a review key, not a main Markdown document.
8. An earlier redraw lost all graph edge labels without the faithfulness review
   flagging it. No label-preservation fix is claimed.
9. A sequence label crossed a lifeline. No layout correction is claimed.
10. Frozen architecture repeats its health statement under Failure handling and
    Observability. The approved file was left unchanged.
11. Evidence verification proves that cited text/IDs locate, not that an alleged
    contradiction is logically sound. The reset and three-day-boundary critiques
    illustrate this limitation. Repeated invalid missing-ID findings also remain
    a real-model limitation.
12. Human resume prechecks did not enforce the schema's six-trace array limit in
    the original draft's human attempt 5. The artifact was corrected before
    acceptance, but schema enforcement
    on this path remains a limitation of the implementation.
13. `playback::required` requires only an ER diagram for contracts. It does not
    enforce spec/07's conditional state diagrams for entities with lifecycles or
    sequence diagrams for cross-module paths. The initial pilot had only ER; this
    continuation added three state and three sequence diagrams through prompt
    guidance. Engine-level conditional enforcement was not fixed.

14. The engine permits an override when failures are model-critique-only, but
    spec/15 section 3.4 limits overrides to advisory/major findings. The current
    findings were tagged blocking. The user explicitly authorized a per-run exception;
    it was recorded through the engine before approval. This does not change the
    general spec policy. No deterministic failure was overridden.

D9 remains proprietary/private. No Linux build is claimed from macOS results.
The user approved M9 on 30 October 2026 with these deviations disclosed. M10 is
the next milestone and has not started.
