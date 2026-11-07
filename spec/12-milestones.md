# 12 — Milestones

Implement in order. Each milestone ends with a report to the user (CLAUDE.md) and a
decision before the next starts. "Demo" is what the user runs to evaluate it.
Every milestone also requires: `cargo xtask ci` green; new screens covered by visual
snapshots at 1440 × 900 and 1024 × 700 with no axe violations; no UI element (screen,
menu item, palette entry, button) for unbuilt features.

---

## M0 — Workspace, design system and app shell

**Build**
- Cargo workspace and crates per spec/01 (empty modules where later milestones fill
  in) and the `app/` front end (Vite, React, TS strict, pnpm). The ratatui TUI and
  `qboot` CLI crates from the earlier plan are removed.
- `qboot-app` (Tauri v2): one window (overlay title bar on macOS, 960 × 600 minimum,
  window state restored), native menu bar containing only items that work in M0
  (About, Hide, Quit; Close Window; Edit; Command Palette, Toggle Sidebar, Toggle
  Inspector, Toggle Theme, Zoom; Window; Keyboard Shortcuts, Open Log Folder), CSP and
  minimal capabilities, logging (spec/01 §7), panic → logged + native error dialog,
  single-instance.
- `xtask`: `ci` (all steps of spec/13 §5 that exist so far), `brand` (themable SVG
  logo and mark with outlined text, app icon set), `bindings` (TS types from Rust).
- Typed IPC skeleton: `snapshot()` command and `snapshot` event with generated
  bindings; mocked IPC for browser-based tests.
- Design system (spec/09 §2, §6): tokens for `tensorbee-dark`, `tensorbee-light`,
  `high-contrast` and `system`; bundled fonts and icons; components: pane, card, list,
  tabs, badge/chip, kbd, tooltip, toast, dialog, composer, coverage bar, help sheet,
  command palette (only real commands: help, toggle theme, toggle sidebar, toggle
  inspector, quit).
- Layout frame (spec/09 §3): header (logo, stepper, model pill showing "Not
  configured"), sidebar, main, inspector, composer, status bar; breakpoints;
  resizable dividers persisted to `ui.toml`; launch screen.
- Welcome window with only what works in M0: logo, "Open demo project", shortcuts.
- Demo project: "Open demo project" (Welcome and Help menu) opens a read-only window
  rendering a hand-built `ProjectSnapshot` from `qboot-testkit` (mid-architecture),
  labelled `DEMO` in the header. No file parsing is involved until M3.

**Acceptance**
- [ ] Resizing from 960 × 600 to 2560 × 1440 never overflows or clips; each breakpoint matches spec/09 §3.3 (Playwright at 960, 1100, 1360, 1920 px).
- [ ] Theme switch (⌘⇧T and `system` following the OS) is live with no flash; all themes meet the contrast rules (automated check).
- [ ] Cold start to interactive window < 800 ms (release, M1 Mac); idle CPU ~0%; input-to-paint < 16 ms p95 (Playwright perf test).
- [ ] An injected Rust panic is logged and shows the error dialog; an injected React render error shows the error boundary; neither loses the window.
- [ ] Visual snapshots: launch screen, welcome, demo home at both sizes, help, palette, toast, dialog, each breakpoint; axe clean.
- [ ] `pnpm tauri build` produces a `.app`/`.dmg` that launches on macOS (and an AppImage on Linux CI).

**Demo**: `pnpm tauri dev` → "Open demo project"; resize the window; `⌘⇧T`; `⌘K`; `?`.
**Decide**: accent colour, logo treatment (tint, app icon), overall look before
features are built on it.

---

## M1 — Model client and mock server

**Build**
- `qboot-model` per spec/02 §2–7, §9 (not the probe): streaming SSE, reasoning
  handling (inline tags across chunk boundaries, `reasoning_content`), extraction,
  schema bundling + validation, semantic validator trait, retries, cancellation,
  call logs, token estimation and `/tokenize`.
- `qboot-testkit` mock server (`mock-model` dev binary): OpenAI-compatible
  `/v1/chat/completions` (streaming and not), `/v1/models`, `/tokenize`; scripted
  responses from fixture files (sequence per role), latency and chunking simulation,
  fault injection (malformed JSON, schema-invalid, 500, timeout, mid-stream disconnect).
- Schemas copied into `assets/schemas/` by `xtask schemas`, with a test that every
  schema compiles and the sample instances in `crates/qboot-testkit/fixtures/schemas/` validate.

No UI changes in this milestone.

**Acceptance**
- [ ] Unit tests for each failure path in spec/02 §4–5 using the mock.
- [ ] `<think>` split across chunks at every byte offset (proptest) is stripped correctly.
- [ ] Retry request contains the error list and truncated previous output.
- [ ] Cancellation closes the HTTP stream within 100 ms.
- [ ] Manual: against a real llama-server with a Qwen model, `cargo run -p qboot-model --example smoke` gets a valid `question_batch`.

**Demo**: `cargo run -p qboot-model --example smoke -- --url <server>`; show call log JSON.
**Decide**: which local server to standardise on.

---

## M2 — Doctor and Settings

**Build**: configuration loading and precedence (spec/11 §1–2: user config, project
`qboot.toml` when present), capability probe (spec/02 §8), `capabilities.toml` (in
`.qboot/` inside a project; in `~/.config/qboot/capabilities/` outside one), Doctor
screen (spec/09 §5.3, also reachable from Welcome), header model pill live status
(Rust polls `/models` every 15 s while idle and pushes changes; offline → critical
dot), Settings sheet (spec/09 §5.4) with Model and Appearance sections and the Editor
command; Model menu with Doctor.

**Acceptance**
- [ ] Mock server profiles (native structured output / prompt-only / no reasoning / truncating context) each produce the right capabilities.
- [ ] Offline server: pill turns critical within 15 s; model-requiring actions disabled with a tooltip.
- [ ] Settings edits round-trip through `toml_edit` preserving comments and unknown keys; invalid values show inline with allowed values and are not written.
- [ ] Visual snapshots: doctor running, all pass, one failure expanded; settings with a validation error.

**Demo**: start/stop the real server while the app is open; run Doctor; change the endpoint in Settings.
**Decide**: whether the context verification is trustworthy on the chosen server.

---

## M3 — Project store, formats and state

**Build**: parsers/writers for every format in spec/04 (markers, TOML stores,
generated Markdown views), ID allocator, `state.toml`, layer state machine (spec/03
§2) with guards, approval hashing, G11 staleness and impact lists, file watcher with
qboot-write tagging, external-edit merge dialog, `.qboot/lock` and read-only windows,
Open Folder (`⌘O`, drag and drop) and recent projects on Welcome, Files sidebar and
viewers (Markdown via the core block model, TOML, JSON), Home dashboard driven by the
real snapshot, Layer › Check Gates (with the gate that exists so far: G11), "Open in
editor" / "Reveal in Finder". Tested on fixture projects written by the testkit
builders.

**Acceptance**
- [ ] Round-trip tests: parse → write → parse is identity; unknown content preserved byte-for-byte.
- [ ] Every parse error reports file:line; visual snapshot of the error view.
- [ ] Editing an approved file externally moves layers to review/stale within 1 s in the app.
- [ ] A second qboot process opening the project gets a read-only window with a banner; opening it again in the same process focuses the existing window.
- [ ] State machine: table-driven test of every allowed and forbidden transition.

**Demo**: open a fixture project; hand-edit its files in an editor while the app is open.

---

## M4 — Init

**Build**: New Project (`⌘N`) and "Create a project here", init wizard (I1–I16,
spec/11 §3) with the `git init` question, templates (spec/11 §4), skeleton
generation, `scripts/check.sh`, git init/commit, intake assumptions,
`docs/intake.md`, `.qboot/` setup (prompts, schemas copied). The **review runner**
(spec/15 §6): scratch workspace (git worktree, copy fallback), cleaned environment,
timeouts with process-group kill, output caps, failure digest parsers (cargo JSON,
tsc, vitest JSON, JUnit XML) and failure signatures; G12 runs through it with
streamed output.

**Acceptance**
- [ ] Init writes all stores through the M3 store layer (no separate writers).
- [ ] Rust skeleton: `scripts/check.sh` passes (G12) on macOS and Linux.
- [ ] Runner: a command that hangs is killed (with its children) at the timeout; a failing build never touches the project tree; digest fixtures for each parser produce the expected `file:line code message` lines and signatures.
- [ ] Init on a folder that is already a project is refused (`store.already_initialised`) and the app offers to open it instead.
- [ ] Every defaulted optional answer appears in `assumptions.toml` as `A-INTAKE-I<n>`.
- [ ] Visual snapshots: each wizard input type, summary, G12 running/pass/fail.

**Demo**: create a project for a small app you know well (the pilot).
**Decide**: intake questions and defaults.

---

## M5 — Interview loop

**Build**: context assembler with slots and budget (spec/02 §6), prompt loader
(spec/08 format), interviewer and answer-analyst roles with semantic validators,
interview screen (spec/09 §5.6), round summary, coverage inspector, model activity
panel, G3, round cap, force-close with reason, Settings › Prompts (reset to default),
for the **vision** layer; the **review engine** (spec/15 §3): loop states, context
rules, attempt ledger, stop rules (cap, repeated signature, cycle, no progress),
escalation card and `ResolveEscalation`, `repairer` role, review records in
`.qboot/review/` and `state.toml`, review badges — applied to question batches and
answer analyses (Precheck and Verify; critique arrives in M8); the `record-scenario` testkit dev binary (spec/13 §3) so real
runs can be recorded as fixtures from this milestone on.

**Acceptance**
- [ ] Engine end-to-end on the mock: 3 rounds to G3 pass; stores match golden files.
- [ ] Over-budget context refused before sending, listing slots by size.
- [ ] Duplicate-question and missing-assumption semantic checks fail Precheck and are fixed by a repair attempt (mock), recorded in the ledger.
- [ ] Each stop rule escalates in a mock scenario (4 attempts; same signature twice; identical artifact; no progress), and the escalation actions resume, override or discard as specified.
- [ ] Every repair call's request contains the digest and ledger and none of the earlier calls' messages (asserted on the mock's recorded requests).
- [ ] Answers typed in the app and answers typed into the round file in an external editor behave identically.
- [ ] Visual snapshots: interview with mixed answered states, all-answered bar, round summary, coverage inspector, streaming panel, retry state.

**Demo**: run the vision interview on the pilot with the real Qwen.
**Decide**: are the questions sharp enough? Tune `interviewer.md`; adjust batch size.

---

## M6 — Diagram engine

**Build**: `qboot-diagram` per spec/07: IR types (serde, matching the schema),
validation, layouts for graph/sequence/state/er/wireframe, overflow fallbacks,
legend, Unicode + ASCII text rendering, vector scene output, element ids,
DOT/Mermaid export; the front-end SVG renderer for scenes (used by M7) with a
development-only gallery page (`/dev/diagrams`, not in the product build).

**Acceptance**
- [ ] Text snapshot per kind with 3+ fixtures each (small, max-size, overflow); scene snapshot for the same fixtures.
- [ ] Proptest: random valid IRs never panic, never produce overlapping boxes, all edges connect their endpoints' borders, layout is deterministic.
- [ ] Layout < 20 ms at max IR size (bench); SVG render of the max-size scene < 16 ms.
- [ ] Visual snapshot of every fixture in the gallery, dark and light.

**Demo**: `cargo run -p qboot-diagram --example render -- fixtures/*.json` (text), and the `/dev/diagrams` gallery in `pnpm -C app dev`.
**Decide**: are the diagrams readable enough to review designs from?

---

## M7 — Playback

**Build**: playback role and validator (required diagrams per layer), IR envelope
with versions, playback screen (spec/09 §5.7) with element selection, hover, pan and
zoom, notes, `?Q` answering, redraw with notes and previous IR, element diff view,
"View as text", new questions from `?tmp` tags, reopen to interviewing, G4 (diagrams),
G7 and G13a (requirement coverage, `not_drawn`), diagrams through the review loop,
for vision.

**Acceptance**
- [ ] Engine end-to-end on the mock: playback → mark → redraw reuses ids → diff shows exactly the changed elements.
- [ ] A `?tmp` tag becomes a real `?Q-…` in IR, questions.toml and legend.
- [ ] Clicking selects the element under the pointer in every diagram kind; keyboard selection follows reading order.
- [ ] Visual snapshots: each diagram kind in the viewer, selection, diff view, legend with open questions.

**Demo**: vision playback on the pilot with the real model; correct one element.

---

## M8 — Draft, review, approve (vision end-to-end)

**Build**: spec-writer role, Markdown rendering of `spec_draft` (trace tags appended
per block), the **Critique** state of the review loop (spec/15 §5): `reviewer` role
with lenses, blind calls, evidence verification for every evidence kind except
counterexamples, review panel (spec/09 §5.13), review reports in
`docs/reports/reviews/`; document viewer with gutters and chips (spec/09 §5.8), G5,
G6, G13, approval dialog (spec/09 §5.9), freeze, reports in `docs/reports/`.

**Acceptance**
- [ ] G5 unit tests from spec/06 cases: untraced paragraph, untraced list item, superseded ID, table rows, code block rule.
- [ ] A finding whose excerpt is not in the document, or whose ID does not exist, is dropped and logged and never blocks.
- [ ] Reviewer calls contain neither the author's reasoning nor other lenses' findings (asserted on recorded requests).
- [ ] A blocking verified finding drives a repair; the next critique with the same lens no longer raises it; the layer then passes G13.
- [ ] Vision layer approved end-to-end on mock fixtures; hash stable across runs.
- [ ] Visual snapshots: viewer with findings, approval dialog pass/fail, approved stepper.

**Demo**: approve the pilot's vision layer with the real model.
**Decide** (major): is the output good enough to continue? Compare attempts per
document, escalation rate and dropped-finding rate in the ledgers; tune prompts and
`[review]` now; record fixtures.

---

## M9 — Architecture and contracts layers

**Build**: categories, required diagrams, headings for both layers; ADR documents
with allocated numbers; contract entity/module forms; glossary; `contracts:for`
slot resolution groundwork; the `interface_consistency` lens and contract signature
compilation in the review loop's Verify state (D6).

**Acceptance**
- [ ] Engine end-to-end on the mock for both layers, including stale propagation when vision is edited after architecture approval.
- [ ] Contracts for a Rust project contain compilable signatures (test: extract code blocks into a scratch crate with stub types and `cargo check` — warn-only gate in v1).

**Demo**: pilot architecture and contracts with the real model.

---

## M10 — Backlog and refinement

**Build**: story-splitter, backlog store and board (spec/09 §5.10), story refine
screen (§5.11) with story interview (category list "story"), wireframer, test-lister,
task-carder, G8, G9, G10, backlog approval; stories, test lists and task cards through
the review loop with their lenses (spec/15 §2).

**Acceptance**
- [ ] G8 detects an uncovered transition in fixtures.
- [ ] G10 split loop: oversized card sent back once, then surfaced to the user.
- [ ] Board reordering writes `backlog.toml`; dragging between columns is refused and status is never set by drag.
- [ ] Visual snapshots: board, list view, each refine tab, drag in progress.

**Demo**: refine two pilot stories with the real model.
**Decide**: task size limit for your model.

---

## M11 — Sprint 0, calls log, polish, release

**Scope extension approved on 5 November 2026:** adapt the sprint workflow from
the user's `aml-cleanroom` project for projects created and managed by qboot.
Include detailed small-context task execution, design and microscope reviews,
sprint review and closure, incremental HLD/LLD refinement, project-specific
technology/domain skills and evolving deterministic validation scripts. Keep
qboot's interface and canonical files, adding compatibility exports where useful.
The reference project is studied read-only. The user approved autonomous execution
after sprint-plan approval, stopping for unresolved decisions, failed guards or
exhausted repairs. Closing a sprint updates delivery/design records only; Git
commit, merge, tag and push remain separate explicit actions. Skills and guards
evolve through proposal and review alongside features; changes to approved
behaviour/policy require the user. Security and workflow changes require guards.
Detailed extension requirements are in `spec/16-sprint-execution.md`.
Guided document/conversation intake, cited drafts and maintained project knowledge
are specified in `spec/17-project-knowledge.md`, also within the approved extension.

**Build**: `PlanSprint0`, `sprints/sprint-0/plan.md`, `sprint0_ready`; the **code
loop** (spec/15 §2, §4) for Sprint 0 task cards when D17 is on: stub generation from
contract signatures, `test-writer` → red first → freeze → `implementer` → Verify →
Critique with counterexamples → repair, test disputes with the `test-auditor`,
`RunCodeTask`; Calls screen
and call detail (spec/09 §5.12) with "Export as test scenario…"; File › Export
Diagrams; native notifications (spec/10 §5); platform matrix check (spec/09 §10);
accessibility and reduced-motion audit; performance budget benches; release builds
(`.dmg` for Apple Silicon, AppImage and `.deb`), signing and notarisation per
decision D11; README with screenshots (taken by the user).

**Acceptance**
- [ ] All performance budgets in spec/09 §11 met (bench output in report).
- [ ] Platform matrix completed with notes (macOS 13–15, Ubuntu 22.04 and 24.04).
- [ ] Full pilot run from empty folder to `sprint0_ready` with the real model, total
      model calls and time recorded in the report.
- [ ] Run every walking-skeleton task card through the code loop with the real model;
      record per task: accepted or escalated, attempts, red-first result, disputes,
      counterexamples found, time (go/no-go input for v2).
- [ ] Mock scenarios: a repair that edits a frozen test fails Precheck; a test that
      passes against the stub is rejected; an upheld dispute leads to a rewritten test
      that passes red first.

**Demo**: the full pilot run in the release build.
**Decide**: go/no-go on v2 (sprint runner).
