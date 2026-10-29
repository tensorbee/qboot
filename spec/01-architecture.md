# 01 — Architecture

qboot is a Tauri v2 desktop application: a Rust back end that owns all project state,
model calls and file I/O, and a React + TypeScript front end rendered in the system
webview that is purely a view and editor over that state.

## 1. Crates and packages

| Unit | Kind | Depends on | Responsibility |
| --- | --- | --- | --- |
| `crates/qboot-app` | Tauri v2 binary | core, model, diagram | window and menu management, Tauri commands and events (thin adapter over `Engine`), per-window engine instances, native dialogs, notifications, logging setup |
| `crates/qboot-core` | lib | model, diagram | config, project store, file formats, workflow engine, context assembler, gates, **review engine and runner** (spec/15), ID allocation, hashing, file watching, Markdown block model for the document viewer |
| `crates/qboot-model` | lib | — | OpenAI-compatible HTTP client, SSE streaming, think-block stripping, JSON extraction, schema validation, retries, request log, capability probing |
| `crates/qboot-diagram` | lib | — | diagram IR types, validation, layout, text rendering (`.txt` files), vector scene output for the app, DOT/Mermaid export |
| `crates/qboot-testkit` | lib + dev bin | core, model | mock OpenAI-compatible server replaying fixtures (`mock-model`), temp-project builders, the demo project, engine test helpers |
| `app/` | React + TS (Vite) | `@tauri-apps/api` | screens, components, theme, input, animation, brand; talks to Rust only through generated typed bindings |
| `xtask` | bin | core | `ci`, `brand` (logo assets), `schemas` (copy/validate), `bindings` (generate/check TS types) |

Rules:
- `qboot-core`, `qboot-model` and `qboot-diagram` must not depend on Tauri or anything
  UI-specific. `qboot-app` contains no domain logic: every command handler is a
  one-line call into `Engine`.
- The front end never touches the file system, the network or the model. It sends
  `Command`s and renders `ProjectSnapshot`s and `Event`s. Tauri capabilities grant it
  only qboot's own commands plus the dialog, notification, clipboard, opener and
  window plugins.
- All types crossing the IPC boundary derive `serde` + `specta`; `cargo xtask bindings`
  generates `app/src/ipc/bindings.ts`, and CI fails if it is out of date.

## 2. Third-party dependencies

Use the latest stable versions at implementation time; commit `Cargo.lock` and
`pnpm-lock.yaml`.

### Rust

| Purpose | Crate |
| --- | --- |
| App shell | `tauri` 2, plugins: `dialog`, `notification`, `opener`, `clipboard-manager`, `window-state`, `log`, `single-instance` |
| Typed IPC | `specta`, `tauri-specta` (or `ts-rs` if tauri-specta is not stable for Tauri 2) |
| Async runtime | `tokio` (rt-multi-thread, macros, sync, time, fs, process) |
| HTTP | `reqwest` (rustls, json, stream), `eventsource-stream` or hand-rolled SSE parser |
| Serialization | `serde`, `serde_json`, `toml`, `toml_edit` (preserve formatting when editing user TOML) |
| Schema validation | `jsonschema` |
| Errors | `thiserror` (libs), `anyhow` (app binary only) |
| Logging | `tracing`, `tracing-subscriber`, `tracing-appender` |
| Hashing | `sha2`, `hex` |
| File watching | `notify` (+ debouncer) |
| Markdown | `pulldown-cmark` (gates and the document block model) |
| Diff | `similar` |
| Time | `time` or `chrono` (pick one) |
| Unicode width | `unicode-width`, `unicode-segmentation` (text diagrams) |
| Brand assets | `resvg`/`usvg` (xtask only) |
| Tests | `insta`, `tempfile`, `pretty_assertions`, `proptest`, `criterion` |

### Front end (`app/`)

| Purpose | Package |
| --- | --- |
| Build | `vite`, `typescript` (strict), `@vitejs/plugin-react` |
| UI | `react` 19, `react-dom` |
| Tauri | `@tauri-apps/api` 2, plugin JS packages matching the Rust plugins |
| Accessible primitives | `@radix-ui/react-*` (dialog, popover, tooltip, tabs, scroll-area, …) |
| Command palette | `cmdk` |
| State | `zustand` (UI state; project state comes from the engine snapshot) |
| Lists | `@tanstack/react-virtual` |
| Icons | `lucide-react` |
| Syntax highlighting | `shiki` with bundled grammars for Rust/TS/Python/SQL/TOML/JSON (offline) |
| Drag and drop | `@dnd-kit/core` (backlog reorder) |
| Fonts | `@fontsource-variable/inter`, `@fontsource/jetbrains-mono` (bundled) |
| Tests | `vitest`, `@testing-library/react`, `@playwright/test` |
| Lint/format | `eslint` (typescript-eslint, react-hooks, jsx-a11y), `prettier` |

Package manager: `pnpm` (open decision D10).

## 3. Runtime model

```
┌────────────────────────────── qboot app process ───────────────────────────────┐
│                                                                                │
│  Webview (React)            IPC (typed)            Rust                        │
│  ┌──────────────┐  invoke(Command) ─────────▶ qboot-app ──▶ core::Engine         │
│  │ screens,     │                                  │          owns ProjectStore │
│  │ store (UI    │  ◀──── event "engine" (Event) ───┤          (files, watched)  │
│  │ state only)  │  ◀──── event "snapshot" ─────────┘          │                 │
│  └──────────────┘                                             ├─▶ ContextAssembler ─▶ model::Client ─HTTP/SSE─▶ local model server
│                                                               ├─▶ Gates         │
│                                                               ├─▶ Review engine ─▶ Runner (scratch workspace, subprocesses)
│                                                               │   (spec/15)      │
│                                                               └─▶ diagram::layout│
└────────────────────────────────────────────────────────────────────────────────┘
```

### 3.1 Engine API

`qboot-core` exposes one async façade:

```rust
pub struct Engine { /* store, config, client, event tx */ }

impl Engine {
    pub async fn open(root: &Path) -> Result<Engine, CoreError>;
    pub fn subscribe(&self) -> broadcast::Receiver<Event>;
    pub async fn run(&self, cmd: Command, cancel: CancellationToken) -> Result<Outcome, CoreError>;
    pub fn snapshot(&self) -> ProjectSnapshot;   // cheap, read-only view for rendering
}
```

`Command` covers every user action (see `spec/03-workflow-and-state.md` §5). `Event`
streams progress:

```rust
pub enum Event {
    ModelStarted { call_id: CallId, role: Role, est_prompt_tokens: u32 },
    ModelToken   { call_id: CallId, text: String, in_reasoning: bool },
    ModelFinished{ call_id: CallId, usage: Usage, elapsed: Duration },
    ModelRetry   { call_id: CallId, attempt: u8, reason: String },
    GateResult   { gate: GateId, report: GateReport },
    CommandOutput{ stream: Stream, line: String },   // G12 and check commands
    ReviewStep   { run_id: RunId, artifact: PathBuf, state: ReviewState, attempt: u8 },
    ReviewResult { run_id: RunId, outcome: ReviewOutcome }, // Accepted | Escalated
    FileChanged  { path: PathBuf, origin: ChangeOrigin },   // External | Qboot
    StateChanged { layer: Layer, from: LayerState, to: LayerState },
    Notice       { level: Level, text: String },
}
```

### 3.2 IPC adapter (`qboot-app`)

- Each project window owns one `Engine` (Tauri managed state keyed by window label).
  The Welcome window has none.
- Tauri commands: `open_project(path)`, `run(command) -> Outcome` (with a returned
  `RunId`), `cancel(run_id)`, `snapshot() -> ProjectSnapshot`, plus app-level commands
  (recent projects, settings read/write via core config API, open in editor, reveal).
- A forwarding task subscribes to the engine and emits:
  - `engine` events for each `Event`; `ModelToken` events are coalesced to at most
    one emit per 33 ms per call so the webview is never flooded;
  - `snapshot` events with the new `ProjectSnapshot` whenever state changes
    (debounced 16 ms). Snapshots are versioned; the front end drops stale ones.
- Long work always runs on the Tokio runtime; no command handler blocks.

### 3.3 Front-end architecture (unidirectional data flow)

- Project state is **only** the latest `ProjectSnapshot` received from Rust; the front
  end never derives or caches domain state of its own.
- UI state (focus, routes, selection, scroll, composer drafts, toasts, open dialogs)
  lives in a `zustand` store; actions are plain functions; rendering is React.
- Engine `Event`s feed transient UI (model activity panel, gate spinners, toasts).
- Every in-flight model call is cancellable from the UI (`esc` / `⌘.`).
- No timers run while idle: animations stop when finished; polling (model pill,
  spec/09 §3.4) runs in Rust, not in the webview.
- The front end can be built and run in a plain browser against mocked IPC
  (`@tauri-apps/api/mocks`) for visual tests and the demo project (spec/13).

## 4. Error handling

- Library errors are typed (`thiserror`), with a stable `code()` string (e.g.
  `model.schema_invalid`, `gate.g5_untraced`, `store.parse.round_file`) serialised
  across IPC as `{ code, message, detail, path?, line? }` and shown in the error state
  (spec/09 §9).
- No `unwrap()`/`expect()` outside tests and provably infallible spots (comment why).
- A Rust panic is logged with a backtrace and shown in a native error dialog with the
  log path and "Copy details"; the window stays usable where possible.
- Front end: a React error boundary per screen shows the error state with "Reload
  view" and the log path; unhandled promise rejections and `console.error` are
  forwarded to the Rust log (`tauri-plugin-log`).

## 5. Concurrency and files

- One window per project: take an advisory lock on `.qboot/lock`. A second qboot
  process opening the same project gets a read-only window with a banner; the same
  process focuses the existing window (`tauri-plugin-single-instance`).
- All writes are atomic (write temp file in the same dir, fsync, rename).
- Writes made by qboot are tagged so the watcher does not treat them as external.
- External edits to a file open in an editing component: if the local draft is clean,
  reload silently with a toast; if dirty, show a merge dialog (Keep mine / Take theirs
  / View diff).

## 6. Security

- Content Security Policy: `default-src 'self'`; no remote scripts, styles, fonts or
  images; `connect-src` limited to Tauri IPC (the model server is called from Rust).
- Tauri capabilities are per window and minimal (§1).
- Model output is rendered as text or through the Markdown block model; never as raw
  HTML.

## 7. Logging

- Application log: `.qboot/log/qboot.log` for project windows (rolling daily, 7
  files); `~/.config/qboot/log/` for the Welcome window and app-level events. Front-end
  logs are forwarded into the same files with a `webview` target.
- Model call log: one JSON file per call in `.qboot/log/calls/<timestamp>-<role>-<call_id>.json`
  containing the full request, raw streamed text, reasoning text, parsed output,
  validation errors, retries, timings and usage. These are the audit trail and the
  fixtures source for tests (`spec/13-testing.md`).
