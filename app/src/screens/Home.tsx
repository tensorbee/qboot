import { useState } from "react";

import type { ActivityKind, LayerSnapshot, ProjectView } from "../ipc/bindings.gen";
import { Badge, Card, CoverageBar, StatusIcon, type Status } from "../components/primitives";
import { recheck } from "../lib/commands";
import { useUi } from "../store/ui";
import { shortTime } from "../lib/format";
import { LAYER_NAMES, LAYERS, layerDetail, layerOf, layerStatus } from "../layout/project";

const TOP_QUESTIONS = 5;
const ACTIVITY_ROWS = 8;

const ACTIVITY_STATUS: Record<ActivityKind, Status> = {
  gate_passed: "approved",
  approved: "approved",
  gate_failed: "failed",
  external_edit: "stale",
  round_completed: "progress",
};

/** Development test hook: `?test=render-error` exercises the error boundary. */
function maybeThrow() {
  if (
    import.meta.env.MODE !== "production" &&
    new URLSearchParams(location.search).get("test") === "render-error"
  ) {
    throw new Error("injected render error (test hook)");
  }
}

function NextStep({ view, demo }: { view: ProjectView; demo: boolean }) {
  const step = view.nextStep;
  return (
    <section className="next-step span-2" aria-label="Next step">
      <div className="next-step-label">Next step</div>
      <p className="next-step-text">{step ? step.text : "All layers approved"}</p>
      {!step && (
        <button
          className="button button-primary"
          onClick={() => useUi.getState().select("sprint0")}
        >
          Open Sprint 0
        </button>
      )}
      {demo && <p className="next-step-note">Read-only demo project. Actions are disabled.</p>}
    </section>
  );
}

function Layers({ view }: { view: ProjectView }) {
  const approved = view.project.layers.filter((l) => l.state === "approved").length;
  return (
    <Card
      title="Layers"
      badge={<span className="faint small tabular">{approved} of 4 approved</span>}
    >
      <table className="layers-table">
        <tbody>
          {LAYERS.map((layer) => {
            const snap = layerOf(view, layer);
            const cov = snap?.coverage ?? { confirmed: 0, assumed: 0, unknown: 0 };
            return (
              <tr key={layer}>
                <td className="layers-name">
                  <StatusIcon status={layerStatus(view, layer)} size={14} />
                  {LAYER_NAMES[layer]}
                </td>
                <td>
                  <CoverageBar {...cov} />
                </td>
                <td className="muted layers-detail">{layerDetail(view, layer, true)}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </Card>
  );
}

function OpenQuestions({ view }: { view: ProjectView }) {
  const qs = view.project.openQuestions;
  const byLayer = LAYERS.map((l) => [l, qs.filter((q) => q.layer === l).length] as const).filter(
    ([, n]) => n > 0,
  );
  return (
    <Card
      title="Open questions"
      badge={qs.length > 0 ? <Badge tone="warning">◆ {qs.length} open</Badge> : undefined}
    >
      {qs.length === 0 ? (
        <p className="muted">No open questions.</p>
      ) : (
        <>
          <p className="faint small">
            {byLayer.map(([l, n]) => `${LAYER_NAMES[l]} ${n}`).join(" · ")}
          </p>
          <ul className="question-list">
            {qs.slice(0, TOP_QUESTIONS).map((q) => (
              <li key={q.id}>
                <span className="chip chip-open mono">?{q.id}</span>
                <span className="truncate">{q.text}</span>
              </li>
            ))}
          </ul>
        </>
      )}
    </Card>
  );
}

function Activity({ view }: { view: ProjectView }) {
  const rows = view.project.activity.slice(0, ACTIVITY_ROWS);
  return (
    <Card title="Recent activity" className="span-2">
      {rows.length === 0 ? (
        <p className="muted">No activity yet.</p>
      ) : (
        <ul className="activity-list">
          {rows.map((e) => (
            <li key={`${e.at}-${e.text}`}>
              <span className="mono faint small tabular">{shortTime(e.at)}</span>
              <StatusIcon status={ACTIVITY_STATUS[e.kind]} size={14} />
              <span className="truncate">{e.text}</span>
            </li>
          ))}
        </ul>
      )}
    </Card>
  );
}

/** An approved layer whose files changed (G11): back in review. */
function ChangedBanner({ layer }: { layer: LayerSnapshot }) {
  const showFile = useUi((s) => s.showFile);
  return (
    <section
      className="banner banner-warning span-2"
      aria-label={`${LAYER_NAMES[layer.layer]} changed`}
    >
      <StatusIcon status="stale" size={14} label="" />
      <div className="banner-text">
        <strong>{LAYER_NAMES[layer.layer]} changed after approval.</strong> It is back in review and
        needs approval again.
        <span className="banner-files">
          {layer.changed.map((p) => {
            const path = p.split("#")[0] ?? p;
            return (
              <button key={p} className="doc-link mono small" onClick={() => showFile(path)}>
                {path}
              </button>
            );
          })}
        </span>
      </div>
    </section>
  );
}

/** A layer made stale by an upstream change, with its impact list (spec/09 §9). */
function StaleBanner({
  layer,
  upstream,
  readOnly,
}: {
  layer: LayerSnapshot;
  upstream: string[];
  readOnly: boolean;
}) {
  const showFile = useUi((s) => s.showFile);
  const [open, setOpen] = useState(false);
  const n = layer.impact.length;
  const name = LAYER_NAMES[layer.layer];
  return (
    <section className="banner banner-warning span-2" aria-label={`${name} is stale`}>
      <StatusIcon status="stale" size={14} label="" />
      <div className="banner-text">
        <strong>Upstream changed: {upstream.join(", ") || "an earlier layer"}.</strong>{" "}
        {n === 0
          ? `Nothing in ${name} cites the changed items.`
          : `${n} ${n === 1 ? "item" : "items"} in ${name} cite changed items.`}
        {open && n > 0 && (
          <ul className="impact-list" aria-label="Impact list">
            {layer.impact.map((i) => (
              <li key={`${i.path}:${i.line}`}>
                <button className="doc-link mono small" onClick={() => showFile(i.path, i.line)}>
                  {i.path}:{i.line}
                </button>
                <span className="truncate">{i.text}</span>
              </li>
            ))}
          </ul>
        )}
      </div>
      <div className="banner-actions">
        {n > 0 && (
          <button
            className="button button-ghost"
            aria-expanded={open}
            onClick={() => setOpen(!open)}
          >
            {open ? "Hide impact list" : "Show impact list"}
          </button>
        )}
        {!readOnly && (
          <button className="button" onClick={() => recheck(layer.layer)}>
            Mark reviewed
          </button>
        )}
      </div>
    </section>
  );
}

function Problems({ view }: { view: ProjectView }) {
  const showFile = useUi((s) => s.showFile);
  const problems = view.project.problems;
  if (problems.length === 0) return null;
  return (
    <Card
      title="Problems"
      className="span-2 card-problems"
      badge={
        <Badge tone="critical">
          {problems.length} {problems.length === 1 ? "file" : "files"}
        </Badge>
      }
    >
      <ul className="problem-list">
        {problems.map((p) => (
          <li key={p.path}>
            <StatusIcon status="failed" size={14} label="" />
            <button className="doc-link mono small" onClick={() => showFile(p.path, p.line)}>
              {p.path}:{p.line}
            </button>
            <span className="truncate">{p.message}</span>
          </li>
        ))}
      </ul>
    </Card>
  );
}

/** Home dashboard (spec/09 §5.2). The Model card arrives with Doctor (M2). */
export function Home({
  view,
  readOnly,
  demo,
}: {
  view: ProjectView;
  readOnly: boolean;
  demo: boolean;
}) {
  maybeThrow();
  const layers = view.project.layers;
  const changed = layers.filter((l) => l.state === "review" && l.changed.length > 0);
  const upstream = changed.map((l) => LAYER_NAMES[l.layer]);
  return (
    <div className="home-grid">
      {changed.map((l) => (
        <ChangedBanner key={l.layer} layer={l} />
      ))}
      {layers
        .filter((l) => l.state === "stale")
        .map((l) => (
          <StaleBanner key={l.layer} layer={l} upstream={upstream} readOnly={readOnly} />
        ))}
      <Problems view={view} />
      <NextStep view={view} demo={demo} />
      <Layers view={view} />
      <OpenQuestions view={view} />
      <Activity view={view} />
    </div>
  );
}
