# qboot M9 handover

Saved on 29 October 2026 after the user asked to stop work, commit it, and continue on another machine. The source, specifications, generated bindings, tests, visual baselines, and portable pilot archive belong in the `tensorbee/qboot` repository. The repository is private.

M0 through M8 are approved. **M9 is implemented but unfinished and has not been reported or approved. Do not start M10.** Full CI is green. The remaining work is to finish the real Qwen contracts review, approve contracts with D6 visible, and write the M9 milestone report. The real model needs human intervention; do not describe the pilot as an unattended success.

## Read first

1. `CLAUDE.md`: binding working rules, one milestone at a time, stop and report at milestone boundaries, the spec wins, no placeholder UI, never weaken tests.
2. M9 in `spec/12-milestones.md`.
3. `spec/15-review-system.md`, `spec/06-gates.md`, `spec/03-workflow-and-state.md`, `spec/04-file-formats.md`, and `spec/14-open-decisions.md`.

Read the remaining specs before editing implementation. D6 remains **warn-only**, D5 uses the same model in separate blind calls, and D9 defaults to proprietary/private. Core owns logic; the React front end only renders engine state and sends commands. Every model output goes through `review::run`.

## Restore on another machine

Clone `git@github.com:tensorbee/qboot.git`. The tracked `handover/pilot-m9.tar.gz` contains `pilot-m9/` and `evidence/`. The evidence includes M9 demo logs, both CI logs from this session, and the contracts artifact before the latest human edit. The pilot includes its configuration, prompts, schemas, stores, documents, review ledgers, pending artifact, and model call logs.

```sh
git clone git@github.com:tensorbee/qboot.git
cd qboot
shasum -a 256 -c handover/pilot-m9.sha256
mkdir -p /tmp/qboot-m9
tar -xzf handover/pilot-m9.tar.gz -C /tmp/qboot-m9
```

Use a persistent folder instead of `/tmp/qboot-m9` if preferred. The original pilot was at:

```text
/private/tmp/claude-501/-Users-atulsharma-Documents-projects-incubator-qboot-spec/819ace3a-6671-4390-b614-20ea06f520e8/scratchpad/qwen-pb/pilot-m9
```

The archive excludes nested Git metadata, build outputs, review scratch workspaces, and the process lock. These are regenerated. It includes the real model request/output logs, rather than depending on the old machine's temporary directories. Root `target/`, `node_modules/`, and the front end's build/test outputs are also excluded from the source commit.

A local `handover/qboot-m9.bundle` is produced after the commit as an optional offline transfer. It is ignored by Git because it contains the repository itself. It can be cloned with `git clone /path/to/qboot-m9.bundle qboot`.

## Toolchain and verification

The last passing run used macOS on Apple Silicon with:

| Tool | Version |
| --- | --- |
| Rust and Cargo | 1.97.1 |
| Rust edition | 2024 |
| Node | 24.13.0 |
| pnpm | 11.8.0 |
| cargo-insta | 1.49.0 |
| Tauri | v2; locked versions in Cargo.lock and pnpm-lock.yaml |

On another Mac, install the Rust toolchain, Node/pnpm, Xcode command line tools, cargo-insta, and the Playwright WebKit browser. Then run:

```sh
pnpm install --frozen-lockfile
pnpm -C app exec playwright install webkit
cargo xtask ci
cargo build -p qboot-core --example draft_try --example playback_try
```

If cargo-insta is missing, install the recorded version with `cargo install cargo-insta --version 1.49.0 --locked`. Linux additionally needs Tauri/WebKitGTK system dependencies. A Linux bundle and the Linux visual baseline issue remain unverified; do not claim a Linux build from the macOS results.

Run `cargo xtask ci` **outside a tool sandbox**: FSEvents and Playwright require it on this machine. The e2e server uses port 4317 with reuse off; the app dev server uses 1420. Run CI and the real model demo sequentially. Their overlap caused first-token timeouts during earlier work.

The full pipeline passed on 29 October in **162.5 seconds**: fmt, clippy with warnings denied, workspace tests, insta including unreferenced snapshot rejection, bindings, lint, format, typecheck, **40 Vitest tests**, **179 Playwright tests**, and schemas. All existing screenshot baselines passed; none were updated. Evidence: `evidence/qboot-m9-ci-2.log` in the archive.

The initial CI run found `clippy::items_after_test_module` in `drafting.rs`. The test module was moved after `d6()` without changing the tests. `cargo xtask bindings` was also run to regenerate the `too_large` stop reason in TypeScript. No implementation changed after the passing run; subsequent edits were to the external pilot, handover, and Git ignore rules.

## What M9 contains

`qboot-core` contains architecture/contracts categories, required diagrams and headings, contract entity/module forms, glossary support, and these additions:

- `gates.rs`: `draft_key(layer)` identifies the spec-writer review record: `docs/vision.md`, `docs/architecture.md`, or `docs/contracts`. The contracts layer has no single main document. G13 uses this key.
- `drafting.rs`: layer document handling, form-specific heading instructions, ADR number allocation and reuse on redrafts with the same title, and D6 approval reports. ADR filenames are `docs/adr/ADR-NNNN-<slug>.md`; `bare_title` and `slug` strip a leading ADR number.
- `project.rs`: existing ADR IDs are active trace IDs. `drafting::id_index` includes them.
- `context.rs`: `docs:approved` and `docs:{layer}` include every document in a layer, including ADRs and glossary. `contracts:for:{story_id}` resolves related contracts/state diagrams as groundwork only. Story work remains M10.
- `conduct.rs`: draft/redraft, findings, snapshots and review records use the layer's draft key. Contracts add the `interface_consistency` review lens. An answer analysis can retire only its own layer's assumptions. `missing_id` evidence for documents/diagrams is scoped to the layer's requirements and assumptions.
- `validators.rs`: `answer_analysis.contradiction_answered` rejects a contradiction that re-asks a question answered by that same analysis.
- `review.rs`: over-budget repair or critique calls escalate with `StopReason::TooLarge`, preserving the artifact and budget explanation instead of returning an error that loses the draft.
- `contracts_check.rs`: extract Rust code blocks into `.qboot/review/work/contracts-check`, stub undefined types/traits, run `cargo check --offline`, and map diagnostics to document lines. Problems are warnings and never block approval.

The React approval dialog in `app/src/screens/Approve.tsx` renders layer-specific reports and their warnings. `Inspector.tsx` uses `DraftingView.key`. Rust-derived IPC bindings/fixtures were regenerated in `app/src/ipc/`.

`crates/qboot-core/tests/interview.rs` includes `architecture_and_contracts_approve_then_go_stale_when_vision_changes`: mock vision → architecture → contracts, ADR and glossary writes, contracts review lenses, approval, D6 compilation against stubs, and stale propagation after an approved vision edit. It also tests over-budget repair preservation. Validator tests cover own-layer retirement and answered contradictions; compile-check tests cover stubs and diagnostic line mapping.

The unshipped drivers are `crates/qboot-core/examples/draft_try.rs` and `playback_try.rs`. Select `vision`, `architecture`, or `contracts` using `QBOOT_LAYER`. Draft driver actions include `start`, `round`, `questions`, `answer`, `reopen`, `ingest`, `close`, `draft`, `redraft`, `gates`, `approve`, `discard`, `override`, `retry`, `fix`, `reset-prompt`, and `show`. Playback supports `draw`, `redraw`, `mark`, and `show`.

## Current real model pilot state

The original machine serves `qwen3.8:27b` with Ollama, an MLX runner and **32,768 context**. The project's `qboot.toml` has `[model.extra_body] reasoning_effort = "none"`. Do not alter the original machine's model setup. On the destination, configure a compatible local endpoint deliberately; do not copy hidden machine settings or assume a different model is equivalent.

| Layer | State | Evidence |
| --- | --- | --- |
| Vision | approved | Hash `sha256:a7757389e73518f15c0dce6d0f18c006eddc5f941fd5e0d0fcef48effec7fb0f` |
| Architecture | approved | Hash `sha256:d1e5fbf1a2427e2ea5827c99fe6cc508b53a5cc426a29f6680fcc5c52020637e`; approval report `docs/reports/20261027-231626-approve-architecture.md` |
| Contracts | drafting / needs human | Run `20261027235126-spec_draft-90bf`; current stop `model_failure`; no approval |
| Backlog | not started | M10 must wait for M9 approval |

Architecture has `architecture.md`, `ADR-0001-architecture-decision-records.md`, and four diagrams: containers, deployment, email retry sequence, and startup recovery sequence. Contracts has an accepted ER diagram. Its document bundle remains the pending JSON artifact, not accepted files:

```text
pilot-m9/.qboot/review/20261027235126-spec_draft-90bf.artifact.json
pilot-m9/.qboot/review/20261027235126-spec_draft-90bf.toml
```

The original author omitted contract forms. Its repair gave module forms to entity headings and a form to the glossary, producing 22 deterministic failures. The repair prompt then exceeded budget: about 12,239 tokens versus 11,660, including a roughly 7.8K-token artifact. That `too_large` event remains in the ledger notes. Large critique-driven repairs are still a limitation of this pilot at 32K context.

On 29 October, the human fix retained the model's contract prose while converting API endpoints to module headings, adding five Rust signatures for the five documented endpoints, keeping database/email contracts in entity form, removing glossary form metadata, and formatting glossary terms. This was submitted through `Fix it myself`. **These signatures were written by the agent acting as the human, not generated by Qwen.** The resulting attempt 3 passed deterministic checks and began critique with a roughly 7,956-token prompt.

The first `gaps` call timed out before its first token after 120 seconds. It produced no findings. The ledger remains `needs_human`, `stop = "model_failure"`, attempt 3 with zero deterministic failures. No D6 run has yet checked the newly added signatures, and contracts is not approved.

A second `fix` driver was started but logged only the editor notice. The user then asked to stop and transfer. That process was terminated; it had not recorded another review attempt or result. No qboot demo or CI process was intentionally left running. The Ollama service itself was left alone.

## Resume the demo

Check the extracted `state.toml`, ledger and pending artifact before running anything. Do not discard the human fix or rerun the author from scratch by accident.

```sh
export QBOOT_PILOT=/tmp/qboot-m9/pilot-m9
QBOOT_LAYER=contracts ./target/debug/examples/draft_try "$QBOOT_PILOT" show
```

`Fix it myself` requires a content change for the watcher. Re-saving identical bytes may leave the driver waiting, as happened with the second invocation. The driver itself normalizes forms and saves JSON with two-space indentation. Reformat the existing pending file to four spaces before invoking it, so its save changes the bytes without changing meaning:

```sh
python3 - <<'PY'
import json, os
from pathlib import Path
p = Path(os.environ['QBOOT_PILOT']) / '.qboot/review/20261027235126-spec_draft-90bf.artifact.json'
p.write_text(json.dumps(json.loads(p.read_text()), ensure_ascii=False, indent=4) + '\n')
PY
QBOOT_LAYER=contracts ./target/debug/examples/draft_try "$QBOOT_PILOT" fix 20261027235126-spec_draft-90bf > /tmp/qboot-m9-contracts-resume.log 2>&1 &
```

This should resume Precheck/Verify and the five separate blind lenses: gaps, contradiction, ambiguity, testability, and interface_consistency. Allow roughly 1–7 minutes per model call. Monitor the log and ledger. Use app-equivalent human actions only: answer, Fix it myself, Retry with a note, Accept with override where allowed with a recorded reason, or Discard. Do not bypass deterministic checks. Record every intervention in the final report. If a repair exceeds budget again, retain and report the escalation.

After the bundle is accepted and the layer is in review:

```sh
QBOOT_LAYER=contracts ./target/debug/examples/draft_try "$QBOOT_PILOT" gates
QBOOT_LAYER=contracts ./target/debug/examples/draft_try "$QBOOT_PILOT" approve
```

Confirm G4/G5/G6/G7/G11/G13 and the **D6 Contracts compile (warn-only)** row. Confirm the scratch crate actually compiled the Rust block or disclose any warnings/skips. Verify vision and architecture hashes are unchanged. Do not treat human intervention or an override as automatic model convergence.

## Human actions to carry into the M9 report

The pilot files and `evidence/m9-*.log` preserve earlier work. The following records must not be omitted from the eventual demo account:

- Accepted defaults for Q-ARC-001 through Q-ARC-006 and Q-ARC-008 through Q-ARC-010. Answered Q-ARC-007 that A-VIS-010 duplicated A-VIS-006; later own-layer retirement rules prevent an architecture analysis from mutating the frozen vision store.
- Answered Q-ARC-011 that UI polling and email retry use independent timers; Q-ARC-012 that health is bad above 20 queued emails or a 30-minute oldest email; Q-ARC-013 and Q-ARC-015 that retries use 5/10/20-minute exponential delays with at most three retries; Q-ARC-014 and Q-ARC-016 that health also fails when the database is unreachable. The repeated questions motivated `contradiction_answered`.
- Closed architecture with G3 override reason `Architecture categories are covered for the pilot.` at 21:53:06, 22:01:17, and 22:29:20 UTC on 27 October. These are separate recorded closes after reopening.
- Retried architecture draft run `20261027220617-spec_draft-c157` with note `Give every adr document an adr_key such as tmp:1.` after the original failure. Discarded diagram run `20261027222922-diagram_set-aa82` after no progress, then generated a fresh set. Vision was reapproved after the earlier cross-layer retirement bug changed its frozen assumption hash. Architecture was approved at 23:16:26 UTC.
- Accepted defaults for Q-CON-001 through Q-CON-006. Answered Q-CON-007 that the five checklist steps are fixed in code; Q-CON-008 that the three-day stuck threshold is independent of email retries; Q-CON-009 with AuthToken fields and 14-day expiry; Q-CON-010 with EmailQueue fields including nullable last_error and retry_count 0–3.
- Closed contracts with G3 override reason `Contract categories are covered for the pilot.` at 23:23:58 and 23:35:46 UTC on 27 October.
- A form-only `Fix it myself` was started before this handover session; the corrected pending file survived, but no completed resume was recorded. On 29 October, the API/module/signature and glossary edits described above were submitted as human attempt 3. It hit the first-token timeout. The second invocation was stopped at the user's request before another attempt was recorded.

No architecture/contracts review was accepted with an override in the saved state. G3 close overrides are distinct from review overrides. The authoritative answers are in `docs/interview/architecture/` and `docs/interview/contracts/`; recorded review notes and state take precedence over a guessed reconstruction of old commands.

## Spec issues and known limitations for the report

1. **D6 timing:** compilation currently runs at approval, not inside the review loop's Verify state as spec/15 describes. It remains warn-only. Report this discrepancy explicitly; do not claim full Verify integration.
2. **Own-layer assumption retirement:** later-layer answer analysis cannot retire upstream assumptions because that would invalidate an approved layer under G11. `spec/04` section 6 was already updated before this handover.
3. **Layer-scoped missing_id:** require missing coverage within the current layer rather than demanding that every document/diagram repeat every upstream requirement or assumption. Contradiction evidence can still refer to active upstream IDs.
4. **Answered contradictions:** re-asking an answered question within the same analysis fails the new semantic check and must be repaired.
5. **TooLarge:** over-budget repair or review escalates and preserves the artifact, with sizes recorded. This does not solve the 32K context limit or guarantee convergence.
6. **ADR reuse:** a redraft under the same normalized title keeps its allocated ADR number; new ADRs take new numbers. Numbers are not reallocated on every redraft.
7. **Contracts draft key:** `docs/contracts` is the shared review key; it is not an on-disk main Markdown document.
8. **Review blind spot:** an earlier redraw removed every graph edge label without faithfulness review flagging the loss. Record this as a limitation; there is no completed label-preservation fix to claim.
9. **Diagram layout:** a sequence-diagram message label crossed a lifeline. Record the visual defect; no layout fix was made in this continuation.
10. **Editorial duplication:** approved `architecture.md` repeats the same /health statement under Failure handling and Observability. Leave the frozen file alone unless deliberately reopening it; report the duplication.

M9's mock approval/staleness acceptance test and signature compilation tests pass. The real model demo is incomplete. Once it is complete, report what was built, an explicit pass/fail acceptance checklist, demo commands/results and every human action, and the spec issues above. Then stop for user approval before M10.
