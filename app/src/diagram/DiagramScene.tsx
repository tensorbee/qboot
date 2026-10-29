// Draws a diagram scene (spec/07 §2) as SVG: square nodes, orthogonal edges
// with arrowheads, proportional labels, tag chips, `?Q` elements in the warning
// colour, the selected element in the accent colour, hit-testing per element.
// One grid column is 8 px and one row 18 px, scaled by `zoom`.

import { memo, useId } from "react";

import type { Change, Item, Layout, Shape, Tag, WidgetKind } from "../ipc/bindings.gen";

export const CELL_W = 8;
export const CELL_H = 18;

const px = (col: number) => col * CELL_W;
const py = (row: number) => row * CELL_H;
/** Centre of a cell: where lines run. */
const cx = (col: number) => col * CELL_W + CELL_W / 2;
const cy = (row: number) => row * CELL_H + CELL_H / 2;

const hasOpen = (tags: Tag[]) => tags.some((t) => t.open);

/** Elements whose own tags include an open question (`?Q`, `?tmp`). */
function openElements(items: Item[]): Set<string> {
  const out = new Set<string>();
  for (const i of items) {
    if (i.type === "box" && hasOpen(i.tags)) out.add(i.element);
    if (i.type === "text" && i.element && i.class.class === "tag_open") out.add(i.element);
  }
  return out;
}

interface Props {
  scene: Layout;
  selected?: string | null;
  onSelect?: (element: string) => void;
  hovered?: string | null;
  onHover?: (element: string | null) => void;
  /** Diff view: each changed element's change (spec/09 §5.7). */
  changes?: Record<string, Change>;
  zoom?: number;
  /** Accessible name of the drawing. */
  label?: string;
}

function BoxShape({ item, tone }: { item: Extract<Item, { type: "box" }>; tone: string }) {
  const { rect, shape } = item;
  // Lines run through cell centres; the box border sits on its edge cells.
  const x = cx(rect.x);
  const y = cy(rect.y);
  const w = px(rect.w - 1);
  const h = py(rect.h - 1);
  const frame = <rect x={x} y={y} width={w} height={h} className={`dg-box ${tone}`} />;
  switch (shape as Shape) {
    case "actor":
      return null;
    case "store":
      return (
        <>
          {frame}
          <line x1={x} y1={y + 4} x2={x + w} y2={y + 4} className={`dg-line ${tone}`} />
        </>
      );
    case "queue":
      return (
        <>
          {frame}
          <line x1={x} y1={y + h - 4} x2={x + w} y2={y + h - 4} className={`dg-line ${tone}`} />
        </>
      );
    case "external":
      return <rect x={x} y={y} width={w} height={h} className={`dg-box dg-dashed ${tone}`} />;
    case "double":
      return (
        <>
          {frame}
          <rect x={x + 3} y={y + 3} width={w - 6} height={h - 6} className={`dg-box ${tone}`} />
        </>
      );
    case "entity":
      return (
        <>
          {frame}
          <line
            x1={x}
            y1={cy(rect.y + 2)}
            x2={x + w}
            y2={cy(rect.y + 2)}
            className={`dg-line ${tone}`}
          />
        </>
      );
    case "frame":
      return <rect x={x} y={y} width={w} height={h} className={`dg-box dg-frame ${tone}`} />;
    default:
      return frame;
  }
}

function TagChips({
  tags,
  x,
  y,
  max,
  anchor = "middle",
}: {
  tags: Tag[];
  x: number;
  y: number;
  max: number;
  anchor?: "middle" | "start";
}) {
  // Tags wrap like the text rendering: comma-separated rows of at most `max` cells.
  const rows: Tag[][] = [];
  let width = 0;
  for (const t of tags) {
    const row = rows[rows.length - 1];
    if (row && width + 2 + t.text.length <= max) {
      row.push(t);
      width += 2 + t.text.length;
    } else {
      rows.push([t]);
      width = t.text.length;
    }
  }
  return (
    <>
      {rows.map((row, r) => (
        <text
          key={r}
          x={x}
          y={cy(y + r)}
          className="dg-tags"
          textAnchor={anchor}
          dominantBaseline={anchor === "start" ? "middle" : undefined}
        >
          {row.map((t, i) => (
            <tspan key={t.text} className={t.open ? "dg-tag-open" : "dg-tag"}>
              {i > 0 ? ", " : ""}
              {t.text}
            </tspan>
          ))}
        </text>
      ))}
    </>
  );
}

const WIDGET_CLASS: Record<WidgetKind, string> = {
  button: "dg-w-button",
  input: "dg-w-input",
  checkbox: "dg-w-check",
  radio: "dg-w-check",
  radio_on: "dg-w-check",
  select: "dg-w-select",
  table: "dg-w-table",
  value: "dg-w-value",
  error: "dg-w-error",
  empty: "dg-w-empty",
};

function ItemView({ item, form, tone }: { item: Item; form: Layout["form"]; tone: string }) {
  switch (item.type) {
    case "group": {
      const { rect } = item;
      return (
        <g>
          <rect
            x={cx(rect.x)}
            y={cy(rect.y)}
            width={px(rect.w - 1)}
            height={py(rect.h - 1)}
            className={`dg-group ${tone}`}
          />
          <text
            x={px(rect.x + 2)}
            y={cy(rect.y)}
            className="dg-group-label"
            dominantBaseline="middle"
          >
            {item.label}
          </text>
        </g>
      );
    }
    case "box": {
      const { rect } = item;
      if (item.shape === "actor")
        return (
          <g>
            <circle cx={cx(rect.x)} cy={cy(rect.y + 1)} r={5} className={`dg-actor ${tone}`} />
            <text
              x={px(rect.x + 2)}
              y={cy(rect.y + 1)}
              className="dg-title"
              dominantBaseline="middle"
            >
              {item.title}
            </text>
            {item.tags.length > 0 &&
              (form === "full" ? (
                // Wrapped from column 2 like the text rendering (graph.rs `node_size`).
                <TagChips
                  tags={item.tags}
                  x={px(rect.x + 2)}
                  y={rect.y + 2}
                  max={rect.w - 2}
                  anchor="start"
                />
              ) : (
                <text
                  x={px(rect.x + 2)}
                  y={cy(rect.y + 2)}
                  className="dg-tags"
                  dominantBaseline="middle"
                >
                  {`+${item.tags.length}`}
                </text>
              ))}
          </g>
        );
      const mid = cx(rect.x) + px(rect.w - 1) / 2;
      return (
        <g>
          <BoxShape item={item} tone={tone} />
          {item.shape === "frame" ? (
            <text
              x={px(rect.x + 2)}
              y={cy(rect.y)}
              className="dg-frame-title"
              dominantBaseline="middle"
            >
              {item.title}
            </text>
          ) : (
            <text
              x={mid}
              y={cy(rect.y + 1)}
              className="dg-title"
              textAnchor="middle"
              dominantBaseline="middle"
            >
              {item.title}
            </text>
          )}
          {item.shape !== "frame" &&
            item.shape !== "entity" &&
            item.tags.length > 0 &&
            (form === "full" ? (
              <TagChips tags={item.tags} x={mid} y={rect.y + 2} max={Math.max(1, rect.w - 4)} />
            ) : (
              <text
                x={mid}
                y={cy(rect.y + 2)}
                className="dg-tags"
                textAnchor="middle"
                dominantBaseline="middle"
              >
                <tspan className={hasOpen(item.tags) ? "dg-tag-open" : "dg-tag"}>
                  +{item.tags.length}
                </tspan>
              </text>
            ))}
        </g>
      );
    }
    case "edge": {
      const points = item.path.map((p) => `${cx(p.x)},${cy(p.y)}`).join(" ");
      const marker = item.head === "none" ? undefined : `url(#dg-head-${item.head})`;
      return (
        <g>
          <polyline
            points={points}
            className={`dg-edge ${tone}${item.dashed ? " dg-dashed" : ""}`}
            markerEnd={marker}
          />
          {item.label && (
            <text
              x={px(item.label.at.x)}
              y={cy(item.label.at.y)}
              className="dg-label"
              dominantBaseline="middle"
            >
              {item.label.text}
            </text>
          )}
        </g>
      );
    }
    case "lifeline":
      return (
        <line
          x1={cx(item.x)}
          y1={cy(item.y0)}
          x2={cx(item.x)}
          y2={cy(item.y1)}
          className={`dg-lifeline ${tone}`}
        />
      );
    case "text": {
      const c = item.class;
      const cls =
        c.class === "widget"
          ? `dg-mono ${WIDGET_CLASS[c.widget]}`
          : c.class === "tag"
            ? "dg-tags dg-tag"
            : c.class === "tag_open"
              ? "dg-tags dg-tag-open"
              : c.class === "text_dim"
                ? "dg-mono dg-dim"
                : "dg-mono";
      // Controls drop their bracket punctuation: the outline or underline replaces it.
      const shown =
        c.class !== "widget"
          ? item.text
          : c.widget === "input"
            ? ""
            : c.widget === "button" || c.widget === "select"
              ? item.text.replace(/^\[/, " ").replace(/\]$/, " ")
              : item.text;
      const text = (
        <text
          x={px(item.at.x)}
          y={cy(item.at.y)}
          className={cls}
          dominantBaseline="middle"
          xmlSpace="preserve"
        >
          {shown}
        </text>
      );
      if (c.class !== "widget") return text;
      // Controls (spec/07 §4.5): buttons and selects outlined, inputs underlined.
      const x = px(item.at.x);
      const w = px([...item.text].length);
      const top = py(item.at.y) + 2;
      const h = CELL_H - 4;
      const frame =
        c.widget === "button" || c.widget === "select" ? (
          <rect x={x - 2} y={top} width={w + 4} height={h} className="dg-w-frame" />
        ) : c.widget === "input" ? (
          <line x1={x + 4} y1={top + h} x2={x + w - 4} y2={top + h} className="dg-w-line" />
        ) : null;
      return (
        <>
          {frame}
          {text}
        </>
      );
    }
  }
}

/** The SVG drawing of a scene. Memoised: scenes are immutable values. */
export const DiagramScene = memo(function DiagramScene({
  scene,
  selected = null,
  onSelect,
  hovered = null,
  onHover,
  changes,
  zoom = 1,
  label,
}: Props) {
  const id = useId().replace(/:/g, "");
  const open = openElements(scene.items);
  const w = px(scene.width + 1);
  const h = py(scene.height + 1);
  return (
    <svg
      className="dg"
      role="img"
      aria-label={label ?? scene.title}
      width={w * zoom}
      height={h * zoom}
      viewBox={`0 0 ${w} ${h}`}
      data-diagram={id}
    >
      <defs>
        <marker
          id="dg-head-solid"
          viewBox="0 0 10 10"
          refX="9"
          refY="5"
          markerWidth="7"
          markerHeight="7"
          orient="auto-start-reverse"
        >
          <path d="M0,0 L10,5 L0,10 Z" className="dg-head" />
        </marker>
        <marker
          id="dg-head-open"
          viewBox="0 0 10 10"
          refX="9"
          refY="5"
          markerWidth="7"
          markerHeight="7"
          orient="auto-start-reverse"
        >
          <path d="M0,0 L10,5 L0,10 Z" className="dg-head-open" />
        </marker>
      </defs>
      {scene.items.map((item, i) => {
        const element = item.type === "text" ? item.element : item.element;
        const change = element ? changes?.[element] : undefined;
        const tone = [
          element && element === selected ? "dg-selected" : "",
          element && element === hovered && element !== selected ? "dg-hover" : "",
          element && open.has(element) ? "dg-open" : "",
          change ? `dg-${change}` : "",
        ]
          .filter(Boolean)
          .join(" ");
        return (
          <g
            key={i}
            data-element={element ?? undefined}
            className={
              [onSelect && element ? "dg-hit" : "", change === "removed" ? "dg-removed-group" : ""]
                .filter(Boolean)
                .join(" ") || undefined
            }
            onClick={onSelect && element ? () => onSelect(element) : undefined}
            onPointerEnter={onHover && element ? () => onHover(element) : undefined}
            onPointerLeave={onHover && element ? () => onHover(null) : undefined}
          >
            <ItemView item={item} form={scene.form} tone={tone} />
          </g>
        );
      })}
    </svg>
  );
});
