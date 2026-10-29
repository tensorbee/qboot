# 13 — Testing

## 1. Layers of tests

| Layer | Tool | Scope |
| --- | --- | --- |
| Unit (Rust) | `cargo test` | parsers, writers, ID allocation, gates, state machine, SSE/think parsing, extraction, token estimate, diagram layout, config |
| Property (Rust) | `proptest` | diagram layout invariants, think-tag streaming split points, marker round-trips |
| Snapshot (files) | `insta` | rendered `.txt` diagrams, diagram scenes, generated Markdown views, rendered spec docs |
| Engine integration | `cargo test` + mock model server | every `Command` end-to-end on temp projects through the `Engine` API (replaces the former headless CLI tests) |
| Review loop | `cargo test` + mock model server + fixture projects | every stop rule, escalation action, evidence kind (verified and rejected), context rule (recorded requests contain no earlier conversation), red-first, frozen tests and disputes (spec/15) |
| Golden pilot | mock replay of recorded real-model calls | full flow vision → sprint0_ready through the `Engine`; diff stores against goldens |
| IPC contract | `cargo xtask bindings --check`, Rust tests on `qboot-app` command handlers | generated TS bindings are current; every command handler round-trips its types |
| Component (front end) | `vitest` + Testing Library (jsdom) | components, keyboard handling, store actions, focus management, accessibility roles |
| Visual snapshot (front end) | Playwright screenshots | every screen and component state at 1440 × 900 and 1024 × 700, dark theme; plus light and high-contrast for home, interview, playback |
| Accessibility | `@axe-core/playwright` | no serious or critical violations on every screen |
| App smoke | `tauri build` + launch on CI (Linux, `xvfb`); WebDriver via `tauri-driver` on Linux | the packaged app starts, opens the demo project, quits cleanly |
| Bench | `criterion` (Rust); Playwright perf test (front end) | layout, snapshot serialisation, IPC round trip, input-to-paint, long tasks |
| Manual | checklist in milestone reports | real model runs; macOS app check (WKWebView); platform matrix |

## 2. Front-end visual snapshot rules

- Visual tests run the front end built by Vite in Playwright's **WebKit** (closest to
  macOS WKWebView) against mocked IPC (`@tauri-apps/api/mocks`) that serves
  `ProjectSnapshot`s and `Event` sequences from `crates/qboot-testkit/fixtures/ui/`.
  The fixtures are produced by Rust (`cargo xtask bindings` also writes
  `app/src/ipc/fixtures.gen.ts` from testkit builders), so they always match the real
  types.
- Fixed clock, fixed fonts (bundled), `reducedMotion: "reduce"` unless the test is
  about an animation, animations at their end state, device scale factor 2.
- Screenshot threshold: `maxDiffPixelRatio: 0.001`; baselines are generated on the
  Linux CI image and committed; macOS runs compare against the same baselines with a
  looser threshold (font hinting differs) and are informative only.
- Interaction tests drive keys and pointer and snapshot after each step:
  `test("interview: accept all defaults", …keyboard.press("Shift+D")…)`.
- Each screenshot test also runs axe and asserts focus is visible after keyboard
  navigation.

## 3. Mock model fixtures

Directory per scenario under `crates/qboot-testkit/fixtures/scenarios/<name>/`:

```
scenario.toml          # ordered list of expected calls: role, assert_slots, response file, faults
001-interviewer.json   # response body content (the JSON the model would output)
002-answer-analyst.json
...
```

- The mock asserts the request's role and that required slot headings are present;
  mismatch fails the test with a diff.
- Faults: `malformed_json`, `schema_invalid`, `http_500`, `timeout_first_token`,
  `disconnect_after_bytes = N`, `think_inline`, `reasoning_separate`.
- Review scenarios script whole loops: the author response, the runner results
  (a fixture project per language whose checks pass or fail on cue) and the reviewer,
  repairer and auditor responses per attempt, so each spec/15 rule has a deterministic
  test.
- **Recording**: the Calls screen "Export as test scenario…" turns real call logs into
  scenario files (before the Calls screen exists, M5 ships the same export as a testkit
  dev binary `record-scenario`). Regression after any prompt change: re-run against
  the real model, record, diff outputs (manual review), and update goldens
  deliberately.

## 4. Pilot project

A small real application chosen by the user (open decision D3) is the golden pilot.
Its recorded scenario is the end-to-end regression test. Keep the recorded calls and
the user's answers in `crates/qboot-testkit/fixtures/scenarios/pilot/`.

## 5. CI (`cargo xtask ci`)

1. `cargo fmt --all --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --workspace` (with `INSTA_UPDATE=no`), then `cargo insta test --check`
   (no pending or unreferenced snapshots)
4. `cargo xtask bindings --check` (TS bindings and UI fixtures up to date)
5. `pnpm -C app lint` (eslint, including the no-raw-colour rule) and
   `pnpm -C app format:check` (prettier)
6. `pnpm -C app typecheck` (`tsc --noEmit`, strict)
7. `pnpm -C app test` (vitest)
8. `pnpm -C app e2e` (Playwright visual + axe; WebKit)
9. schema check (`xtask schemas --check`): schemas compile; fixture instances validate
10. prompt check: every prompt file loads; every placeholder and slot source is known
11. on CI only: `pnpm tauri build --debug` and the Linux app smoke test

Steps 9 and 10 join the pipeline in the milestones that create schemas (M1) and
prompts (M5).
