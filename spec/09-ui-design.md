# 09 — UI design (desktop app)

This file is as binding as the functional spec. qboot is a native desktop application
built with **Tauri v2** and a **React + TypeScript** front end. The target is a bold,
modern developer tool: monochrome, square, typographic, keyboard-first with full
mouse support, and never "a web page in a window". The look is an engineering
drawing rather than a dashboard: hard rules, title blocks, numbered sequence, and
emphasis by inversion. (Revised 2026-10-26 after M0 review: no rounded corners, black
and white.)

## 1. Design principles

1. **One focal point.** Every screen has one primary area; everything else is
   quieter (muted text, thin rules). The focused region shows a 2 px edge in the
   text colour.
2. **Black, white, and inversion.** The interface is greys between `bg` and `text`.
   Emphasis (where you are, what to do next, the primary action, the selection) is a
   solid block of the text colour with the background colour on top. Status colours
   appear only as small square markers and short labels.
3. **Nothing hidden behind the model.** Every model call is visible while it runs
   (role, tokens, speed, reasoning collapsible) and inspectable afterwards.
4. **Files are visible.** Every artifact on screen shows its path; "Open in editor"
   and "Reveal in Finder" are always one action away; edits made outside appear live.
5. **Zero jank.** No layout shift when content streams in, no blocking the UI thread,
   no flash of unstyled content, no spinner where a skeleton fits.
6. **Keyboard complete, mouse complete.** Every action has a shortcut or palette
   entry; every visible control can be clicked.
7. **Native where it matters.** Native window chrome, menu bar, file dialogs,
   notifications and context menus; custom UI inside the window.

## 2. Design tokens

Tokens live in `app/src/theme/tokens.ts` and are emitted as CSS custom properties on
`:root[data-theme=…]`. Users may override colour tokens in `~/.config/qboot/theme.toml`.
Components use tokens only; no raw colours, sizes or font names outside the theme
module (enforced by a lint rule).

### 2.1 Colours — `tensorbee-dark` (default)

| Token | Hex | Use |
| --- | --- | --- |
| `bg` | `#0A0A0A` | window background |
| `surface` | `#0A0A0A` | panes, sidebar (separated from each other by rules, not fills) |
| `surface_raised` | `#161616` | hover rows, chips, raised controls |
| `border` | `#2A2A2A` | 1 px rules between panes, rows and cells |
| `border_focus` | = `accent` | focus ring, focused pane edge |
| `text` | `#FAFAFA` | primary text |
| `text_muted` | `#A3A3A3` | secondary text |
| `text_faint` | `#737373` | icons, placeholders, disabled (readable secondary text uses `text_muted`) |
| `accent` | `#FAFAFA` | = text: inverted blocks (current step, next step, selection, primary button, tooltip), focus |
| `accent_soft` | `#262626` | empty coverage segments, quiet fills |
| `info` | `#6EA8FE` | model activity markers |
| `good` | `#57B98A` | passed gates, approved markers |
| `warning` | `#E8833A` | open questions `?Q`, assumed coverage, stale |
| `critical` | `#E5534B` | failed gates, errors |
| `reasoning` | `#8C7AE6` | model reasoning stream |

Each status colour also has a `*_soft` variant (12% on `surface`) for the `?Q` chip
and banner backgrounds.

### 2.2 Colours — `tensorbee-light`

`bg #FFFFFF`, `surface #FFFFFF`, `surface_raised #F4F4F4`, `border #E2E2E2`,
`text #0A0A0A`, `text_muted #525252`, `text_faint #737373`, `accent #0A0A0A`,
`accent_soft #E8E8E8`, `info #2C67C7`, `good #28794C`, `warning #AA5210`,
`critical #C4352D`, `reasoning #6650C8`.

Every pair meets §10: text ≥ 4.5:1, status colours ≥ 4.5:1 as small text,
`text_faint` ≥ 3:1 on every surface (unit-tested).

### 2.2a Colours — `high-contrast`

`bg #000000`, `surface #000000`, `surface_raised #1A1A1A`, `border #FFFFFF`,
`text #FFFFFF`, `text_muted #E0E0E0`, `text_faint #BDBDBD`, `accent #FFD400`,
`accent_soft #403500`, `info #7FC8FF`, `good #4CFF8F`, `warning #FFB000`,
`critical #FF5C5C`, `reasoning #C9B8FF`. Borders 1 px solid. The yellow accent is the
only non-monochrome emphasis in any theme, kept for low-vision users.

`[ui].theme = "system"` follows the OS appearance (dark ↔ light) live.

The Welcome and project headers also expose a keyboard-accessible theme selector
with Dark, Light, High contrast and System. It saves the same user appearance
preference as Settings. A failed save restores the previous selection and shows
the error; the demo retains its preference in browser storage.

Brand colour (D2, decided 2026-10-26): monochrome. The TensorBee mark is drawn in the
text colour; there is no hue accent in the dark and light themes.

### 2.3 Typography

Fonts are bundled with the app (the app works offline; no font CDN):

| Token | Family | Use |
| --- | --- | --- |
| `font_ui` | Archivo (variable, weight and width axes), fallback system UI font | all UI text at normal width |
| display voice | Archivo at `font-stretch: 125%`, weight 800, uppercase, +0.04–0.14em tracking | pane and card titles, section labels, the wordmark, dialog titles, stepper labels, the next-step label, welcome headline |
| `font_mono` | JetBrains Mono, fallback system monospace | IDs, trace tags, code, metadata cells, status bar, kbd, tooltips, model output, file paths |

The display voice is used for labels and titles only, never for running text.

| Token | Size / line height / weight | Use |
| --- | --- | --- |
| `text_xs` | 11 / 16 / 500 | badges, metadata cells, status bar, kbd |
| `text_sm` | 12 / 18 / 400 | hints, trace tags, table cells |
| `text_md` | 13 / 20 / 400 | default body |
| `text_lg` | 15 / 22 / 600 | inspector headings, help summary |
| `text_xl` | 20 / 28 / 600 | palette input, error titles |
| `text_2xl` | 28 / 36 / 650 | launch screen |
| display labels | 10–11 px, display voice | titles and labels |
| statements | 26 / 32 / 700 | the next-step text on Home |
| headline | 44 / 42 / 800, display voice | welcome |

Numbers in tables and counters use tabular figures. Never use italics for meaning.
UI scale follows `[ui].font_scale` (0.85–1.4, default 1.0) and View › Zoom (⌘+ / ⌘−).

### 2.4 Text styles

- Trace tags `R-VIS-001`: `font_mono`, `text_sm`, `text_muted` on `surface_raised`,
  square chips; open `?Q-…`: same chip in `warning` on `warning_soft`, bold.
- Keys in hints: `<kbd>` — `font_mono` `text_xs`, 1 px `border`, square, e.g. `⌘K`, `⏎`.
- Section labels: display voice, 10 px, `text_muted`.

### 2.5 Spacing, corners, rules, elevation

- Spacing scale (px): 2, 4, 8, 12, 16, 24, 32, 48. Pane padding 24; card padding
  12 × 16; gap between cards 16.
- **Corners: square everywhere (radius 0).** No rounded corners on any control,
  card, chip, popover, dialog, scrollbar thumb or icon.
- Rules: 1 px `border` between panes, rows, table rows and title-block cells. Panes
  are separated by rules, never by gaps or fills.
- Elevation: no soft shadows. Popovers, menus, dialogs, toasts and the expanded rail
  are framed by a 1 px line in the text colour and cast a hard offset block
  (popover 6 px, modal 10 px, solid, no blur) over a `bg` scrim at 60%.
- Focus ring: 2 px `border_focus`, 2 px offset, on `:focus-visible` only.

### 2.6 Symbols and icons

Status markers are qboot's own sharp-cornered SVGs (12–16 px, mitred joins, square
caps). Other icons come from Lucide (16 px, 2 px stroke). No emoji, no icon fonts.
Status always pairs a colour with a shape or word:

| Meaning | Marker |
| --- | --- |
| approved / pass | square with check, `good` |
| fail / error | square with cross, `critical` |
| open question / warning | solid diamond, `warning` |
| in progress | spinner (§8), `info` |
| not started | empty square, `text_faint` |
| current step | solid square, `accent` |
| stale | rotate-ccw, `warning` |
| model online / offline / busy | solid square `good` / solid square `critical` / spinner |
| assumption | approx (`≈`), `text_muted` |

## 3. Window and layout

### 3.1 Window

- One window per open project; a project folder can be open in only one window
  (spec/01 §5). The welcome window has no project.
- macOS: transparent title bar with inset traffic lights (`titleBarStyle: Overlay`);
  the header (§3.3) is the drag region. Linux: native decorations, header below.
- Minimum window size 960 × 600; default 1440 × 900; size, position and maximised state
  restored per project from `ui.toml`.

### 3.2 Frame (≥ 1360 px wide, "wide")

```
┌───────────────────────────────────────────────────────────────────────────────────────────────┐
│ ●●●  [logo] qboot  doc-approvals   ✓ Vision ─ ● Architecture ─ ○ Contracts ─ ○ Backlog ─ ○ S0   ● qwen 32k 38 t/s  ⌘K │  header 52 px
├───────────────┬─────────────────────────────────────────────────────────┬──────────────────────┤
│ SIDEBAR       │ MAIN                                                    │ INSPECTOR            │
│ (layers,      │ (the current screen: interview, playback, document,     │ (coverage, open      │
│  artifacts,   │  board …)                                               │  questions, gates,   │
│  backlog,     │                                                         │  model call details) │
│  calls)       ├─────────────────────────────────────────────────────────┤                      │
│ 240 px        │ ❯ composer: answer / note                     ⏎ send    │ 320 px               │  composer 44–176 px
├───────────────┴─────────────────────────────────────────────────────────┴──────────────────────┤
│ architecture · playback   2 open ?Q   G3 ✓ G4 ✗   ctx 41%                     ⏎ answer  ? help  │  status bar 28 px
└───────────────────────────────────────────────────────────────────────────────────────────────┘
```

The composer belongs to the main column (it addresses the main screen's subject).

### 3.3 Responsive breakpoints (window width)

| Width | Layout |
| --- | --- |
| ≥ 1360 px | Header, sidebar, main + composer, inspector, status bar |
| 1100–1359 px | Sidebar collapses to a 56 px icon rail (expands as an overlay on hover after 150 ms or on focus); inspector stays |
| 960–1099 px | Rail + main; inspector becomes a slide-over panel from the right (`⌘I` toggles) |
| < 960 px | Not reachable (minimum window width) |

Sidebar and inspector widths are user-resizable by dragging the 1 px divider
(4 px hit area, `col-resize` cursor) or with `⌘⌥←/→` while that pane has focus;
double-click a divider to reset. Ranges: sidebar 200–360, inspector 280–440, main
≥ 480. Persisted in `~/.config/qboot/ui.toml`.

### 3.4 Header

- Left (after the traffic lights on macOS): logo (§4), `QBOOT` in the display voice, then the
  project name in `font_mono` `text_muted` after a 1 px rule; an inverted `DEMO`
  badge when showing the demo project.
- Centre: **layer stepper**, one segmented bar of square cells divided by 1 px rules.
  Each cell: its number in the workflow (`1`–`5`, mono), the name in the display voice,
  and its status marker. The current layer is the inverted cell; approved cells show
  the `good` check marker; stale cells are `warning` with the rotate icon. Hover
  shows a tooltip with state, rounds and approval time. Click a step to open that
  layer. Below 1360 px names shorten to codes (`VIS ARC CON BLG S0`); below 1100 px
  icons only (tooltips carry the names).
- Right: model status box `■ QWEN 32K 38 T/S` (mono, square, dashed rule while not
  configured; marker = online/offline/busy; busy shows the spinner); click opens
  Doctor. Then the `⌘K` button (opens the palette).

### 3.5 Status bar

Left: `layer · state`, open-question count (warning), last gate results as compact
badges, context usage of the last call. Right: the 3–5 most useful shortcuts for the
focused region, then `? help`. Items drop from the left of the hint list when space is
short; nothing wraps.

## 4. Brand and logo

### 4.1 Assets

The user supplies the TensorBee logo in `assets/brand/` (`tensorbee-logo.svg`, and
`tensorbee-mark.svg`, the symbol without the wordmark). qboot never draws an invented
logo. `cargo xtask brand` (run at development time, outputs committed):

1. Produces themable SVGs for the app (`app/src/brand/`): every fill/stroke replaced
   with `currentColor`, so the logo takes the theme's `text` colour (the supplied
   artwork is single-colour `#333`, invisible on the dark theme otherwise). Live
   `<text>` is converted to outlines so rendering never depends on installed fonts.
2. Generates the app icon set from the mark (`tauri icon`: `.icns`, `.png` sizes) on a
   `accent`-free neutral tile, into `crates/qboot-app/icons/`.

### 4.2 Placement

| Where | Asset | Size |
| --- | --- | --- |
| Header | mark | 20 px tall |
| Welcome, launch screen, About | full logo | 40 px tall |
| Dock / taskbar / window icon | app icon | OS sizes |

The logo never moves or animates in the header.

### 4.3 Launch screen

Shown only while the engine opens the project (never artificially delayed): full
logo, `qboot` and the tagline "design-first bootstrapping for local models", then the
model and project line. Fades in over 240 ms only if loading takes longer than 150 ms;
under reduced motion there is no fade.

## 5. Screens

Every screen below must exist as a visual snapshot test at 1440 × 900 and 1024 × 700
(spec/13). Wireframes show the MAIN region unless noted.

### 5.1 Welcome (no project open)

```
┌─ Welcome ──────────────────────────────────────────────────────────────┐
│                                [logo]                                  │
│                                                                        │
│   New project…              Choose an empty folder              ⌘N     │
│   Open folder…              Open an existing qboot project      ⌘O     │
│   Check model connection    Run Doctor                          ⌘D     │
│                                                                        │
│   RECENT                                                               │
│   doc-approvals      ~/work/doc-approvals     architecture ●          │
│   excel-pii          ~/work/excel-pii         backlog ✓               │
└────────────────────────────────────────────────────────────────────────┘
```
Native folder pickers. Dropping a folder onto the window opens it. A folder that is
not a qboot project offers "Create a project here" (the init wizard). Recent projects
show a context menu: Open, Reveal in Finder, Remove from list.

### 5.2 Home dashboard (project open)

Cards in a responsive grid (2 columns when MAIN ≥ 880 px, else 1):
- **Next step** card (accent border): the single recommended action as a primary
  button with its shortcut, e.g. "Answer 4 questions in Architecture · Round 3  ⏎".
- **Layers** card: one row per layer with status icon, rounds, coverage mini-bar
  (segmented bar coloured by status mix), approved date.
- **Open questions** card: count by layer, top 5 with links.
- **Model** card: endpoint, model, capabilities (structured output, reasoning,
  context verified), sparkline of tokens/s over the last 10 calls.
- **Recent activity**: last 8 events (gate runs, approvals, external file edits).

### 5.3 Doctor

Checklist that fills in live as probes run; each line: spinner → check/x/diamond with
detail on the right. Failures expand to show the fix (e.g. "Start llama-server with
`-c 32768`", with a copy button). Footer actions: Re-run (`⌘R`), Edit model settings.

### 5.4 Settings

A window-level sheet (`⌘,`) with sections: Model (endpoint, model, context, budget,
temperatures — writes `[model]` of `qboot.toml` or user `config.toml`), Interview,
Planning, Gates, Checks, Diagrams, Appearance (theme, font scale, reduced motion,
show reasoning), Editor (command used by "Open in editor"), Prompts (per-role "Reset
to default"). Every field shows which file it writes and where the current value
comes from (default / user / project). Invalid values are shown inline with the
allowed values; nothing is written until valid.

### 5.5 Init wizard

Full-window form, one question per step with a left progress rail of the 16 intake
questions (I1–I16):
```
┌─ New project · 4 of 16 ────────────────────────────────────────────────┐
│  ✓ Name             │  Project type                                    │
│  ✓ Purpose          │                                                  │
│  ✓ Users            │   ○ Web app        ○ CLI                         │
│  ● Project type     │   ● API service    ○ Desktop app                 │
│  ○ Languages        │   ○ Library        ○ Data pipeline               │
│  ○ Runs on          │   ○ Mixed                                        │
│  …                  │                                                  │
│                     │  Drives: templates, whether wireframes are made  │
│                     │                                                  │
│                     │           Back      Next ⏎      Finish ⌘⏎        │
└─────────────────────┴──────────────────────────────────────────────────┘
```
Text, list (add/remove rows), choice (radio cards), multi-text (token input) and number
(stepper) inputs. Defaults shown as placeholder text; `tab` accepts the default.
Finish shows a summary card, asks whether to `git init` when the folder is not a
repository, then runs skeleton creation and G12 with live command output.

### 5.6 Interview (the most-used screen)
```
┌─ Architecture · Round 3 ──────────────────────────── 4 of 6 answered ──┐
│ ┌─ Q-ARC-014 · failure and recovery ─────────────────────── P1 ──────┐ │
│ │ If the export job crashes mid-file, should a rerun resume or       │ │
│ │ start over?                                                        │ │
│ │                                                                    │ │
│ │ WHY      Decides whether ExportJob needs a checkpoint state        │ │
│ │ DEFAULT  Start over; write to a temp file, rename on success       │ │
│ │ [1 Resume]  [2 Start over]                                         │ │
│ │                                                                    │ │
│ │ ✓ default                                                          │ │
│ └────────────────────────────────────────────────────────────────────┘ │
│ ┌─ Q-ARC-015 · observability ─────────────────────────────── P2 ─────┐ │
│ │ …                                                                  │ │
│                         ⏎ answer  D default  ⇧D all defaults  S skip   │
└────────────────────────────────────────────────────────────────────────┘
```
- Cards in a scrollable list; the selected card has the accent edge; answered cards
  show their answer in a compact line and drop to `text_muted`.
- `⏎` focuses the composer addressed to the question (placeholder "Answer
  Q-ARC-015…"); `1`–`6` choose an option; `D` default; `⇧D` all remaining defaults
  (confirm dialog); `S` skip; "Open round file" opens the round file in the editor.
- When all questions are answered: a bar at the bottom "All answered — Analyse
  answers ⌘⏎". Analysis runs with the model activity panel (§6.3).
- After analysis: a **round summary** card: new requirements (green `+`), superseded
  (old struck through in `text_faint` → new), assumptions (`≈`), coverage changes
  (`unknown → confirmed` with an animated bar fill), contradictions (warning). Actions:
  Next round (`N`), Close interview (enabled when G3 passes; otherwise a tooltip
  explains why).
- Inspector shows the coverage table for the layer: one row per category, status
  icon and colour, evidence count; clicking a category filters the questions.

### 5.7 Playback
- The diagram is drawn as vector graphics (SVG) from the diagram engine's layout
  (spec/07): square nodes, orthogonal edges with arrowheads, labels in `font_ui`,
  trace tags as chips. Pan (drag, scroll), zoom (pinch, `⌘` + scroll, `⌘0` fit,
  `⌘1` 100%).
- Diagram picker in the title (`[` / `]` or the dropdown).
- Elements are selectable: `tab`/arrow keys move between elements in reading order;
  click selects; hover highlights. Selected element: accent outline; its tags,
  requirement texts and notes show in the inspector.
- `?Q` elements pulse twice over 600 ms when the diagram opens (warning colour), then
  stay with a warning outline.
- `A` answer the selected element's open question (composer addressed); `M` mark the
  element wrong and write a note; `R` redraw with notes; `V` toggle **diff view**
  against the previous version (added `good` outline, removed `critical` dashed and
  faded, changed `warning`; the legend lists the changes).
- "View as text" shows the `.txt` rendering exactly as written to disk.
- When G4 and G7 pass: primary action "Draft documents ⌘⏎".

### 5.8 Document review (drafting / review)
- Rendered Markdown (headings, lists, tables, code with syntax colours for
  Rust/TS/Python/SQL/TOML/JSON) with trace tags as chips. Selecting a chip (click or
  `T` to cycle) shows the requirement text in the inspector.
- Left gutter marks per block: square cross untraced (G5), diamond review finding (severity
  colour), change bar for "changed since last draft".
- Inspector: the review panel (§5.13) — findings list (blocking first, each with its
  verified evidence); `⏎` jumps to the finding; `F` "repair" (one more repair attempt
  with this finding), `Q` turn into a question for yourself.
- "Open in editor" (`⌘E`); external edits reload live and re-run G5/G6 in the
  background (debounced 400 ms) with gutter marks updating.
- Footer: "Approve… ⌘⏎" (opens the approval dialog).

### 5.9 Gate report and approval dialog
```
            ┌─ Approve Architecture ─────────────────────────────┐
            │  ✓ G4  No open questions                           │
            │  ✓ G5  Traceability          142 statements        │
            │  ✗ G6  Template completeness 1 issue               │
            │        architecture.md: "Observability" is empty   │
            │  ✓ G7  Diagrams render       4 diagrams            │
            │  ✓ G11 Upstream unchanged                          │
            │                                                    │
            │  Freezes 7 files · sha256:3b1f…a9                  │
            │                        Cancel   Fix first issue ⏎  │
            └────────────────────────────────────────────────────┘
```
Gates run with per-line spinners; when all pass the primary button becomes
"Approve ⏎" (accent), and approval shows a brief success state ("Architecture
approved") with the stepper step animating to `good`.

### 5.10 Backlog board
Kanban columns: `Not ready` (no refine started) · `Refining` (refine started, not Ready)
· `Ready` (G9 Ready) · `Carded` (G9 Carded) — predicates from spec/06 G9. Cards show
story ID, title (2 lines max), epic chip, priority dots, a chain icon if it has unmet
dependencies, `◆ n` open questions, a `walking skeleton` badge. Dragging between
columns is **not** allowed (status is computed from gates; the drop target shows a
"not allowed" cursor and a tooltip explaining why); dragging within a column reorders
priority (writes `backlog.toml`). `⏎` / double-click opens story refine. `V` toggles a
list view (sortable table).

### 5.11 Story refine
Tabs across the top of MAIN: `Story · Questions · Wireframes · Tests · Tasks`, each
with a status icon. Wireframes tab uses the playback viewer (§5.7) with widget
highlighting; Tests tab is a checklist table of test name, covers (AC chips),
Given/When/Then on expand; Tasks tab lists cards with a size bar
(`est 120 / 300 lines`) and a context budget bar.

### 5.12 Calls (model activity log)
Sidebar → Calls lists every call: time, role, layer, status icon, attempts,
prompt/completion tokens, duration, tok/s (virtualised table). `⏎` opens a call: tabs
`Prompt · Output · Reasoning · Validation · Raw JSON` with Copy and "Export as test
scenario…" (writes a mock-server scenario, spec/13 §3).

### 5.13 Review panel and escalations

Every artifact view (document, diagram, story, test list, task card, code task) has a
**review panel** in the inspector:
```
┌─ Review · architecture.md ─────────────┐
│ ✓ Precheck  ✓ Verify  ● Critique 2/4    │   state chain, live
│ attempt 2 of 4                          │
│ LENS  gaps ✓  contradiction ◆1  …       │
│ ◆ blocking · contradiction              │
│   "retries 3 times" vs R-ARC-012        │   evidence, verified ✓
│ LEDGER                                  │
│ 1  G5: 2 untraced blocks      sig 4f2a  │
│ 2  fixed traces; 1 contradiction        │
└────────────────────────────────────────┘
```
- Every artifact row in the sidebar, Files and board shows a review badge: square check
  `accepted`, diamond `needs human`, shield-alert `overridden`, spinner while a loop
  runs. Nothing is shown as done without a review badge.
- **Escalation card** (MAIN, replaces the artifact view's footer) when a loop stops
  (spec/15 §3.4): the reason ("same failure twice", "4 attempts"), the failure digest,
  the ledger, and actions Fix it myself (`⌘E`), Retry with a note, Accept with
  override (disabled with a tooltip when a deterministic check fails), Discard.
- The model activity panel (§6.3) shows the review state and attempt in its title:
  `Model · reviewer (contradiction) · attempt 2/4`.
- Code-loop tasks (M11) show the red-first result and frozen tests with a lock icon.

### 5.14 Files
Sidebar section listing project artifacts as a tree with state badges; `⏎` opens in
the viewer appropriate to the type (Markdown viewer, diagram viewer, TOML/JSON viewer
with syntax colours); context menu: Open in editor, Reveal in Finder, Copy path.

### 5.15 Command palette (`⌘K`)
Centred popover, 640 px wide, fuzzy search over every command in spec/03 §5, screens,
files and recent calls. Rows: icon, name, context hint, shortcut right-aligned.
Typing filters with matched characters highlighted in `accent`. Disabled commands are
not listed (never show unavailable actions).

### 5.16 Help (`?`)
Sheet with shortcuts grouped by context (global, current screen, focused region),
plus a one-paragraph explanation of the current layer state and what the next step is.

## 6. Components

Built on accessible headless primitives (Radix UI) styled with tokens.

| Component | Spec |
| --- | --- |
| Pane | `surface`, 1 px rules; **title block**: 40 px row, title in the display voice on the left, mono metadata cells divided by 1 px rules on the right (e.g. `PHASE ARC │ 4 OPEN ?Q`); focused pane shows a 2 px `accent` top edge |
| Next step | the single inverted block on Home: display-voice label, 26 px statement, mono note |
| Card | `surface` with a 1 px `border` frame, square; title row 36 px with a 1 px rule below (a small title block); body padding 12 × 16 |
| List | rows 34 px, square; selected row **inverted** (`accent` background, `bg` text); hover row `surface_raised`; 1 px rules between rows where rows are dense; virtualised above 200 rows |
| Composer | §6.1 |
| Stepper | header centre (§3.4) |
| Coverage bar | per category: 10 segments, good = confirmed, warning = assumed, faint = unknown |
| Toast | §6.2 |
| Button | square, 32 px, 1 px frame in the text colour; primary is inverted; ghost has no frame until hover |
| Dialog | centred, `surface` framed by 1 px `text`, hard 10 px offset block, scrim, `esc` closes, focus trapped, returns focus on close |
| Tabs | display-voice labels; active tab inverted |
| Badge / chip | square; badges are mono uppercase `text_xs` with a 1 px frame in their colour (DEMO is inverted); chips are mono on `surface_raised` |
| Table | header `text_xs` uppercase `text_muted`, no zebra, numbers right-aligned with tabular figures |
| Diff | gutter `+` / `−` / `~` coloured; unified for text, element-level for diagrams |
| Progress | 2 px bar `accent` over `border` track with percentage right; indeterminate = moving segment |
| Tooltip | after 400 ms hover, inverted (`accent` background, `bg` text), mono `text_xs`, single line, stays on screen |
| Context menu | native OS context menu (Tauri menu API) |

### 6.1 Composer
- One line by default, grows to 6 lines as text wraps, then scrolls; `⇧⏎` inserts a
  newline; `⏎` submits.
- Leading `❯` glyph in `accent`; placeholder in `text_faint` describing what `⏎` will do:
  "Answer Q-ARC-015…", "Note on edge:export-store…", "Type / for actions".
- `/` at the start opens inline command completion (same commands as the palette).
- `↑` in an empty composer recalls the previous entry for the same target.
- History per target persisted in `.qboot/ui-history.toml`.

### 6.2 Toasts
Bottom-right inside the window above the status bar, max 3 stacked, width ≤ 360 px.
Slide in from the right over 120 ms; auto-dismiss after 4 s (paused while hovered;
errors stay until dismissed). Levels: info, good, warning, critical with a matching
left edge and icon. When the window is not focused and a long model call (> 10 s)
finishes, a native notification is shown instead.

### 6.3 Model activity panel (live)
While a call runs, the inspector (or a bottom sheet when the inspector is hidden)
shows:
```
┌─ Model · interviewer ──────────────────┐
│ ⠋ generating   1.8s   312 tok  41 t/s  │
│ ctx ~13.1k / 19.6k  ━━━━━━━━━━━━──── 67% │
│ ▸ Reasoning (collapsed, 1.2k tok)      │
│ { "questions": [                       │
│   { "key": "tmp:1",                    │
│     "category": "failure and reco…     │  ← tail of output, font_mono
│ Cancel  esc                            │
└────────────────────────────────────────┘
```
- Reasoning is collapsed by default (`[ui].show_reasoning`), expandable; rendered in
  the `reasoning` colour.
- Retry shows `↻ attempt 2/3 — schema: /questions/2/options: too many items`.
- Output streams without layout shifts: the panel has a fixed height and shows the
  tail; streamed text is appended in at most 30 updates per second.

## 7. Interaction

### 7.1 Shortcuts

`⌘` means Cmd on macOS and Ctrl on Linux. Every shortcut also appears in the native
menu bar (spec/10 §2), so it is discoverable and works with the OS accessibility tools.

| Shortcut | Action |
| --- | --- |
| `⌘K` | command palette |
| `?` | help (when not typing) |
| `⌘1`–`⌘5` | open layer Vision … Backlog, Sprint 0 |
| `⌘⇧H` / `⌘⇧I` / `⌘⇧P` / `⌘⇧D` / `⌘⇧B` / `⌘⇧L` | home, interview, playback, documents, backlog, calls |
| `⌘I` | toggle inspector |
| `⌘\` | toggle sidebar |
| `F6` / `⇧F6` | cycle focus: sidebar → main → composer → inspector |
| `esc` | cancel running call (confirm if > 10 s elapsed) / close popover or dialog / clear selection |
| `⌘.` | cancel the running model call |
| `⌘E` | open the focused artifact in the editor |
| `⌘⇧R` | reload all files from disk |
| `⌘⇧T` | toggle theme dark/light |
| `⌘,` | settings |
| `⌘N` / `⌘O` / `⌘W` / `⌘Q` | new project / open folder / close window / quit (confirm if unsent composer text or a call is running) |

**Precedence:** the focused component's bindings win over the screen's, which win
over global ones. Single-letter shortcuts are inactive while a text input has focus.
Vim-style `j/k` work in lists and card stacks where no other binding uses the key.
All bindings are configurable in `~/.config/qboot/keys.toml`; menus, help and the
palette reflect the active bindings.

### 7.2 Mouse and trackpad
Click focuses and selects; double-click opens; scroll and trackpad gestures scroll the
hovered region; pinch zooms diagrams; drag dividers; hover shows tooltips after
400 ms; right-click opens a native context menu wherever there are actions. Text in
documents, model output and call logs is selectable and copyable; chrome is not.

### 7.3 Focus model
Exactly one focused region; focus is visible (`:focus-visible` ring or accent edge).
Opening a dialog traps focus; closing restores it. Screen switches remember per-screen
focus, selection and scroll position.

## 8. Motion

| Animation | Spec |
| --- | --- |
| Spinner | 12 px ring, 800 ms per turn, `info` |
| Streaming caret | `▌` blinking 530 ms at the end of streamed output |
| Coverage bar fill | segments fill left→right over 300 ms |
| Stepper completion | step colour eases `accent` → `good` over 200 ms, check replaces dot |
| Toast | slide-in 120 ms, fade-out 150 ms |
| `?Q` pulse | 2 pulses over 600 ms on diagram open |
| Popover / dialog | fade + 4 px rise over 120 ms |
| Screen change | none (instant); no full-screen transitions |

Animations use CSS transitions or the Web Animations API with `transform`/`opacity`
only (no layout-triggering properties). `prefers-reduced-motion` or
`[ui].reduced_motion = true` disables all but the spinner.

## 9. States every screen must design

- **Loading** (skeleton rows in `border`, not spinners everywhere),
- **Empty** (one sentence + the action that fills it),
- **Error** (what failed, the error code, the fix, actions: Retry / View log),
- **Model offline** (header dot critical; actions needing the model are disabled
  with tooltip "Model offline — run Doctor"; everything else works),
- **Read-only** (project open in another window or locked file: banner on
  `warning_soft`),
- **Stale** (layer banner "Upstream changed: vision.md. 3 items cite changed
  requirements" with a link to the impact list).

## 10. Accessibility and platforms

- No meaning by colour alone: every status has an icon or word.
- Contrast: body text ≥ 4.5:1, large text and icons ≥ 3:1 in every theme (tested).
- Every control has an accessible name; regions are ARIA landmarks; the screen reader
  announces streamed model status changes politely (not every token).
- Full keyboard operation; visible focus; dialogs trap focus.
- Respect OS reduced motion, increased contrast (suggest `high-contrast`) and
  appearance (`system` theme).
- Platforms: macOS 13+ on Apple Silicon (WKWebView) is primary; Linux (WebKitGTK 4.1)
  must build and pass tests. Windows is out of scope for v1 (open decision D12).

## 11. Performance budgets

| Metric | Budget |
| --- | --- |
| Cold start to interactive window | < 800 ms (release build, M1 Mac) |
| Input to next paint | < 16 ms p95 |
| Idle CPU | ~0% (no timers or animation frames without animation or I/O) |
| Memory (app + webview) with 1,000 requirements, 200 stories | < 350 MB |
| IPC round trip for a snapshot update | < 5 ms p95 |
| Diagram layout (max IR size) | < 20 ms |
| Scrolling any list of 1,000 rows | 60 fps (virtualised) |

Benchmarks: Rust side with `criterion` (`crates/*/benches`); front end with a
Playwright performance test that records long tasks and frame times
(`app/e2e/perf.spec.ts`).
