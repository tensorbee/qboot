# 15 — Review system

Every artifact qboot produces is reviewed before it is accepted: questions, analyses,
diagrams, documents, stories, test lists, task cards, generated code. Review is not a
feature of some screens; it is the only path by which model output becomes an accepted
file.

## 1. Principle: reality is the second opinion

qboot runs one local model at a time. A model reviewing its own output tends to agree
with itself, defend earlier mistakes and, after 3–4 rounds, drift or loop. So qboot
does not ask the model "is this correct?". It replaces the missing second model with
three reviewers that cannot be argued with:

1. **Deterministic checks** — schemas, parsers, gates, compilers, linters, type
   checkers, test runners. Always run first; always authoritative.
2. **Evidence-bound model critique** — the same model in a separate, blind, fresh
   call with a narrow lens. A finding counts only if qboot can verify its evidence
   mechanically (§5). Opinion without evidence is advisory and never blocks.
3. **The human** — approvals (spec/03), escalations (§3.4) and test disputes (§4.3).

Ordering rule: **cheap deterministic → expensive deterministic → model critique →
human**. A later reviewer never runs while an earlier one fails.

## 2. What is reviewed, and by what

| Artifact (author role) | Precheck (cheap) | Verify (deterministic) | Critique lenses (model, §5) | Human gate |
| --- | --- | --- | --- | --- |
| Question batch (interviewer) | schema, `question_batch` validator | — | — | user answers |
| Answer analysis (answer analyst) | schema, `answer_analysis` validator | stores update cleanly | contradiction | round summary |
| Diagrams (playback, wireframer) | schema, `diagram_set` validator | G7 layout; every active requirement of the layer is cited by some element or listed as "not drawn" (G13a) | faithfulness | playback review |
| Layer documents (spec writer) | schema, `spec_draft` validator | G5, G6 | gaps, contradictions, ambiguity, testability | approval |
| Contracts (spec writer, contract docs) | as above | signatures extracted and compiled against stubs (D6) | as above + interface consistency | approval |
| Stories (story splitter) | schema, `story_set` validator | G8 inputs consistent | testability, scope | backlog approval |
| Test list (test lister) | schema, `test_list` validator | every AC covered (G9) | edge cases (evidence: a missing AC/transition ID or an excerpt) | story refine |
| Task cards (task carder) | schema, `task_cards` validator | G10; file paths exist or are declared new | completeness vs story | story refine |
| Skeleton (init) | — | G12 (`scripts/check.sh`) | — | init summary |
| Tests for a task (test writer) | parse/compile | **red first** (§4.2) | counterexample | test freeze |
| Code for a task (implementer) | parse/compile per language (§6.2) | build, lint, typecheck, frozen tests, full `check.sh` | spec conformance, edge cases | task acceptance |

Rows from "Tests for a task" down form the **code loop**. v1 runs it once, on Sprint 0
task cards, as the go/no-go experiment (M11); v2's sprint runner uses it for every
task. All other rows apply in v1 from the milestone that builds the artifact.

## 3. The review loop

One engine in `qboot-core` (`review::run`) drives every row of §2.

```
              ┌────────────────────────────────────────────────────┐
              │                     attempt n                       │
  Author ──▶  Precheck ──fail──┐                                     │
              │ pass            │                                    │
              ▼                 ▼                                    │
            Verify ──fail──▶ Digest ──▶ Repair ──▶ (attempt n+1) ────┘
              │ pass            ▲
              ▼                 │ verified blocking findings
            Critique ───────────┘
              │ no verified blocking findings
              ▼
            Accept                    Stop rules (§3.3) ──▶ Escalate (human)
```

### 3.1 States

| State | Who | Input | Output |
| --- | --- | --- | --- |
| Author | model, author role | task context (spec/02 §6) | artifact (schema JSON) |
| Precheck | qboot | artifact | pass, or failure digest |
| Verify | qboot runner (§6) | artifact applied in a scratch workspace | pass, or failure digest |
| Critique | model, one lens per call | artifact + the inputs it must honour, **not** the author's reasoning or earlier critiques | findings with evidence (`review_findings` schema) |
| Repair | model, `repairer` role | §3.2 | a complete replacement artifact (same schema as Author) |
| Accept | qboot | — | artifact written to the project atomically; review record |
| Escalate | qboot → human | ledger | review report; artifact state `needs_human` |

### 3.2 Context rules (context cleaning)

- Every state is a new, stateless model call (spec/02). Nothing from an earlier call's
  conversation, reasoning or prose is carried over.
- The repairer has its own system prompt (a correction engine, not the author) and
  receives exactly: the task, the inputs the artifact must honour, the frozen
  constraints (e.g. frozen tests, §4.3), the current artifact, the **failure digest**
  (§6.3) or verified findings, and the **attempt ledger**: one line per earlier attempt
  (what changed, failure signature). It never receives earlier attempts' full text or
  the author's reasoning.
- The repairer returns a complete artifact, not a patch, so it cannot leave the
  artifact half-applied.
- Critique calls are blind: they do not see who wrote the artifact, how many attempts
  there were, or other lenses' findings (prevents anchoring).

### 3.3 Stop rules

A loop stops and escalates when any of these hold:

| Rule | Default |
| --- | --- |
| attempts reach `[review].max_attempts` | 4 (Author + 3 Repairs) |
| the same failure signature (§6.3) occurs in two consecutive attempts | — |
| an attempt's artifact hash equals any earlier attempt's (cycle) | — |
| the number of failing checks has not decreased over 2 attempts | — |
| a repair modified a frozen input (frozen tests, approved documents) | immediate |
| model unreachable or output invalid after transport retries (spec/02 §5) | immediate |

Precheck failures go straight to Repair without running Verify (no wasted runs).
Schema-level retries inside one call (spec/02 §5, G1) do not count as attempts; the
loop counts artifacts, not HTTP requests.

### 3.4 Escalation

Escalation never discards work and never accepts silently. qboot writes the review
report (§7), marks the artifact `needs_human`, and the app shows an escalation card
(spec/09 §5.13) with the digest, the ledger and actions: **Fix it myself** (opens the
file; the loop resumes from Verify when the file changes), **Retry with a note** (one
more Repair with the user's note added to the context), **Accept with override** (only
for advisory or major findings; never for failing deterministic checks; recorded in
`state.toml` like a G3 override), **Discard**.

## 4. Separation of authorship

The weakest point of "generate code and tests, then run them" is that one call writes
both, so the tests share the code's mistakes and a repair can make a bug pass by
editing the test. qboot separates them.

### 4.1 Tests come from the specification

Tests are written from acceptance criteria and contracts, never from the
implementation: the test lister writes the test list from the story (M10); in the
code loop, the `test-writer` role writes test code from the task card, the story's
test list and the contract signatures, **before** any implementation exists, and it
never sees implementation code.

### 4.2 Red first

Accepted tests must fail for the right reason against a stub implementation that
qboot generates from the contract signatures (bodies `todo!()` / `raise
NotImplementedError` / `throw new Error("not implemented")`). Verify for a test
artifact passes only if:
- the test code compiles against the stub;
- every new test **fails** with the not-implemented error (an assertion or panic from
  the stub), not with a compile error or an error in the test itself;
- no new test passes against the stub (a test that passes against `todo!()` tests
  nothing).

### 4.3 Frozen tests and disputes

Accepted tests are frozen: their content hash is recorded in the ledger and the
implementer and repairer receive them read-only. A code artifact that changes a frozen
test file fails Precheck. If the repairer believes a test is wrong, it returns a
`test_dispute` (schema) instead of code: the test name, the AC/contract ID it claims
the test misreads, and the reason. A dispute is reviewed by a separate blind
`test-auditor` call that sees only the AC/contract text and the disputed test (never
the code); if the auditor upholds it, the test writer rewrites that test (and it must
pass red-first again); otherwise the dispute is rejected and counts as an attempt.
Two upheld disputes on one task escalate to the human.

### 4.4 The same rule for documents

Writers never mark their own findings resolved. A finding is resolved only when the
check that produced it passes again (deterministic findings) or when its evidence no
longer verifies against the new artifact (excerpt gone, contradiction removed) and a
fresh critique call with the same lens does not re-raise it.

## 5. Evidence-bound critique

### 5.1 Findings need evidence qboot can check

Every finding (`review_findings` schema) carries exactly one kind of evidence:

| Evidence | Verified by | Valid for |
| --- | --- | --- |
| `excerpt` (+ `doc`) | appears verbatim (whitespace-normalised) in the artifact | documents, stories, task cards |
| `contradiction` (two excerpts or excerpt + ID) | both locate; the ID exists and is active | documents, diagrams, analyses |
| `missing_id` (an active requirement/AC ID) | ID exists, is active, in scope, and is not cited by the artifact | diagrams, documents, test lists, task cards |
| `counterexample` (test code) | compiles against the current artifact and **fails** when run | code |
| `check` (a deterministic check id) | the check fails when re-run | any |

A finding whose evidence does not verify is dropped and logged (it does not count as a
blocking finding or as an attempt). Verified findings keep their severity; only
`blocking` findings send the loop to Repair. `major`/`minor` are shown to the human at
the next gate.

### 5.2 Lenses

Each critique call applies one lens with its own short instruction block in the
`reviewer` prompt; lenses for an artifact run sequentially as separate calls, each
blind to the others:

| Lens | Asks |
| --- | --- |
| `faithfulness` | Does the artifact say anything the inputs do not support, or omit something they require? |
| `contradiction` | Do two statements, or a statement and an input, conflict? |
| `gaps` | What would an implementer need that is not stated? |
| `ambiguity` | Which statements have no measurable meaning? |
| `testability` | Which statements or ACs could no test check? |
| `edge_cases` | Which inputs, states or failures are not handled? (code: must give a counterexample) |
| `spec_conformance` | Does the code do what the contract and AC say? (must give a counterexample or a contract excerpt) |
| `interface_consistency` | Do contract signatures, ER fields and sequence messages agree? |

### 5.3 Counterexamples beat opinions

For code, the reviewer is asked to *break* the artifact: write one test that the
code gets wrong. qboot runs it. A failing counterexample is a verified
blocking finding and the new test joins the frozen set once the test auditor confirms
it matches an AC (§4.3). A counterexample that passes is discarded.

### 5.4 Diversity without a second model

- role-specific system prompts (author, reviewer-with-lens, repairer, auditor);
- role temperatures: reviewer and auditor run hotter than the author
  (`[review].critic_temperature`, default 0.6) so they explore, repairer cooler (0.2);
- the artifact is shown as a document to review, never as "your output";
- section order of long artifacts is shuffled per lens call (stable seed per run) to
  reduce position bias.

If the user later adds a second local model (open decision D5), it can be assigned to
the reviewer and auditor roles through `[model.roles]`; the loop is unchanged and
still runs one model at a time.

## 6. The reality gate: deterministic runner

### 6.1 Isolation

Every Verify runs in a scratch workspace: a `git worktree` of the project at the
current commit under `.qboot/review/work/<run_id>/` (fallback: a copy of tracked files
when the folder is not a git repository). The project tree changes only on Accept, by
atomic writes of the accepted files. Commands run as child processes with: the
project's `[checks]` commands, an environment cleared to `PATH`, `HOME`, `LANG` and
toolchain variables (no tokens or secrets), per-step timeouts
(`[review].step_timeout_s`, default 300), output capped at 2 MB per stream, and the
process group killed on timeout or cancel. Network isolation is not enforced on every
platform; this is documented in the review report.

### 6.2 Check pipeline per language

| Step | Rust | TypeScript | Python |
| --- | --- | --- | --- |
| syntax (Precheck) | `rustfmt --check --edition …` on changed files | `tsc --noEmit` on changed files | `python -m py_compile` |
| build | `cargo build --all-targets --message-format=json` | `tsc --noEmit` (project) | — |
| lint | `[checks].lint` | `[checks].lint` | `[checks].lint` |
| tests | `cargo test` (JSON test output where available) | `vitest run --reporter=json` | `pytest --junitxml=…` |
| full | `scripts/check.sh` | `scripts/check.sh` | `scripts/check.sh` |

Generic projects run `scripts/check.sh` only. The pipeline stops at the first failing
step.

### 6.3 Failure digest and signature

The repairer never sees raw multi-thousand-line logs. qboot parses tool output into a
**failure digest**: the failing step; compiler diagnostics as `file:line:col code
message` (cargo JSON, tsc); the first 5 failing tests with assertion message and
location (cargo test, vitest JSON, JUnit XML); and the head and tail of the raw output
(40 lines each) when nothing could be parsed. The full raw output is kept in the
review report.

The **failure signature** is a hash of (step, sorted diagnostic codes with file and
line, sorted failing test names). Equal signatures across attempts mean no progress
(§3.3).

## 7. Files

| File | Content |
| --- | --- |
| `.qboot/review/<run_id>.toml` | ledger: artifact, author call, attempts (call ids, artifact hash, digest summary, signature, verdict), findings with evidence and verification result, frozen hashes, outcome |
| `docs/reports/reviews/<yyyymmdd-hhmmss>-<artifact>.md` | human-readable report: what was checked, results per attempt, findings, overrides, raw output appendix |
| `state.toml` `[review."<artifact path>"]` | `status` (`accepted`, `needs_human`, `overridden`), `run_id`, `at` |

An artifact is shown as done in the app only when its review status is `accepted` or
`overridden` (with the override visible).

## 8. Gate G13 — Reviewed

G13 passes for a layer (or story) when every artifact in it has review status
`accepted` or `overridden`, no override covers a failing deterministic check, and no
frozen test hash differs from its ledger entry. G13 joins every approval gate set
(spec/06).

G13a (part of G13 for diagrams): every active requirement of the layer is cited by
at least one element of the layer's diagrams or listed in the IR's `not_drawn` array
with a reason.

## 9. Configuration

```toml
[review]
max_attempts = 4              # Author + Repairs per loop (2–6)
critic_temperature = 0.6
repair_temperature = 0.2
step_timeout_s = 300
red_first = true              # §4.2; false only for projects with no test framework
lenses.documents = ["gaps", "contradiction", "ambiguity", "testability"]
lenses.diagrams = ["faithfulness"]
lenses.test_list = ["edge_cases"]
lenses.code = ["spec_conformance", "edge_cases"]
```

## 10. What this does not guarantee

- Tests written by the same model share some of its blind spots; deriving them from
  ACs, red-first and counterexamples reduce this, and the human still approves test
  lists.
- Deterministic checks are only as strong as the configured commands; Doctor and the
  init wizard warn when `[checks]` is empty.
- Escalation rates, attempts per artifact and counterexample hit rates are recorded in
  the ledger so the pilot (M8, M11) measures how much the loop helps rather than
  assuming it.
