// Playback (spec/09 §5.7): the layer's diagrams drawn from the diagram engine's
// layout, with selection, hover, pan and zoom, notes, `?Q` answering, redraw,
// the diff view and "View as text".

import { useEffect, useMemo, useRef, useState } from "react";

import { Badge, Kbd, StatusIcon, TitleMeta } from "../components/primitives";
import { Tooltip } from "../components/Tooltip";
import { DiagramScene, CELL_H, CELL_W } from "../diagram/DiagramScene";
import type { Change, DiagramView, Layer, ProjectView } from "../ipc/bindings.gen";
import { errorMessage, ipc } from "../ipc/client";
import { isTyping, keyName } from "../lib/keys";
import { modelBlocked } from "../lib/interview";
import { readingOrder } from "../diagram/order";
import { draft } from "../lib/drafting";
import { draw, reopen } from "../lib/playback";
import { LAYER_NAMES } from "../layout/project";
import { useUi } from "../store/ui";

const ZOOM_MIN = 0.4;
const ZOOM_MAX = 3;

export function ActionButton({
  blocked,
  primary,
  shortcut,
  onClick,
  pressed,
  children,
}: {
  blocked: string | null;
  primary?: boolean;
  shortcut?: string;
  onClick: () => void;
  pressed?: boolean;
  children: React.ReactNode;
}) {
  const button = (
    <button
      className={`button${primary ? " button-primary" : " button-ghost"}`}
      aria-disabled={blocked !== null}
      aria-pressed={pressed}
      onClick={() => blocked === null && onClick()}
    >
      {children}
      {shortcut && <Kbd shortcut={shortcut} />}
    </button>
  );
  return blocked ? <Tooltip content={blocked}>{button}</Tooltip> : button;
}

/** The diagram drawing with pan (drag, scroll) and zoom (⌘ + scroll, pinch). */
function Canvas({
  view,
  diff,
  selected,
  onSelect,
}: {
  view: DiagramView;
  diff: boolean;
  selected: string | null;
  onSelect: (element: string | null) => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState({ x: 24, y: 24 });
  const [hovered, setHovered] = useState<string | null>(null);
  const drag = useRef<{ x: number; y: number; px: number; py: number; moved: boolean } | null>(
    null,
  );
  const scene = diff && view.diffScene ? view.diffScene : view.scene;
  const changes = useMemo(() => {
    if (!diff) return undefined;
    const out: Record<string, Change> = {};
    for (const c of view.changes) out[c.element] = c.change;
    return out;
  }, [diff, view.changes]);

  const fit = () => {
    const el = box.current;
    if (!el) return;
    const w = (scene.width + 1) * CELL_W;
    const h = (scene.height + 1) * CELL_H;
    const z = Math.max(
      ZOOM_MIN,
      Math.min(1.5, (el.clientWidth - 48) / w, (el.clientHeight - 48) / h),
    );
    setZoom(z);
    setPan({ x: 24, y: 24 });
  };
  // Each diagram opens fitted to the view, and stays fitted while the pane
  // resizes until the user zooms or pans.
  const touched = useRef(false);
  useEffect(() => {
    touched.current = false;
    fit();
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => {
      if (!touched.current) fit();
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, [view.name, view.version]); // eslint-disable-line react-hooks/exhaustive-deps

  // Screen bindings: ⌘0 fit, ⌘1 100% (spec/09 §5.7).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (useUi.getState().focus !== "main" || isTyping(e.target)) return;
      const k = keyName(e);
      if (k === "mod+0") fit();
      else if (k === "mod+1") {
        touched.current = true;
        setZoom(1);
      } else return;
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  });

  const onWheel = (e: React.WheelEvent) => {
    touched.current = true;
    if (e.ctrlKey || e.metaKey) {
      // Pinch and ⌘ + scroll zoom around the pointer.
      const rect = e.currentTarget.getBoundingClientRect();
      const mx = e.clientX - rect.left;
      const my = e.clientY - rect.top;
      const next = Math.max(ZOOM_MIN, Math.min(ZOOM_MAX, zoom * Math.exp(-e.deltaY / 300)));
      setPan({ x: mx - ((mx - pan.x) * next) / zoom, y: my - ((my - pan.y) * next) / zoom });
      setZoom(next);
    } else {
      setPan({ x: pan.x - e.deltaX, y: pan.y - e.deltaY });
    }
  };

  return (
    <div
      ref={box}
      className="pb-canvas"
      onWheel={onWheel}
      onPointerDown={(e) => {
        drag.current = { x: e.clientX, y: e.clientY, px: pan.x, py: pan.y, moved: false };
      }}
      onPointerMove={(e) => {
        const d = drag.current;
        if (!d || e.buttons !== 1) return;
        const dx = e.clientX - d.x;
        const dy = e.clientY - d.y;
        if (Math.abs(dx) + Math.abs(dy) > 3) {
          d.moved = true;
          touched.current = true;
        }
        if (d.moved) setPan({ x: d.px + dx, y: d.py + dy });
      }}
      onPointerUp={(e) => {
        // A click on empty canvas clears the selection; a drag never selects.
        const d = drag.current;
        drag.current = null;
        if (d && !d.moved && !(e.target as Element).closest("[data-element]")) onSelect(null);
      }}
    >
      <div
        className="pb-stage"
        style={{ transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})` }}
      >
        <DiagramScene
          scene={scene}
          selected={selected}
          onSelect={(el) => !drag.current?.moved && onSelect(el)}
          hovered={hovered}
          onHover={setHovered}
          changes={changes}
          label={`${scene.title}${diff ? " (changes)" : ""}`}
        />
      </div>
      <div className="pb-zoom mono small faint" aria-hidden>
        {Math.round(zoom * 100)}%
      </div>
    </div>
  );
}

const CHANGE_MARK: Record<Change, [string, string]> = {
  added: ["+", "tone-good"],
  removed: ["−", "tone-critical"],
  changed: ["~", "tone-warning"],
};

export function Playback({
  view,
  layer,
  readOnly,
}: {
  view: ProjectView;
  layer: Layer;
  readOnly: boolean;
}) {
  const pb = view.project.playback?.layer === layer ? view.project.playback : null;
  const choice = useUi((s) => s.diagramChoice);
  const selected = useUi((s) => s.diagramSelected);
  const diff = useUi((s) => s.diffView);
  const text = useUi((s) => s.textView);
  const busy = useUi((s) => s.busy);
  const [diagram, setDiagram] = useState<DiagramView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const names = pb?.diagrams.map((d) => d.name) ?? [];
  const name = choice && names.includes(choice) ? choice : (names[0] ?? null);
  const info = pb?.diagrams.find((d) => d.name === name);
  const version = view.project.version;

  useEffect(() => {
    if (!name) return;
    let live = true;
    ipc
      .diagram(layer, name)
      .then((d) => {
        if (!live) return;
        setDiagram(d);
        setError(null);
        useUi.getState().setDiagramView(d);
      })
      .catch((e) => live && setError(errorMessage(e)));
    return () => {
      live = false;
    };
  }, [layer, name, version, info?.version]);

  const order = useMemo(() => (diagram ? readingOrder(diagram.scene) : []), [diagram]);
  const ui = useUi.getState;
  const blocked = readOnly ? "This project is open read-only" : modelBlocked();
  const openQuestions = pb?.openQuestions ?? [];
  // "Draft documents" when G4, G7 and G13a pass and the diagram set was reviewed.
  const failing = (pb?.gates ?? []).filter((g) => !g.passed).map((g) => g.gate);
  const reviewed = pb?.review?.status === "accepted" || pb?.review?.status === "overridden";
  const draftBlocked =
    busy === "draft"
      ? "Writing…"
      : (blocked ??
        (failing.length > 0
          ? `${failing.join(", ")} ${failing.length === 1 ? "does" : "do"} not pass yet`
          : reviewed
            ? null
            : "The diagrams have not passed their review"));

  // Screen bindings (spec/09 §5.7).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const s = ui();
      if (s.overlay || s.focus !== "main" || isTyping(e.target) || e.defaultPrevented) return;
      const k = keyName(e);
      const i = selected ? order.indexOf(selected) : -1;
      const pick = (j: number) =>
        s.setDiagramSelected(order[(j + order.length) % order.length] ?? null);
      if (k === "[" || k === "]") {
        const at = name ? names.indexOf(name) : 0;
        const next = names[(at + (k === "]" ? 1 : -1) + names.length) % names.length];
        if (next) s.setDiagramChoice(next);
      } else if ((k === "Tab" || k === "ArrowRight" || k === "ArrowDown") && order.length)
        pick(i + 1);
      else if ((k === "shift+Tab" || k === "ArrowLeft" || k === "ArrowUp") && order.length)
        pick(i < 0 ? order.length - 1 : i - 1);
      else if (k === "Escape" && selected) s.setDiagramSelected(null);
      else if (k === "v" && diagram?.previousVersion) s.toggleDiffView();
      else if (k === "r" && blocked === null) void draw(layer, true);
      else if (k === "m" && selected && name && !readOnly) {
        s.setNoteTarget({ diagram: name, element: selected });
        s.setFocus("composer");
      } else if (k === "a" && selected && !readOnly) {
        const q = diagram?.elements
          .find((x) => x.element === selected)
          ?.tags.find((t) => t.startsWith("?Q-"));
        if (!q) return;
        s.setAnswerTarget(q.slice(1), layer);
        s.setFocus("composer");
      } else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  if (!pb) return null;
  const title = `${LAYER_NAMES[layer]} · Playback`;

  if (names.length === 0)
    return (
      <div className="playback">
        <div className="pane-title">
          <h1>{title}</h1>
        </div>
        <div className="empty-state">
          <p>
            The interview is closed. Playback draws the {LAYER_NAMES[layer]} design back as diagrams
            so you can spot mistakes before anything is written.
          </p>
          <ActionButton
            blocked={busy === "draw" ? "Drawing…" : blocked}
            primary
            onClick={() => draw(layer, false)}
          >
            {busy === "draw" ? "Drawing the diagrams…" : `Draw the ${LAYER_NAMES[layer]} diagrams`}
          </ActionButton>
        </div>
      </div>
    );

  return (
    <div className="playback">
      <div className="pane-title">
        <h1>{title}</h1>
        <div className="pb-picker" role="tablist" aria-label="Diagrams">
          {pb.diagrams.map((d) => (
            <button
              key={d.name}
              role="tab"
              aria-selected={d.name === name}
              className={`pb-tab${d.name === name ? " pb-tab-on" : ""}`}
              onClick={() => ui().setDiagramChoice(d.name)}
            >
              {d.name}
              {d.openQuestions.length > 0 && (
                <StatusIcon
                  status="open"
                  size={10}
                  label={`${d.openQuestions.length} open questions`}
                />
              )}
            </button>
          ))}
        </div>
        <TitleMeta cells={[info ? `v${info.version}` : "", `${pb.diagrams.length} diagrams`]} />
      </div>
      {openQuestions.length > 0 && (
        <section className="banner banner-warning" aria-label="Open questions">
          <StatusIcon status="open" size={14} label="" />
          <div className="banner-text">
            <strong>
              {openQuestions.length} open question{openQuestions.length === 1 ? "" : "s"} on the{" "}
              {LAYER_NAMES[layer]} diagrams.
            </strong>{" "}
            Select a <span className="tone-warning">?Q</span> element and press <Kbd shortcut="A" />{" "}
            to answer, then reopen the interview to analyse the answers.
          </div>
          {!readOnly && (
            <div className="banner-actions">
              <button className="button" onClick={() => void reopen(layer)}>
                Reopen interview
              </button>
            </div>
          )}
        </section>
      )}
      <div className="pb-toolbar">
        <ActionButton
          blocked={busy === "draw" ? "Drawing…" : blocked}
          shortcut="R"
          onClick={() => draw(layer, true)}
        >
          {busy === "draw" ? "Redrawing…" : "Redraw with notes"}
        </ActionButton>
        <ActionButton
          blocked={diagram?.previousVersion ? null : "No earlier version to compare with"}
          shortcut="V"
          pressed={diff}
          onClick={() => ui().toggleDiffView()}
        >
          Changes
        </ActionButton>
        <ActionButton blocked={null} pressed={text} onClick={() => ui().toggleTextView()}>
          View as text
        </ActionButton>
        <span className="pb-hints faint small" aria-hidden>
          <Kbd shortcut="Tab" /> select <Kbd shortcut="M" /> note <Kbd shortcut="A" /> answer{" "}
          <Kbd shortcut="[" /> <Kbd shortcut="]" /> diagram
        </span>
        <span className="pb-toolbar-end">
          <ActionButton
            blocked={draftBlocked}
            primary
            shortcut="mod+Enter"
            onClick={() => void draft(layer)}
          >
            {layer === "backlog"
              ? "Begin refinement"
              : busy === "draft"
                ? "Drafting documents…"
                : "Draft documents"}
          </ActionButton>
        </span>
      </div>
      <div className="pb-body">
        {error && (
          <p className="pb-error" role="alert">
            <StatusIcon status="failed" size={12} label="" /> {error}
          </p>
        )}
        {diagram &&
          (text ? (
            <pre className="pb-text selectable" aria-label={`${diagram.name}.txt`}>
              {diagram.text}
            </pre>
          ) : (
            <Canvas
              view={diagram}
              diff={diff}
              selected={selected}
              onSelect={(el) => ui().setDiagramSelected(el)}
            />
          ))}
        {diagram && diff && (
          <aside className="pb-changes" aria-label={`Changes since v${diagram.previousVersion}`}>
            <div className="section-label">Changes since v{diagram.previousVersion}</div>
            {diagram.changes.length === 0 ? (
              <p className="muted small">No element changed.</p>
            ) : (
              <ul>
                {diagram.changes.map((c) => (
                  <li key={`${c.element}-${c.change}`}>
                    <span className={`mono ${CHANGE_MARK[c.change][1]}`}>
                      {CHANGE_MARK[c.change][0]}
                    </span>
                    <span className="mono small">{c.element}</span>
                    <span className="muted small">{c.summary}</span>
                  </li>
                ))}
              </ul>
            )}
          </aside>
        )}
      </div>
      {diagram && !text && diagram.scene.legend.some((l) => l.open) && (
        <div className="pb-legend-open small">
          {diagram.scene.legend
            .filter((l) => l.open)
            .map((l) => (
              <span key={l.tag}>
                <Badge tone="warning">{l.tag}</Badge> {l.text}
              </span>
            ))}
        </div>
      )}
    </div>
  );
}
