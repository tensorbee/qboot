import { useState } from "react";

import type { ReviewPanel as Panel } from "../ipc/bindings.gen";

import type {
  CategoryView,
  InterviewView,
  Layer,
  ProjectView,
  ReviewStatus,
} from "../ipc/bindings.gen";
import {
  CoverageBar,
  Kbd,
  SectionLabel,
  StatusIcon,
  TitleMeta,
  type Status,
} from "../components/primitives";
import { QuestionCardView } from "../components/QuestionCard";
import { ReviewPanel } from "../components/ReviewPanel";
import { askFinding, redraft } from "../lib/drafting";
import { shortTime } from "../lib/format";
import { answer, answerCategory, modelBlocked } from "../lib/interview";
import { ModelPanel } from "../screens/ModelPanel";
import { reopen } from "../lib/playback";
import { useUi } from "../store/ui";
import { LAYER_NAMES, LAYERS, itemName, layerOf, layerStatus, stateLabel } from "./project";

function Row({ k, children, tone }: { k: string; children: React.ReactNode; tone?: string }) {
  return (
    <div className="kv">
      <span className="kv-key">{k}</span>
      <span className={`kv-value${tone ? ` tone-${tone}` : ""}`}>{children}</span>
    </div>
  );
}

/** A review panel whose findings that need a decision can be asked (`Q`):
 * analyses and diagrams keep them here instead of asking automatically. */
function AskablePanel({
  panel,
  artifact,
  layer,
}: {
  panel: Panel | null;
  artifact: string;
  layer: Layer;
}) {
  const [selected, setSelected] = useState<number | null>(null);
  const readOnly = useUi((s) => s.boot?.readOnly ?? true);
  const askingBusy = useUi((s) => s.busy !== null);
  const current = selected !== null && selected < (panel?.findings.length ?? 0) ? selected : null;
  return (
    <ReviewPanel
      panel={panel}
      artifact={artifact}
      selected={current}
      onSelect={(i) => setSelected(i === current ? null : i)}
      actions={
        current !== null &&
        !readOnly && (
          <div className="inspector-actions">
            <button
              className="button"
              disabled={askingBusy}
              onClick={() =>
                void askFinding(layer, current, panel).then((o) => o && setSelected(null))
              }
            >
              Ask me instead
            </button>
          </div>
        )
      }
    />
  );
}

function ProjectDetails({ view }: { view: ProjectView }) {
  const p = view.project;
  const approved = p.layers.filter((l) => l.state === "approved").length;
  const open = p.openQuestions.length;
  return (
    <>
      <SectionLabel>Project</SectionLabel>
      <div className="inspector-title">{p.name}</div>
      <div className="mono faint selectable">{p.root}</div>
      <div className="inspector-group">
        <Row k="Phase">{view.currentLayer ? LAYER_NAMES[view.currentLayer] : "Sprint 0"}</Row>
        <Row k="Approved">
          {approved} of {p.layers.length} layers
        </Row>
        <Row k="Open ?Q" tone={open > 0 ? "warning" : undefined}>
          {open}
        </Row>
      </div>
    </>
  );
}

const UNKNOWN: [Status, string] = ["not-started", "unknown"];
const COVERAGE: Record<string, [Status, string]> = {
  confirmed: ["approved", "confirmed"],
  assumed: ["open", "assumed"],
  unknown: UNKNOWN,
};

export const REVIEW_BADGE: Record<ReviewStatus, [Status, string]> = {
  accepted: ["approved", "review accepted"],
  needs_human: ["open", "review needs you"],
  overridden: ["stale", "accepted with override"],
  discarded: ["not-started", "discarded"],
};

/** Direct answer for a category at the round cap (spec/03 §3 step 4). */
function DirectAnswer({ scope, category }: { scope: string; category: string }) {
  const [text, setText] = useState("");
  const id = `direct-${category.replace(/\W+/g, "-")}`;
  const blocked = modelBlocked();
  return (
    <form
      className="direct-answer"
      onSubmit={(e) => {
        e.preventDefault();
        if (!text.trim() || blocked) return;
        void answerCategory(scope, category, text.trim()).then((o) => o && setText(""));
      }}
    >
      <label className="visually-hidden" htmlFor={id}>
        Answer {category} directly
      </label>
      <input
        id={id}
        className="input"
        value={text}
        onChange={(e) => setText(e.target.value)}
        placeholder={`What should the design say about ${category}?`}
      />
      <button className="button" type="submit" aria-disabled={!text.trim() || blocked !== null}>
        Answer
      </button>
    </form>
  );
}

/** Coverage table (spec/09 §5.6): click a category to filter the questions. */
function CoverageTable({ interview }: { interview: InterviewView }) {
  const filter = useUi((s) => s.coverageFilter);
  const setFilter = useUi((s) => s.setCoverageFilter);
  const direct = interview.capReached && interview.ingested && !useUi.getState().boot?.readOnly;
  const row = (c: CategoryView) => {
    const [status, word] = COVERAGE[c.status] ?? UNKNOWN;
    const on = filter === c.name;
    return (
      <li key={c.name}>
        <button
          className={`coverage-row${on ? " coverage-row-on" : ""}`}
          aria-pressed={on}
          onClick={() => setFilter(on ? null : c.name)}
        >
          <StatusIcon status={status} size={12} label={word} />
          <span className="truncate">{c.name}</span>
          <span className="mono faint small tabular">
            {c.evidence.length > 0 ? `${c.evidence.length} ev` : ""}
          </span>
        </button>
        {direct && c.status === "unknown" && (
          <DirectAnswer scope={interview.scope} category={c.name} />
        )}
      </li>
    );
  };
  return (
    <div className="inspector-group">
      <SectionLabel>Coverage</SectionLabel>
      <ul className="coverage-table" aria-label="Coverage by category">
        {interview.coverage.map(row)}
      </ul>
      {interview.stopRuleMet ? (
        <p className="small tone-good">Coverage gate (G3) passes.</p>
      ) : (
        interview.ingested && (
          <ul className="gate-problems small muted">
            {interview.stopRuleProblems.map((p) => (
              <li key={p}>{p}</li>
            ))}
          </ul>
        )
      )}
    </div>
  );
}

function Reviews({ view, layer }: { view: ProjectView; layer: Layer }) {
  const prefix = `docs/interview/${layer}/`;
  const rows = view.project.reviews.filter((r) => r.artifact.startsWith(prefix));
  if (rows.length === 0) return null;
  return (
    <div className="inspector-group">
      <SectionLabel>Reviews</SectionLabel>
      <ul className="review-list">
        {rows.map((r) => {
          const [status, word] = REVIEW_BADGE[r.status];
          return (
            <li key={r.artifact}>
              <StatusIcon status={status} size={12} label={word} />
              <span className="mono small truncate">{r.artifact.slice(prefix.length)}</span>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

const GATE_STATUS = (passed: boolean, warnings: boolean): Status =>
  passed ? (warnings ? "open" : "approved") : "failed";

/** Playback inspector (spec/09 §5.7): the selected element, else the gates. */
function PlaybackDetails({ view, layer }: { view: ProjectView; layer: Layer }) {
  const pb = view.project.playback;
  const dv = useUi((s) => s.diagramView);
  const selected = useUi((s) => s.diagramSelected);
  const readOnly = useUi((s) => s.boot?.readOnly ?? true);
  if (!pb || pb.layer !== layer) return null;
  const el = selected ? dv?.elements.find((e) => e.element === selected) : undefined;
  if (dv && el) {
    const notes = dv.notes.filter((n) => n.element === el.element);
    const open = el.tags.find((t) => t.startsWith("?Q-"));
    return (
      <>
        <SectionLabel>Selected</SectionLabel>
        <div className="inspector-title">{el.label}</div>
        <div className="mono faint small">
          {el.element} · {el.what}
        </div>
        <div className="inspector-group">
          <SectionLabel>Traces</SectionLabel>
          <ul className="trace-list">
            {el.tags.map((t) => (
              <li key={t}>
                <span className={`mono small ${t.startsWith("?") ? "tone-warning" : ""}`}>{t}</span>
                <span className="muted small">
                  {dv.tagText[t.replace(/^\?/, "")] ?? "(not found)"}
                </span>
              </li>
            ))}
          </ul>
        </div>
        <div className="inspector-group">
          <SectionLabel>Notes</SectionLabel>
          {notes.length === 0 ? (
            <p className="muted small">No corrections on this element.</p>
          ) : (
            <ul className="trace-list">
              {notes.map((n) => (
                <li key={`${n.created}-${n.text}`}>
                  <span className="small">{n.text}</span>
                  <span className="faint small mono">
                    {n.resolvedInVersion > 0
                      ? `addressed in v${n.resolvedInVersion}`
                      : "waiting for redraw"}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </div>
        {!readOnly && (
          <div className="inspector-actions">
            <button
              className="button"
              onClick={() => {
                useUi.getState().setNoteTarget({ diagram: dv.name, element: el.element });
                useUi.getState().setFocus("composer");
              }}
            >
              Mark wrong <Kbd shortcut="M" />
            </button>
            {open && (
              <button
                className="button"
                onClick={() => {
                  useUi.getState().setAnswerTarget(open.slice(1), layer);
                  useUi.getState().setFocus("composer");
                }}
              >
                Answer {open.slice(1)} <Kbd shortcut="A" />
              </button>
            )}
          </div>
        )}
      </>
    );
  }
  return (
    <>
      <div className="inspector-group">
        <SectionLabel>Gates</SectionLabel>
        <ul className="pb-gates">
          {pb.gates.map((g) => (
            <li key={g.gate}>
              <StatusIcon
                status={GATE_STATUS(g.passed, g.items.length > 0)}
                size={12}
                label={g.passed ? "passes" : "fails"}
              />
              <span className="mono small">{g.gate}</span>
              <span className="small">{g.passed ? g.summary : g.items[0]?.message}</span>
            </li>
          ))}
        </ul>
      </div>
      <AskablePanel panel={pb.review} artifact={`docs/diagrams/${layer}`} layer={layer} />
      {pb.notDrawn.length > 0 && (
        <div className="inspector-group">
          <SectionLabel>Not drawn</SectionLabel>
          <ul className="trace-list">
            {pb.notDrawn.map((n) => (
              <li key={n.id}>
                <span className="mono small">{n.id}</span>
                <span className="muted small">{n.reason}</span>
              </li>
            ))}
          </ul>
        </div>
      )}
      <p className="muted small">Select an element to see its traces and notes.</p>
    </>
  );
}

/** Document review inspector (spec/09 §5.8): the selected trace, the review
 * panel with its findings, then the gates. */
function DocumentDetails({ view, layer }: { view: ProjectView; layer: Layer }) {
  const dv = view.project.drafting;
  const doc = useUi((s) => s.docView);
  const tag = useUi((s) => s.docTag);
  const finding = useUi((s) => s.docFinding);
  const readOnly = useUi((s) => s.boot?.readOnly ?? true);
  const inReview = view.project.layers.find((l) => l.layer === layer)?.state === "review";
  if (!dv || dv.layer !== layer) return null;
  const main = dv.key;
  const blocked = readOnly ? "This project is open read-only" : modelBlocked();
  return (
    <>
      {tag && (
        <div className="inspector-group">
          <SectionLabel>Trace</SectionLabel>
          <div className="inspector-title mono">{tag}</div>
          <p className="muted small selectable">{doc?.tagText[tag] ?? "(not found)"}</p>
        </div>
      )}
      <ReviewPanel
        panel={dv.review}
        artifact={main}
        selected={finding}
        onSelect={(i) => {
          useUi.getState().setDocFinding(i);
          const line = doc?.findingLines[i];
          if (line != null)
            document
              .querySelector<HTMLElement>(`.dr-body [data-line="${line}"]`)
              ?.scrollIntoView({ block: "center", behavior: "instant" as ScrollBehavior });
        }}
        actions={
          finding !== null &&
          !readOnly && (
            <div className="inspector-actions">
              <button
                className="button"
                aria-disabled={blocked !== null || !inReview}
                onClick={() => blocked === null && inReview && void redraft(layer, null, finding)}
              >
                Repair this <Kbd shortcut="F" />
              </button>
              <button
                className="button"
                disabled={blocked !== null}
                onClick={() => void askFinding(layer, finding, dv.review)}
              >
                Ask me instead <Kbd shortcut="Q" />
              </button>
            </div>
          )
        }
      />
      <div className="inspector-group">
        <SectionLabel>Gates</SectionLabel>
        <ul className="pb-gates">
          {dv.gates.map((g) => (
            <li key={g.gate}>
              <StatusIcon
                status={GATE_STATUS(g.passed, g.items.length > 0)}
                size={12}
                label={g.passed ? "passes" : "fails"}
              />
              <span className="mono small">{g.gate}</span>
              <span className="small">{g.passed ? g.summary : g.items[0]?.message}</span>
            </li>
          ))}
        </ul>
      </div>
      {!tag && (
        <p className="muted small">
          Select a trace chip (<Kbd shortcut="T" />) to read the requirement it cites.
        </p>
      )}
    </>
  );
}

function StoryDetails() {
  const story = useUi((s) => s.storyView);
  if (!story) return null;
  return (
    <>
      <div className="inspector-group">
        <SectionLabel>{story.summary.id}</SectionLabel>
        <Row k="Priority">{story.summary.priority}</Row>
        <Row k="Epic">{story.summary.epicTitle}</Row>
        <Row k="Dependencies">{story.summary.dependsOn.join(", ") || "—"}</Row>
        <Row k="Open questions">{story.summary.openQuestions}</Row>
      </div>
      <CoverageTable interview={story.interview} />
      {story.gates.map((g) => (
        <div className="inspector-group" key={g.gate}>
          <SectionLabel>
            {g.gate} · {g.title}
          </SectionLabel>
          <p className="small">{g.summary}</p>
          {g.items.map((item, i) => (
            <p className="small tone-warning" key={i}>
              {item.message}
            </p>
          ))}
        </div>
      ))}
      {story.reviews.map((panel) => (
        <ReviewPanel key={panel.artifact} panel={panel} artifact={panel.artifact} />
      ))}
    </>
  );
}

/** Resolve full framing from Rust's canonical row/answer-block pairing. */
function OpenDecisions({ view, layer }: { view: ProjectView; layer: Layer }) {
  const selected = useUi((s) => s.selectedQuestion);
  const readOnly = useUi((s) => s.boot?.readOnly || s.boot?.demo);
  const busy = useUi((s) => s.busy !== null);
  const questions = view.project.openQuestions.filter((q) => q.scope === layer);
  const state = layerOf(view, layer)?.state;
  if (questions.length === 0 || view.project.interview?.scope === layer) return null;
  const canAnswer = state === "interviewing" || state === "playback";
  const canReopen = state === "drafting" || state === "review";
  return (
    <div className="inspector-group">
      <SectionLabel>Open decisions</SectionLabel>
      {canReopen && (
        <>
          <p className="muted small">
            Reopen the interview to answer these questions and analyse your decisions.
          </p>
          <button
            className="button"
            disabled={Boolean(readOnly) || busy}
            onClick={() => void reopen(layer)}
          >
            Reopen interview to answer
          </button>
        </>
      )}
      <div className="qcards">
        {questions.map((q, i) =>
          q.card ? (
            <QuestionCardView
              key={q.id}
              q={q.card}
              scope={q.scope}
              index={i}
              selected={selected === q.id}
              writable={!readOnly && canAnswer}
              onSelect={() => useUi.getState().selectQuestion(q.id)}
              onAnswer={(text) => void answer(q.scope, q.id, text)}
            />
          ) : (
            <div className="question" key={q.id}>
              <span className="chip chip-open mono">?{q.id}</span>
              <p className="selectable">{q.text}</p>
              <p className="muted small">
                This older question has no matching answer block. Inspect its source before
                answering.
              </p>
            </div>
          ),
        )}
      </div>
    </div>
  );
}

function LayerDetails({ view, layer }: { view: ProjectView; layer: Layer }) {
  const snap = layerOf(view, layer);
  if (!snap) return null;
  const cov = snap.coverage;
  const prev = LAYERS[LAYERS.indexOf(layer) - 1];
  const interview = view.project.interview?.scope === layer ? view.project.interview : null;
  return (
    <>
      <div className="inspector-state">
        <StatusIcon status={layerStatus(view, layer)} />
        <span>{stateLabel(snap.state)}</span>
      </div>
      <div className="inspector-group">
        <Row k="Rounds">{snap.rounds}</Row>
        {snap.approvedAt && <Row k="Approved">{shortTime(snap.approvedAt)}</Row>}
      </div>
      {interview ? (
        <CoverageTable interview={interview} />
      ) : (
        cov.confirmed + cov.assumed + cov.unknown > 0 && (
          <div className="inspector-group">
            <SectionLabel>Coverage</SectionLabel>
            <CoverageBar {...cov} />
            <Row k="Confirmed" tone="good">
              {cov.confirmed}
            </Row>
            <Row k="Assumed" tone="warning">
              {cov.assumed}
            </Row>
            <Row k="Unknown">{cov.unknown}</Row>
          </div>
        )
      )}
      {interview?.analysisReview && (
        <AskablePanel
          panel={interview.analysisReview}
          artifact={interview.analysisReview.artifact}
          layer={layer}
        />
      )}
      <Reviews view={view} layer={layer} />
      {snap.state === "not_started" && (
        <p className="muted">
          {prev ? `Starts after ${LAYER_NAMES[prev]} is approved.` : "Starts after intake."}
        </p>
      )}
    </>
  );
}

export function Inspector({
  view,
  width,
  overlay,
}: {
  view: ProjectView;
  width: number;
  overlay: boolean;
}) {
  const selected = useUi((s) => s.selected);
  const focused = useUi((s) => s.focus === "inspector");
  const story = useUi((s) => s.selectedStory);
  const codeTask = useUi((s) => s.selectedCodeTask);
  const title = selected === "home" ? "Inspector" : itemName(selected);
  return (
    <aside
      className={`inspector pane${focused ? " pane-focused" : ""}${overlay ? " inspector-overlay" : ""}`}
      style={{ width }}
      aria-label="Inspector"
      data-region="inspector"
      tabIndex={-1}
    >
      <div className="pane-title">
        <h2>{title}</h2>
        {selected !== "home" &&
          selected !== "sprint0" &&
          selected !== "calls" &&
          selected !== "sources" && (
            <TitleMeta cells={[`R${layerOf(view, selected)?.rounds ?? 0}`]} />
          )}
      </div>
      <div className="pane-body" role="region" tabIndex={0} aria-label="Inspector content">
        <ModelPanel />
        {selected === "backlog" && !story && view.project.backlog?.review && (
          <ReviewPanel panel={view.project.backlog.review} artifact="backlog/backlog.toml" />
        )}
        {selected === "home" && <ProjectDetails view={view} />}
        {selected !== "home" &&
          selected !== "calls" &&
          selected !== "sources" &&
          selected !== "sprint0" &&
          (selected === "backlog" && story ? (
            <StoryDetails />
          ) : view.project.playback?.layer === selected ? (
            <PlaybackDetails view={view} layer={selected} />
          ) : view.project.drafting?.layer === selected ? (
            <DocumentDetails view={view} layer={selected} />
          ) : (
            <LayerDetails view={view} layer={selected} />
          ))}
        {LAYERS.some((layer) => layer === selected) && !story && (
          <OpenDecisions view={view} layer={selected as Layer} />
        )}
        {selected === "sprint0" && (
          <>
            <div className="inspector-state">
              <StatusIcon status={view.project.sprint0Ready ? "approved" : "not-started"} />
              <span>{view.project.sprint0Ready ? "ready" : "not ready"}</span>
            </div>
            <p className="muted">
              {view.project.sprint0?.blocked ??
                "Tests are frozen before implementation. Each code change runs in an isolated verification workspace."}
            </p>
            {(
              view.project.sprint0?.tasks.find((t) => t.card.id === codeTask)?.reviews ??
              (view.project.sprint0?.proposal && !view.project.sprint0.proposal.approved
                ? view.project.sprint0.proposal.reviews
                : view.project.sprint0?.reviews) ??
              []
            ).map((p) => (
              <ReviewPanel key={p.artifact} panel={p} artifact={p.artifact} />
            ))}
          </>
        )}
      </div>
    </aside>
  );
}
