// Document review (spec/09 §5.8): the layer's documents rendered with trace
// chips, gutter marks (untraced, review findings, changed since the last draft),
// the review panel in the inspector, and the way to approval.

import { FileCode } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";

import { Glyph, Kbd, StatusIcon, TitleMeta } from "../components/primitives";
import { SEVERITY_TONE } from "../components/ReviewPanel";
import { Tooltip } from "../components/Tooltip";
import type { DocBlock, DocumentView, GutterMark, Layer, ProjectView } from "../ipc/bindings.gen";
import { errorMessage, ipc } from "../ipc/client";
import { openInEditor } from "../lib/commands";
import { askFinding, draft, redraft } from "../lib/drafting";
import { modelBlocked } from "../lib/interview";
import { isTyping, keyName } from "../lib/keys";
import { reopen } from "../lib/playback";
import { LAYER_NAMES } from "../layout/project";
import { useUi } from "../store/ui";
import { Block } from "./FileViewer";
import { EscalationCard } from "./Interview";
import { ActionButton } from "./Playback";

function blockLine(b: DocBlock): number {
  return "line" in b ? b.line : 0;
}

/** Trace IDs in reading order, for `T`. */
function chipOrder(blocks: DocBlock[]): string[] {
  const out: string[] = [];
  for (const b of blocks)
    if ("inlines" in b)
      for (const i of b.inlines) if (i.type === "trace") for (const id of i.ids) out.push(id);
  return out;
}

function Gutter({ marks, onFinding }: { marks: GutterMark[]; onFinding: (i: number) => void }) {
  return (
    <span className="dr-gutter">
      {marks.map((m, k) => {
        if (m.kind === "changed")
          return (
            <Tooltip key={k} content="Changed since the last draft">
              <span className="dr-change" role="img" aria-label="changed since the last draft" />
            </Tooltip>
          );
        if (m.kind === "untraced")
          return (
            <Tooltip key={k} content={`G5: ${m.message}`}>
              <span className="dr-mark">
                <Glyph shape="cross" tone="critical" size={11} label="untraced statement" />
              </span>
            </Tooltip>
          );
        const finding = m.finding;
        return (
          <Tooltip key={k} content={`${m.severity} finding: ${m.message}`}>
            <button
              className="dr-mark dr-mark-button"
              aria-label={`${m.severity} review finding: ${m.message}`}
              onClick={() => finding !== null && onFinding(finding)}
            >
              <Glyph
                shape="diamond"
                tone={m.severity ? SEVERITY_TONE[m.severity] : "warning"}
                size={11}
                label=""
              />
            </button>
          </Tooltip>
        );
      })}
    </span>
  );
}

export function Document({
  view,
  layer,
  readOnly,
}: {
  view: ProjectView;
  layer: Layer;
  readOnly: boolean;
}) {
  const dv = view.project.drafting?.layer === layer ? view.project.drafting : null;
  const state = view.project.layers.find((l) => l.layer === layer)?.state;
  const choice = useUi((s) => s.docChoice);
  const finding = useUi((s) => s.docFinding);
  const tag = useUi((s) => s.docTag);
  const busy = useUi((s) => s.busy);
  const paths = dv?.documents.map((d) => d.path) ?? [];
  const path = choice && paths.includes(choice) ? choice : (paths[0] ?? null);
  const revision = useUi((s) => (path ? (s.fileRevisions[path] ?? 0) : 0));
  const [doc, setDoc] = useState<DocumentView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const body = useRef<HTMLDivElement>(null);
  const version = view.project.version;

  useEffect(() => {
    if (!path) return;
    let live = true;
    ipc
      .document(path)
      .then((d) => {
        if (!live) return;
        setDoc(d);
        setError(null);
        useUi.getState().setDocView(d);
      })
      .catch((e) => live && setError(errorMessage(e)));
    return () => {
      live = false;
    };
  }, [path, version, revision]);

  const chips = useMemo(() => (doc ? chipOrder(doc.blocks) : []), [doc]);
  const marksByLine = useMemo(() => {
    const m = new Map<number, GutterMark[]>();
    for (const mark of doc?.marks ?? []) m.set(mark.line, [...(m.get(mark.line) ?? []), mark]);
    return m;
  }, [doc]);
  const findings = doc?.review?.findings ?? [];
  const verified = findings
    .map((f, i) => ({ f, i }))
    .filter(({ f }) => f.verdict.verdict === "verified");
  const findingLine = finding !== null ? (doc?.findingLines[finding] ?? null) : null;
  const escalation = view.project.escalations.find(
    (e) => e.scope === layer && e.kind === "spec_draft",
  );
  const ui = useUi.getState;
  const blocked = readOnly ? "This project is open read-only" : modelBlocked();
  const inReview = state === "review";

  const jump = (line: number | null) => {
    if (line === null) return;
    body.current
      ?.querySelector<HTMLElement>(`[data-line="${line}"]`)
      ?.scrollIntoView({ block: "center", behavior: "instant" as ScrollBehavior });
  };

  // Screen bindings (spec/09 §5.8).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const s = ui();
      if (s.overlay || s.focus !== "main" || isTyping(e.target) || e.defaultPrevented) return;
      const k = keyName(e);
      const at = verified.findIndex(({ i }) => i === finding);
      if (k === "t" && chips.length) {
        const next = chips[(chips.indexOf(tag ?? "") + 1) % chips.length] ?? null;
        s.setDocTag(next);
      } else if ((k === "ArrowDown" || k === "j") && verified.length) {
        s.setDocFinding(verified[(at + 1) % verified.length]?.i ?? null);
      } else if ((k === "ArrowUp" || k === "k") && verified.length) {
        s.setDocFinding(verified[(at - 1 + verified.length) % verified.length]?.i ?? null);
      } else if (k === "Enter" && finding !== null) jump(findingLine);
      else if (k === "f" && finding !== null && blocked === null && inReview)
        void redraft(layer, null, finding);
      else if (k === "q" && finding !== null && !readOnly && blocked === null)
        void askFinding(layer, finding, dv?.review ?? null);
      else if ((k === "[" || k === "]") && paths.length > 1) {
        const i = path ? paths.indexOf(path) : 0;
        const next = paths[(i + (k === "]" ? 1 : -1) + paths.length) % paths.length];
        if (next) s.setDocChoice(next);
      } else if (k === "Escape" && (finding !== null || tag)) {
        s.setDocFinding(null);
        s.setDocTag(null);
      } else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  if (!dv) return null;
  const title = `${LAYER_NAMES[layer]} · ${inReview ? "Review" : "Drafting"}`;
  const info = dv.documents.find((d) => d.path === path);
  const g5 = dv.gates.find((g) => g.gate === "G5");
  const g6 = dv.gates.find((g) => g.gate === "G6");
  const running = busy === "draft";

  if (paths.length === 0)
    return (
      <div className="document">
        <div className="pane-title">
          <h1>{title}</h1>
        </div>
        {escalation ? (
          <div className="dr-footer">
            <EscalationCard e={escalation} />
          </div>
        ) : (
          <div className="empty-state">
            <p>
              The diagrams are settled. The spec writer now writes the {LAYER_NAMES[layer]} document
              from them, and every statement must trace to a requirement or assumption. Four blind
              review passes check it before you see it.
            </p>
            <ActionButton
              blocked={running ? "Writing…" : blocked}
              primary
              onClick={() => void draft(layer)}
            >
              {running ? "Writing and reviewing…" : `Draft the ${LAYER_NAMES[layer]} documents`}
            </ActionButton>
          </div>
        )}
      </div>
    );

  return (
    <div className="document">
      <div className="pane-title">
        <h1>{title}</h1>
        {paths.length > 1 && (
          <div className="pb-picker" role="tablist" aria-label="Documents">
            {dv.documents.map((d) => (
              <button
                key={d.path}
                role="tab"
                aria-selected={d.path === path}
                className={`pb-tab${d.path === path ? " pb-tab-on" : ""}`}
                onClick={() => ui().setDocChoice(d.path)}
              >
                {d.path.split("/").pop()}
              </button>
            ))}
          </div>
        )}
        <TitleMeta
          cells={[path ?? "", info ? `v${info.version}` : "", g5?.passed ? g5.summary : ""]}
        />
      </div>
      {dv.openQuestions.length > 0 && (
        <section className="banner banner-warning" aria-label="Open questions">
          <StatusIcon status="open" size={14} label="" />
          <div className="banner-text">
            <strong>
              {dv.openQuestions.length} open question{dv.openQuestions.length === 1 ? "" : "s"} on{" "}
              {LAYER_NAMES[layer]}.
            </strong>{" "}
            Approval needs every question answered (G4). Reopen the interview to answer them.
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
          blocked={running ? "Writing…" : (blocked ?? (inReview ? null : "Not in review"))}
          onClick={() => {
            ui().setRedraftTarget(layer);
            ui().setFocus("composer");
          }}
        >
          {running ? "Redrafting…" : "Redraft with a note"}
        </ActionButton>
        {path && (
          <button
            className="button button-ghost"
            onClick={() => openInEditor(path, findingLine ?? undefined)}
          >
            <FileCode size={14} aria-hidden /> Open in editor <Kbd shortcut="mod+E" />
          </button>
        )}
        <span className="pb-hints faint small" aria-hidden>
          <Kbd shortcut="T" /> trace <Kbd shortcut="↓" /> finding <Kbd shortcut="Enter" /> jump{" "}
          <Kbd shortcut="F" /> repair <Kbd shortcut="Q" /> ask
        </span>
      </div>
      <div
        className="dr-body"
        ref={body}
        role="region"
        tabIndex={0}
        aria-label={`Contents of ${path ?? "the document"}`}
      >
        {error && (
          <p className="pb-error" role="alert">
            <StatusIcon status="failed" size={12} label="" /> {error}
          </p>
        )}
        {doc && (
          <article className="doc dr-doc">
            {doc.blocks.map((b, i) => {
              const line = blockLine(b);
              const marks = marksByLine.get(line) ?? [];
              const on = findingLine !== null && line === findingLine;
              return (
                <div
                  key={i}
                  className={`dr-row${on ? " dr-row-on" : ""}${marks.some((m) => m.kind === "untraced") ? " dr-row-untraced" : ""}`}
                  data-line={line}
                >
                  <Gutter marks={marks} onFinding={(f) => ui().setDocFinding(f)} />
                  <div className="dr-block">
                    <Block
                      block={b}
                      chips={{ selected: tag, onSelect: (id) => ui().setDocTag(id) }}
                    />
                  </div>
                </div>
              );
            })}
          </article>
        )}
      </div>
      {escalation ? (
        <div className="dr-footer">
          <EscalationCard e={escalation} />
        </div>
      ) : (
        <footer className="dr-footer dr-footer-bar">
          <span className="small muted" role="status">
            {running
              ? "Repairing and reviewing again…"
              : inReview
                ? [g5, g6]
                    .filter((g) => g)
                    .map((g) => `${g?.gate} ${g?.passed ? "passes" : g?.summary}`)
                    .join(" · ")
                : "The review loop is writing this document."}
          </span>
          {inReview && (
            <ActionButton
              blocked={readOnly ? "This project is open read-only" : running ? "Writing…" : null}
              primary
              shortcut="mod+Enter"
              onClick={() => ui().openApproval(layer)}
            >
              Approve…
            </ActionButton>
          )}
        </footer>
      )}
    </div>
  );
}
