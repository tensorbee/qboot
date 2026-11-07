# CLAUDE.md — instructions for implementing qboot

You are implementing **qboot**, a desktop application (Tauri v2: Rust back end, React +
TypeScript front end) that bootstraps software projects so they can be developed
incrementally by a *local* Qwen model. The full specification is in `spec/`. Read this
file first, then the spec files in numeric order before writing any code.

For continuation after the 7 November machine transfer, also read
[`handover/CLAUDE-TRANSFER.md`](handover/CLAUDE-TRANSFER.md). It records the latest
verified checkpoint, settled user decisions, portable isolated work and stopped
pilot. M11 remains open; historical resume commands do not supersede that handover.

## How to work

1. **Milestones, one at a time.** `spec/12-milestones.md` defines M0–M11. Implement
   exactly one milestone per session. Do not build features from later milestones,
   even as stubs, unless the milestone says so.
2. **Stop at every milestone boundary.** When a milestone's acceptance criteria all
   pass, stop and report to the user:
   - what was built (crates, packages and modules touched),
   - the acceptance checklist with pass/fail,
   - the demo steps and their output or screenshots (`spec/12-milestones.md` gives one
     per milestone),
   - any spec ambiguity you resolved and how.
   Then wait for approval before starting the next milestone.
3. **The spec wins.** If code and spec disagree, the spec is right. If the spec is
   ambiguous or wrong, do not guess silently: pick the most conservative reading,
   implement it, and list it under "Spec issues" in your milestone report. If the
   ambiguity changes user-visible behaviour, ask before implementing.
4. **No placeholder behaviour presented as real.** A feature that is not built yet
   must not appear in the UI (no dead menu items, palette entries, buttons or "coming
   soon" screens).
5. **Every milestone keeps `cargo xtask ci` green** (Rust fmt, clippy -D warnings,
   tests, insta; TS lint, format, typecheck, vitest, Playwright visual + axe; bindings
   check). Never weaken or delete a test to make it pass.

## Development resource cleanup

The user requested ongoing space reclamation on 7 November. After validation work,
remove confirmed obsolete qboot Docker containers, their associated disposable
volumes, unused qboot images and dangling build cache. Inspect ownership and current
use first. Preserve active stacks and unknown/data volumes. Remove unused clean
Git worktrees only after checking for uncommitted or otherwise unpreserved work.
Keep the active worktree, stopped pilot, transfer bundle and immutable evidence.
Record meaningful cleanup results; do not assume deleted local cache images exist
when planning later Linux validation.

## Commands

```sh
pnpm install                       # front-end dependencies (repo root)
pnpm tauri dev                     # run the desktop app with hot reload
pnpm tauri build                   # release bundle (.app/.dmg, AppImage/.deb)
pnpm -C app dev                    # front end alone in a browser, mocked IPC
cargo xtask ci                     # the full CI pipeline (spec/13 §5)
cargo xtask bindings               # regenerate TS bindings and UI fixtures from Rust
cargo xtask brand                  # regenerate logo SVGs and app icons from assets/brand/
cargo insta review                 # review Rust snapshot changes
pnpm -C app e2e --update-snapshots # update Playwright visual baselines (review the diff!)
cargo run -p qboot-testkit --bin mock-model -- --fixtures <dir>   # fake model server
```

qboot has no command-line interface for users; the cargo binaries above are
development tools only (spec/10 §7).

## Non-negotiables

- **Core has no UI.** `qboot-core`, `qboot-model` and `qboot-diagram` must not depend on
  Tauri or anything UI-specific. `qboot-app` is a thin adapter: command handlers call
  the `Engine` and nothing else (`spec/01-architecture.md`).
- **The front end only renders.** It never touches the file system, the network or the
  model; it sends `Command`s and renders `ProjectSnapshot`s and `Event`s over typed IPC.
- **Files are the source of truth.** Every piece of project state lives in files in the
  target project (`spec/04-file-formats.md`). The app is a view and editor over them.
  If a file changes on disk while the app is open, reload it.
- **Model calls are stateless.** Each call is assembled from files by the context
  assembler. No hidden conversation history (`spec/02-model-client.md`).
- **The model never writes files directly.** Model output is JSON validated against a
  schema in `spec/05-schemas/`; qboot writes the files.
- **Everything is reviewed.** No model output becomes an accepted file without passing
  the review loop (`spec/15-review-system.md`): deterministic checks first, then blind,
  evidence-bound review calls, then bounded repair or escalation to the human. A repair
  must never edit frozen tests or get past a failing deterministic check.
- **Polish is a requirement, not a nice-to-have.** `spec/09-ui-design.md` is as binding
  as any functional spec. Visual-snapshot every screen; use design tokens only.
- **Brand assets.** The TensorBee logo must come from `assets/brand/` (see
  `spec/09-ui-design.md` §4). If a logo file is missing, ask the user to add it.
  Never draw an invented logo.

## Repository layout

```
qboot/
├── CLAUDE.md                 (this file)
├── spec/                     (the specification; do not edit without being asked)
├── Cargo.toml                (Rust workspace)
├── package.json, pnpm-workspace.yaml
├── app/                      React + TypeScript front end (Vite)
│   ├── src/                  screens, components, theme, ipc (generated bindings), store, brand
│   ├── tests/                vitest component tests
│   └── e2e/                  Playwright visual, axe and performance tests
├── crates/
│   ├── qboot-app/            Tauri v2 app: windows, menus, IPC commands/events, icons
│   ├── qboot-core/           domain: config, store, formats, workflow, gates, context
│   ├── qboot-model/          OpenAI-compatible client, streaming, schema validation
│   ├── qboot-diagram/        diagram IR, layout, text rendering, vector scenes
│   └── qboot-testkit/        mock model server, fixtures, demo project, test helpers
├── assets/
│   ├── brand/                tensorbee-logo.svg, tensorbee-mark.svg (supplied by user)
│   ├── prompts/              default prompt pack (copied from spec/08-prompts)
│   ├── schemas/              JSON schemas (copied from spec/05-schemas)
│   └── templates/            project skeleton templates per language
└── xtask/                    cargo xtask ci, brand, schemas, bindings
```
