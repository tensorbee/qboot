# 07 — Diagram engine (`qboot-diagram`)

## 1. Principle

The model is good at relationships and poor at drawing aligned text. So the model
emits a **diagram IR** (JSON, `spec/05-schemas/diagram_set.schema.json`) and qboot
lays it out once, deterministically, on an integer grid. The one layout is drawn
two ways:

- to `<name>.txt` files (plain Unicode box drawing, or ASCII when
  `[diagrams].charset = "ascii"`), with a legend. These files are what the local model
  reads in later calls and what the user sees in `git diff`; they are the source of
  truth for G7;
- in the app as vector graphics (SVG drawn by the front end from a *scene*): square
  nodes, orthogonal edges with arrowheads, proportional-font labels, tag chips, `?Q`
  elements in the warning colour, the selected element in the accent colour, pointer
  hit-testing per element, pan and zoom;
- and to DOT and Mermaid on export (File › Export Diagrams…), for use outside qboot.

Because both drawings come from the same layout, the app and the `.txt` file always
agree on structure, element order and ids.

## 2. Output of the layout and renderers

```rust
pub fn layout(d: &Diagram, opts: &LayoutOpts) -> Result<Layout, LayoutError>;
pub struct Layout { pub width: u16, pub height: u16, pub items: Vec<Item>,
                    pub legend: Vec<LegendLine>, pub form: Form }   // Form: Full|Compact|List; grid units
pub enum Item {
    Box   { element: ElementId, rect: GridRect, shape: Shape, title: String, tags: Vec<Tag> },
    Edge  { element: ElementId, path: Vec<GridPoint>, head: Head, dashed: bool,
            label: Option<Label> },
    Group { element: ElementId, rect: GridRect, label: String },
    Lifeline { element: ElementId, x: u16, y0: u16, y1: u16 },
    Text  { element: Option<ElementId>, at: GridPoint, text: String, class: StyleClass },
}
pub enum StyleClass { Border, Text, TextDim, Arrow, Tag, TagOpen, Title, Group,
                      Lifeline, Widget(WidgetKind) }

pub fn render_text(l: &Layout, charset: Charset) -> TextRender;  // .txt files, G7
pub fn render_scene(l: &Layout) -> Scene;                        // app, serialised over IPC
```

`Scene` is the same items with grid coordinates, serialised as-is; the front end maps
one grid column to 8 px and one row to 18 px (scaled by zoom) and draws SVG. Element
ids on every item give hit-testing and selection in the app.

## 3. Character sets

| Use | Unicode (default) | ASCII |
| --- | --- | --- |
| box corners | `╭ ╮ ╰ ╯` (nodes), `┌ ┐ └ ┘` (groups, dashed: `┄ ┆`) | `+` |
| lines | `─ │` | `- |` |
| arrows | `▶ ◀ ▲ ▼` heads, async `▷` | `> < ^ v` |
| junctions | `┬ ┴ ├ ┤ ┼` | `+` |
| store node | box with `═` top line | `=` top |
| actor node | `◉ name` (no box) | `(o) name` |
| tags | `R-VIS-001` printed dim; open `?Q-…` printed bold warning | same text |

## 4. Layout algorithms (per kind)

All layouts work on an integer cell grid, are deterministic (same IR → same output),
and must complete in < 20 ms for the maximum IR size allowed by the schema.

### 4.1 `graph` (context, container, deployment, screen flow)
Layered (Sugiyama-style), simplified:
1. Break cycles by reversing back edges (DFS order by node declaration order).
2. Assign layers by longest path from sources.
3. Order nodes within a layer by barycenter, 4 sweeps, ties by declaration order.
4. Node box width = max(label, longest tag line) + 4; height = 3 + tag lines.
   Tags print inside the box under the label, dim, comma-separated, wrapped.
5. Edges: orthogonal routing in channels between layers; one bend pair per edge;
   edge labels placed on the horizontal segment, above the line, never overlapping
   boxes. Parallel edges get separate channel tracks.
6. Groups: dashed rectangle around member nodes with the label in the top border.
   Members of a group are kept contiguous within each layer.
`direction = LR` lays layers left→right; `TB` top→bottom.

### 4.2 `sequence`
Participants as boxes in a top row, equal spacing = max(label width, longest message
label adjacent) + 4. Lifelines `│` down. One message per row pair: arrow from source
to target lifeline with label above; `return` drawn dashed `┄┄▶`; `async` with `▷`.
Self-messages draw a small loop right of the lifeline. Tags print at the right edge
of the message row, after the rightmost lifeline.

### 4.3 `state`
Graph layout (§4.1) with rounded boxes for states, `●` marker before the initial
state, double border `╔╗╚╝` for terminal states, transitions labelled
`event [guard]` with tags dim after the label.

### 4.4 `er`
Entity boxes listing `name : type` fields (`PK`/`FK` prefix), laid out with the graph
algorithm over relations; relation lines labelled with cardinality (`1──n`) and the
relation label.

### 4.5 `wireframe`
Lines (max 74 chars, so the framed width is ≤ 78) are drawn verbatim inside a frame with the screen name in the top border.
Annotations attach to the right of their line as `◀ label  [tags]` in a gutter; if
the gutter does not fit, annotations move below the frame as a numbered list and
the line gets a superscript-style marker `①②③…`. Wireframe lines are drawn in the
app in `font_mono` inside a device-like frame, with widgets parsed into styled spans
(buttons as outlined pills, inputs as underlined fields, checkboxes, selects, table
columns) using the vocabulary from `CONVENTIONS`/`diagrams/conventions.md`:
`[ Button ]`, `[____]`, `[x]`, `( )`/`(o)`, `[ Select ▼]`, `|col|col|`, `{value}`,
`!! error`, `~~ empty ~~`.

## 5. Required diagrams per layer (semantic check on `diagram_set`)

| Layer | Required |
| --- | --- |
| vision | `context` (graph: actors, the system, external systems) |
| architecture | `containers` (graph), `deployment` (graph); one `sequence` per critical flow named in vision goals (≥1) |
| contracts | `er` (one, or one per bounded area); one `state` per entity with a lifecycle; one `sequence` per cross-module call path |
| backlog | `epics` (graph of epics and dependencies), `screen-flow` (graph) if the project type has UI (`web-app`, `desktop-app`, `mixed`) |
| story refine | one `wireframe` per screen in `screens`, named `story-NNN-<screen>` |

## 6. Overflow handling (G7)

G7 applies to the text rendering (`[diagrams].file_width`, default 78). The app
drawing has no width limit (it pans and zooms) but always uses the same `Form` the
text file used, so they stay identical in structure. If the text width exceeds the
target width:
1. Swap direction (LR → TB).
2. Compact: tags collapse to a count badge `+2` in the box (full tags listed in
   legend by element).
3. List form: render as an indented outline (`node → node : label  [tags]`) with a
   note "shown as list: too wide to draw". Passes G7 with a warning.

## 7. Legend

Below every rendered diagram:

```
Legend
  R-VIS-001  Clinicians upload documents for approval
  R-VIS-004  The system notifies reviewers by email
  ?Q-VIS-009 Do external auditors need read access?        ◀ open
```

Text comes from requirements/assumptions/questions stores (truncated to width).

## 8. Example (contracts layer, `state` kind, text rendering)

```
Document lifecycle
                      submit                         approve
 ● ╭─────────╮  R-CON-005  ╭───────────╮  R-CON-007  ╔══════════╗
   │  Draft  │───────────▶ │ In Review │───────────▶ ║ Approved ║
   │R-CON-003│             │ R-CON-004 │             ║R-CON-006 ║
   ╰─────────╯ ◀────────── ╰───────────╯             ╚══════════╝
                  reject
                  R-CON-008 ?Q-CON-002
```

## 9. Element identity and corrections

- Element ids are the IR `id` fields, namespaced: `group:<id>`, `node:<id>`,
  `edge:<id>`, `part:<id>` (participant), `msg:<id>`, `state:<id>`, `tr:<id>`,
  `entity:<id>`, `field:<entity>.<name>`, `rel:<id>`, `ann:<id>`.
- The previous IR version is passed to the playback drafter on redraw with the
  user's notes per element, and the prompt requires reusing ids for unchanged
  elements. qboot diffs versions by id and shows added / removed / changed elements
  in the app (`good` outline / `critical` dashed and faded / `warning` outline).
- Each redraw increments `version` in the IR file envelope:

```json
{ "qboot_diagram": 1, "layer": "contracts", "version": 3,
  "generated_by_call": "01JB…", "diagram": { …IR… } }
```
