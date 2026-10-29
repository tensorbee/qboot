# 10 — App shell: windows, menus, project lifecycle, packaging

qboot is a desktop application only; there is no command-line interface. Every engine
command (spec/03 §5) is reachable from the window (screen action, menu item and
command palette entry).

## 1. Launch and project lifecycle

- Launching the app opens the last project window(s) that were open at quit; if none,
  the Welcome window (spec/09 §5.1).
- **Open folder** (`⌘O`, Welcome, drag a folder onto the window or the Dock icon):
  if the folder (or a parent) contains `qboot.toml`, open that project; otherwise
  offer "Create a project here" (init wizard) or Cancel.
- **New project** (`⌘N`): native folder picker (with "New Folder"); the folder must be
  empty or contain only `.git`; then the init wizard.
- One window per project. Opening a project already open focuses its window.
  If another qboot process holds `.qboot/lock`, the project opens read-only with a
  banner (spec/01 §5).
- Closing the last project window shows Welcome (macOS: the app stays running, as is
  native; Linux: quitting when the last window closes).
- Quit (`⌘Q`) and close window (`⌘W`) confirm if a model call is running or the
  composer holds unsent text.
- Recent projects (max 10) are stored in `~/.config/qboot/ui.toml`.

## 2. Menu bar

Native menus (Tauri menu API). Items that do not apply in the current state are
disabled with their reason in the palette; items for features not yet built do not
exist (CLAUDE.md rule 4).

| Menu | Items |
| --- | --- |
| qboot (macOS app menu) | About qboot · Settings… `⌘,` · Services · Hide · Quit `⌘Q` |
| File | New Project… `⌘N` · Open Folder… `⌘O` · Open Recent ▸ · Close Window `⌘W` · Open in Editor `⌘E` · Reveal in Finder `⌘⇧E` · Export Diagrams… |
| Edit | Undo/Redo (text fields) · Cut/Copy/Paste · Select All · Find `⌘F` |
| View | Command Palette `⌘K` · Toggle Sidebar `⌘\` · Toggle Inspector `⌘I` · Toggle Theme `⌘⇧T` · Zoom In/Out/Reset · Reload Files `⌘⇧R` |
| Layer | Vision…Sprint 0 `⌘1`–`⌘5` · Start Layer · Run Round · Analyse Answers · Close Interview · Playback · Redraw · Draft · Approve… · Recheck · Check Gates |
| Model | Doctor `⌘D` · Cancel Call `⌘.` · Calls `⌘⇧L` |
| Window | Minimise · Zoom · project windows |
| Help | qboot Help `?` · Keyboard Shortcuts · Open Log Folder · Open Specification |

## 3. Engine command → app action

| Command | Where in the app |
| --- | --- |
| `Doctor` | Model › Doctor; header model pill; Welcome |
| `Init(IntakeAnswers)` | New Project / "Create a project here" → init wizard |
| `StartLayer(l)` | Home next-step card; Layer menu; stepper step |
| `RunRound(scope)` | Interview screen "Next round"; Layer menu |
| `SetAnswer(qid, Answer)` | Question cards; composer |
| `IngestAnswers(scope)` | Interview "Analyse answers ⌘⏎" |
| `CloseInterview(l, force)` | Round summary "Close interview"; force asks for a reason |
| `Split` | Runs inside Close interview for the backlog layer |
| `AnswerCategory(scope, category, text)` | Coverage inspector at the round cap |
| `Reopen(scope)` | Banner on playback/drafting/review when new open questions exist |
| `Playback(l)` / `MarkDiagram` / `Redraw(l)` | Playback screen |
| `Draft(l)` / `Redraft(l)` | Playback "Draft documents"; Document review "Redraft" |
| `Review(l)` | Backlog board "Finish refinement" |
| `Approve(l)` | Document review "Approve…" → approval dialog |
| `Recheck(l)` | Stale banner "Mark reviewed" |
| `Refine(story)` | Backlog board → story refine |
| `PlanSprint0` | Home next-step card when backlog is approved |
| `Check` | Layer › Check Gates (results in the gate report sheet) |
| `Status` | Home dashboard (always visible; no separate action) |

Settings actions replace the former CLI utilities: Settings › Prompts › Reset to
default (per role or all), File › Export Diagrams… (DOT, Mermaid, text), Calls ›
"Export as test scenario…".

## 4. Opening files outside qboot

"Open in editor" runs `[ui].editor` (e.g. `code -g {path}:{line}`, `zed {path}:{line}`,
`open -a "Sublime Text" {path}`) when set, otherwise the OS default application for
the file type. "Reveal in Finder" (Linux: the file manager) selects the file.
Edits are picked up by the file watcher (spec/01 §5).

## 5. Notifications

When the window is not focused and a model call longer than 10 s, a gate run or G12
finishes, qboot posts one native notification ("Architecture round 3 ready — 6
questions"). Clicking it focuses the project window at the relevant screen.
Notification permission is requested the first time it is needed.

## 6. Packaging and distribution

- `pnpm tauri build` produces a `.app` and `.dmg` (macOS, Apple Silicon) and an
  AppImage and `.deb` (Linux). Release profile: LTO, stripped.
- Bundle identifier `io.tensorbee.qboot` (product name open decision D8).
- Code signing and notarisation for macOS are required before the app is shared
  outside the team (open decision D11); unsigned builds are fine for development.
- No auto-update in v1; no telemetry; the app makes network requests only to the
  configured model endpoint.

## 7. Developer tools (not part of the product)

These are cargo binaries/examples for development and tests, not user-facing commands:

| Tool | Purpose |
| --- | --- |
| `cargo run -p qboot-testkit --bin mock-model -- --fixtures <dir>` | fake OpenAI-compatible server (spec/13 §3) |
| `cargo run -p qboot-model --example smoke -- --url <server>` | one real call, prints the call log (M1) |
| `cargo xtask <task>` | `ci`, `brand`, `schemas`, `bindings` (spec/01 §1) |
