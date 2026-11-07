import { useEffect, useState } from "react";

import { TitleMeta } from "../components/primitives";
import { DiagramScene } from "../diagram/DiagramScene";
import type { ProjectView, RefineStep } from "../ipc/bindings.gen";
import { errorMessage, ipc } from "../ipc/client";
import { analyse, answer, modelBlocked, runRound } from "../lib/interview";
import { openInEditor } from "../lib/commands";
import { useUi } from "../store/ui";
import { COLUMNS, planningCommand } from "./Backlog";
import { Block } from "./FileViewer";
import { EscalationCard, QuestionCardView } from "./Interview";

const TABS = ["Story", "Questions", "Wireframes", "Tests", "Tasks"] as const;
type Tab = (typeof TABS)[number];

export function StoryRefine({
  view,
  id,
  readOnly,
}: {
  view: ProjectView;
  id: string;
  readOnly: boolean;
}) {
  const story = useUi((s) => s.storyView);
  const selectedQuestion = useUi((s) => s.selectedQuestion);
  const [tab, setTab] = useState<Tab>("Story");
  const [error, setError] = useState<string | null>(null);
  const [closing, setClosing] = useState(false);
  const [reason, setReason] = useState("");
  const [textView, setTextView] = useState(false);
  const [wireframe, setWireframe] = useState<string | null>(null);
  const [widget, setWidget] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    let current = true;
    ipc
      .story(id)
      .then((s) => {
        if (current) {
          useUi.getState().setStoryView(s);
          setError(null);
        }
      })
      .catch((e: unknown) => {
        if (current) setError(errorMessage(e));
      });
    return () => {
      current = false;
    };
  }, [id, view.project.version, revision]);
  const refresh = () => setRevision((v) => v + 1);
  const doStep = async (step: RefineStep) => {
    if (await planningCommand({ type: "refine", story: id, step }, step !== "interview")) refresh();
  };
  const blocked = readOnly ? "This backlog is read-only" : modelBlocked();
  const scope = `story:${id}`;
  const escalation = view.project.escalations.find((e) => e.scope === scope);
  const writable = !readOnly && !escalation;
  const selected = story?.wireframes.find((w) => w.name === wireframe) ?? story?.wireframes[0];
  const tabDone = (t: Tab) => {
    if (!story) return false;
    switch (t) {
      case "Story":
        return story.acceptance.length > 0;
      case "Questions":
        return story.interviewClosed;
      case "Wireframes":
        return story.wireframes.length > 0;
      case "Tests":
        return story.tests.length > 0;
      case "Tasks":
        return story.summary.status === "carded";
    }
  };
  return (
    <>
      <div className="pane-title">
        <button
          className="button button-ghost mono"
          onClick={() => useUi.getState().selectStory(null)}
        >
          ← Backlog
        </button>
        <h1>{id}</h1>
        <TitleMeta
          cells={[
            story ? (COLUMNS.find((c) => c.status === story.summary.status)?.label ?? "") : "",
          ]}
        />
      </div>
      <div className="refine-tabs" role="tablist" aria-label="Story refinement">
        {TABS.map((t) => (
          <button
            key={t}
            id={`refine-tab-${t}`}
            role="tab"
            aria-selected={tab === t}
            aria-controls="refine-panel"
            tabIndex={tab === t ? 0 : -1}
            onClick={() => setTab(t)}
            onKeyDown={(e) => {
              if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
                e.preventDefault();
                const i =
                  (TABS.indexOf(t) + (e.key === "ArrowRight" ? 1 : TABS.length - 1)) % TABS.length;
                setTab(TABS[i] ?? "Story");
                document.getElementById(`refine-tab-${TABS[i]}`)?.focus();
              }
            }}
          >
            <span aria-label={tabDone(t) ? "complete" : "incomplete"}>
              {tabDone(t) ? "✓" : "□"}
            </span>{" "}
            {t}
          </button>
        ))}
      </div>
      <div
        id="refine-panel"
        className="pane-body refine-content"
        role="tabpanel"
        aria-labelledby={`refine-tab-${tab}`}
        tabIndex={0}
      >
        {error && <p role="alert">{error}</p>}
        {!story && !error && <p role="status">Loading story…</p>}
        {story && (
          <>
            <div className="refine-heading">
              <h2>{story.summary.title}</h2>
              <span className="mono faint">
                {story.summary.epic} · P{story.summary.priority}
              </span>
            </div>
            {escalation && <EscalationCard e={escalation} />}
            {tab === "Story" && (
              <>
                <div className="doc-body selectable">
                  {story.blocks.map((block, i) => (
                    <Block key={i} block={block} />
                  ))}
                </div>
                <button
                  className="button"
                  disabled={readOnly}
                  onClick={() => openInEditor(`backlog/stories/${id}.md`)}
                >
                  Edit story in editor
                </button>
              </>
            )}
            {tab === "Questions" && (
              <>
                <div className="refine-actions">
                  <button
                    className="button"
                    disabled={!writable}
                    onClick={() => void doStep("interview")}
                  >
                    {story.interviewClosed ? "Reopen interview" : "Start refinement"}
                  </button>
                  <button
                    className="button"
                    disabled={
                      blocked !== null ||
                      !writable ||
                      story.interviewClosed ||
                      story.interview.capReached ||
                      (!story.interview.ingested && story.interview.round > 0)
                    }
                    onClick={() => void runRound(scope).then(refresh)}
                  >
                    Ask next round
                  </button>
                  <button
                    className="button"
                    disabled={
                      blocked !== null ||
                      !writable ||
                      story.interviewClosed ||
                      story.interview.ingested ||
                      !story.interview.allAnswered
                    }
                    onClick={() => void analyse(scope).then(refresh)}
                  >
                    Analyse answers
                  </button>
                  <button
                    className="button"
                    disabled={!writable || story.interviewClosed}
                    onClick={() => setClosing(true)}
                  >
                    Close interview…
                  </button>
                </div>
                <div className="refine-coverage">
                  {story.interview.coverage.map((c) => (
                    <span key={c.name} className="badge">
                      {c.name}: {c.status}
                    </span>
                  ))}
                </div>
                {story.interview.questions.length === 0 && (
                  <p className="faint">
                    Ask a round to resolve inputs, outputs, error states, permissions and edge
                    cases.
                  </p>
                )}
                {story.interview.questions.map((q, i) => (
                  <QuestionCardView
                    key={q.id}
                    q={q}
                    scope={scope}
                    index={i}
                    selected={selectedQuestion === q.id}
                    writable={writable && !story.interviewClosed}
                    onSelect={() => useUi.getState().selectQuestion(q.id)}
                    onAnswer={(text) => void answer(scope, q.id, text).then(refresh)}
                  />
                ))}
                {closing && (
                  <form
                    className="refine-close"
                    onSubmit={(e) => {
                      e.preventDefault();
                      void planningCommand({
                        type: "close_story_interview",
                        story: id,
                        reason: reason.trim() || null,
                      }).then((ok) => {
                        if (ok) {
                          setClosing(false);
                          refresh();
                        }
                      });
                    }}
                  >
                    <p>
                      {story.interview.stopRuleMet
                        ? "Coverage is complete."
                        : story.interview.stopRuleProblems.join("; ")}
                    </p>
                    <label>
                      Reason for closing with incomplete coverage
                      <textarea
                        value={reason}
                        onChange={(e) => setReason(e.target.value)}
                        required={!story.interview.stopRuleMet}
                      />
                    </label>
                    <div className="refine-actions">
                      <button className="button button-primary" type="submit">
                        Close interview
                      </button>
                      <button className="button" type="button" onClick={() => setClosing(false)}>
                        Cancel
                      </button>
                    </div>
                  </form>
                )}
              </>
            )}
            {tab === "Wireframes" && (
              <>
                <div className="refine-actions">
                  <button
                    className="button"
                    disabled={
                      blocked !== null ||
                      !writable ||
                      !story.interviewClosed ||
                      story.screens.length === 0
                    }
                    onClick={() => void doStep("wireframes")}
                  >
                    Draw wireframes
                  </button>
                  {selected && (
                    <>
                      <label>
                        Screen{" "}
                        <select
                          value={selected.name}
                          onChange={(e) => {
                            setWireframe(e.target.value);
                            setWidget(null);
                          }}
                        >
                          {story.wireframes.map((w) => (
                            <option key={w.name}>{w.name}</option>
                          ))}
                        </select>
                      </label>
                      <button className="button" onClick={() => setTextView(!textView)}>
                        {textView ? "Drawing" : "View as text"}
                      </button>
                    </>
                  )}
                </div>
                {selected ? (
                  textView ? (
                    <pre className="selectable">{selected.text}</pre>
                  ) : (
                    <div className="refine-wireframe">
                      <DiagramScene
                        scene={selected.scene}
                        selected={widget}
                        onSelect={setWidget}
                        label={selected.name}
                      />
                    </div>
                  )
                ) : (
                  <p className="faint">
                    {story.summary.status === "ready"
                      ? "This story has no screens."
                      : "Draw the normal, error and empty states after closing the interview."}
                  </p>
                )}
              </>
            )}
            {tab === "Tests" && (
              <>
                <button
                  className="button"
                  disabled={blocked !== null || !writable || !story.interviewClosed}
                  onClick={() => void doStep("tests")}
                >
                  Generate test list
                </button>
                <div className="refine-tests">
                  {story.tests.map((t, i) => (
                    <details key={t.name}>
                      <summary>
                        <span aria-hidden>□</span>{" "}
                        <span className="mono">
                          T{i + 1} {t.name}
                        </span>
                        <span className="badge">{t.covers.join(", ")}</span>
                      </summary>
                      <dl>
                        <dt>Given</dt>
                        <dd>{t.given}</dd>
                        <dt>When</dt>
                        <dd>{t.when}</dd>
                        <dt>Then</dt>
                        <dd>{t.then}</dd>
                      </dl>
                    </details>
                  ))}
                </div>
                {story.tests.length === 0 && (
                  <p className="faint">
                    The test list must cover every acceptance criterion and relevant lifecycle
                    transition.
                  </p>
                )}
              </>
            )}
            {tab === "Tasks" && (
              <>
                <button
                  className="button"
                  disabled={
                    blocked !== null ||
                    !writable ||
                    !["ready", "carded"].includes(story.summary.status)
                  }
                  onClick={() => void doStep("tasks")}
                >
                  Generate task cards
                </button>
                {story.tasks.map((t) => (
                  <details className="refine-task" key={t.id}>
                    <summary>
                      <span className="mono">{t.id}</span> {t.title}
                    </summary>
                    <div className="budget-item">
                      est {t.estLines} / {t.maxLines} lines
                      <BudgetBar
                        value={t.estLines}
                        max={t.maxLines}
                        label={`${t.id} estimated lines`}
                      />
                    </div>
                    <div className="budget-item">
                      Context ~{t.tokens} / {t.budget} tokens
                      <BudgetBar value={t.tokens} max={t.budget} label={`${t.id} context budget`} />
                    </div>
                    <div className="doc-body selectable">
                      {t.blocks.map((b, i) => (
                        <Block key={i} block={b} />
                      ))}
                    </div>
                  </details>
                ))}
                {story.tasks.length === 0 && (
                  <p className="faint">
                    Ready stories can be split into small task cards with one assignment for every
                    planned test.
                  </p>
                )}
              </>
            )}
            {blocked && <p className="faint small">{blocked}</p>}
          </>
        )}
      </div>
    </>
  );
}

function BudgetBar({ value, max, label }: { value: number; max: number; label: string }) {
  return (
    <div
      className="budget-bar"
      role="meter"
      aria-valuemin={0}
      aria-valuemax={max}
      aria-valuenow={value}
      aria-label={label}
    >
      <span style={{ width: `${Math.min(100, max > 0 ? (value / max) * 100 : 100)}%` }} />
    </div>
  );
}
