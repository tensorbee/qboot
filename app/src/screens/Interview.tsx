// Interview (spec/09 §5.6): question cards, the all-answered bar, the round
// summary, and the escalation card when a review stops (spec/09 §5.13).

import { useEffect, useRef, useState } from "react";

import { Dialog } from "../components/Dialog";
import { Badge, Card, Kbd, StatusIcon, TitleMeta } from "../components/primitives";
import { Tooltip } from "../components/Tooltip";
import type {
  Escalation,
  InterviewView,
  Layer,
  ProjectView,
  QuestionCard,
  RoundSummary,
} from "../ipc/bindings.gen";
import {
  afterAnswer,
  analyse,
  answer,
  answerLine,
  closeInterview,
  isAnswered,
  modelBlocked,
  resolveEscalation,
  runRound,
  startLayer,
} from "../lib/interview";
import { isTyping, keyName } from "../lib/keys";
import { plural } from "../lib/format";
import { LAYER_NAMES, LAYERS, layerOf } from "../layout/project";
import { useUi } from "../store/ui";

/** A button that is disabled with its reason in a tooltip (spec/09 §9). */
function ActionButton({
  blocked,
  primary,
  shortcut,
  onClick,
  children,
}: {
  blocked: string | null;
  primary?: boolean;
  shortcut?: string;
  onClick: () => void;
  children: React.ReactNode;
}) {
  const button = (
    <button
      className={`button${primary ? " button-primary" : ""}`}
      aria-disabled={blocked !== null}
      onClick={() => blocked === null && onClick()}
    >
      {children}
      {shortcut && <Kbd shortcut={shortcut} />}
    </button>
  );
  return blocked ? <Tooltip content={blocked}>{button}</Tooltip> : button;
}

// ── not started ──────────────────────────────────────────────────────────

function StartPanel({ view, layer }: { view: ProjectView; layer: Layer }) {
  const busy = useUi((s) => s.busy);
  const before = LAYERS.slice(0, LAYERS.indexOf(layer));
  const waiting = before.find((l) => layerOf(view, l)?.state !== "approved");
  const blocked = waiting
    ? `Starts after ${LAYER_NAMES[waiting]} is approved`
    : useUi.getState().boot?.readOnly
      ? "This project is open read-only"
      : null;
  return (
    <div className="empty-state">
      <p>
        The {LAYER_NAMES[layer]} interview asks what the design still needs, a few questions per
        round, until every category is confirmed or assumed.
      </p>
      <ActionButton
        blocked={blocked ?? (busy ? "Starting…" : null)}
        primary
        onClick={() => startLayer(layer)}
      >
        Start the {LAYER_NAMES[layer]} interview
      </ActionButton>
    </div>
  );
}

// ── question cards ───────────────────────────────────────────────────────

function QuestionCardView({
  q,
  index,
  selected,
  writable,
  onSelect,
  onAnswer,
}: {
  q: QuestionCard;
  index: number;
  selected: boolean;
  writable: boolean;
  onSelect: () => void;
  onAnswer: (text: string) => void;
}) {
  const answered = isAnswered(q);
  const ref = useRef<HTMLElement>(null);
  useEffect(() => {
    if (selected) ref.current?.scrollIntoView({ block: "nearest" });
  }, [selected]);
  const titleId = `q-${q.id}`;
  return (
    <article
      ref={ref}
      className={`qcard${selected ? " qcard-selected" : ""}${answered ? " qcard-answered" : ""}`}
      aria-labelledby={titleId}
      aria-current={selected ? "true" : undefined}
      data-question={q.id}
    >
      <header className="qcard-head">
        {/* Stretched over the card: clicking anywhere selects it. */}
        <button className="qcard-select mono" aria-pressed={selected} onClick={onSelect}>
          {q.id} · {q.category}
        </button>
        <span className="qcard-head-right">
          {q.mandatory && <Badge tone="warning">must answer</Badge>}
          <span className="mono faint">P{q.priority}</span>
        </span>
      </header>
      <p className="qcard-text selectable" id={titleId}>
        <span className="visually-hidden">Question {index + 1}: </span>
        {q.text}
      </p>
      {!answered && (q.why || q.proposedDefault) && (
        <dl className="qcard-facts">
          {q.why && (
            <>
              <dt>Why</dt>
              <dd className="selectable">{q.why}</dd>
            </>
          )}
          {q.proposedDefault && (
            <>
              <dt>Default</dt>
              <dd className="selectable">{q.proposedDefault}</dd>
            </>
          )}
        </dl>
      )}
      {!answered && q.options.length > 0 && (
        <div className="qcard-options" role="group" aria-label="Options">
          {q.options.map((o, i) => (
            <button
              key={o}
              className="button button-ghost qcard-option"
              disabled={!writable}
              onClick={(e) => {
                e.stopPropagation();
                onAnswer(`option: ${o}`);
              }}
            >
              <span className="kbd">{i + 1}</span> {o}
            </button>
          ))}
        </div>
      )}
      {answered && (
        <p className="qcard-answer">
          <StatusIcon status="approved" size={12} label="answered" />
          <span className={q.answerKind === "free" ? "selectable" : "mono"}>{answerLine(q)}</span>
        </p>
      )}
      {q.answerProblem && (
        <p className="qcard-problem" role="alert">
          <StatusIcon status="failed" size={12} label="" />
          {q.answerProblem}
        </p>
      )}
      {!answered && writable && selected && (
        <div className="qcard-actions">
          <button
            className="button button-ghost"
            onClick={(e) => {
              e.stopPropagation();
              useUi.getState().setAnswerTarget(q.id);
              useUi.getState().setFocus("composer");
            }}
          >
            Answer <Kbd shortcut="Enter" />
          </button>
          {q.proposedDefault && (
            <button
              className="button button-ghost"
              onClick={(e) => {
                e.stopPropagation();
                onAnswer("default");
              }}
            >
              Default <Kbd shortcut="D" />
            </button>
          )}
          <button
            className="button button-ghost"
            onClick={(e) => {
              e.stopPropagation();
              onAnswer("skip");
            }}
          >
            Skip <Kbd shortcut="S" />
          </button>
        </div>
      )}
    </article>
  );
}

// ── round summary ────────────────────────────────────────────────────────

function SummaryCard({
  summary,
  interview,
  layer,
  onClose,
}: {
  summary: RoundSummary;
  interview: InterviewView;
  layer: Layer;
  onClose: () => void;
}) {
  const blocked = modelBlocked();
  const nothing =
    summary.requirements.length +
      summary.superseded.length +
      summary.assumptions.length +
      summary.retired.length +
      summary.coverage.length +
      summary.contradictions.length ===
    0;
  return (
    <Card title={`Round ${summary.round} summary`} className="round-summary" accent>
      {nothing && <p className="muted">No new requirements, assumptions or coverage changes.</p>}
      <ul className="summary-list">
        {summary.requirements.map((r) => (
          <li key={r.id}>
            <span className="summary-mark tone-good" aria-label="new requirement">
              +
            </span>
            <span className="mono">{r.id}</span>
            <span className="selectable">{r.text}</span>
          </li>
        ))}
        {summary.superseded.map((s) => (
          <li key={s.old}>
            <span className="summary-mark tone-faint" aria-label="superseded">
              ~
            </span>
            <span className="mono">
              <s className="faint">{s.old}</s> → {s.by}
            </span>
            <s className="faint selectable">{s.oldText}</s>
          </li>
        ))}
        {summary.assumptions.map((a) => (
          <li key={a.id}>
            <span className="summary-mark tone-warning" aria-label="assumption">
              ≈
            </span>
            <span className="mono">{a.id}</span>
            <span className="selectable">{a.text}</span>
          </li>
        ))}
        {summary.retired.map((a) => (
          <li key={a.id}>
            <span className="summary-mark tone-faint" aria-label="retired assumption">
              −
            </span>
            <span className="mono">
              <s className="faint">{a.id}</s> retired
            </span>
            <s className="faint selectable">{a.text}</s>
          </li>
        ))}
        {summary.contradictions.map((c) => (
          <li key={c.id}>
            <StatusIcon status="open" size={12} label="contradiction" />
            <span className="mono">{c.id}</span>
            <span className="selectable">{c.text}</span>
          </li>
        ))}
      </ul>
      {summary.coverage.length > 0 && (
        <table className="summary-coverage" aria-label="Coverage changes">
          <tbody>
            {summary.coverage.map((c) => (
              <tr key={c.category}>
                <td>{c.category}</td>
                <td className="mono small">
                  <span className={`tone-${statusTone(c.from)}`}>{c.from}</span> →{" "}
                  <span className={`tone-${statusTone(c.to)}`}>{c.to}</span>
                </td>
                <td>
                  <span className={`fill fill-${c.to}`} aria-hidden />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <RoundActions interview={interview} layer={layer} blocked={blocked} onClose={onClose} />
    </Card>
  );
}

function RoundActions({
  interview,
  layer,
  blocked,
  onClose,
}: {
  interview: InterviewView;
  layer: Layer;
  blocked: string | null;
  onClose: () => void;
}) {
  const closeBlocked = interview.stopRuleMet
    ? blocked
    : `The coverage gate (G3) does not pass: ${interview.stopRuleProblems.join("; ")}`;
  return (
    <div className="summary-actions">
      {!interview.capReached && (
        <ActionButton
          blocked={blocked}
          primary={!interview.stopRuleMet}
          shortcut="N"
          onClick={() => runRound(interview.scope)}
        >
          Next round
        </ActionButton>
      )}
      <ActionButton
        blocked={closeBlocked}
        primary={interview.stopRuleMet}
        onClick={() => closeInterview(layer, null)}
      >
        Close interview
      </ActionButton>
      {!interview.stopRuleMet && blocked === null && (
        <button className="button button-ghost" onClick={onClose}>
          Close with a reason…
        </button>
      )}
    </div>
  );
}

const statusTone = (s: string) =>
  s === "confirmed" ? "good" : s === "assumed" ? "warning" : "muted";

function CloseDialog({
  open,
  onClose,
  layer,
  problems,
}: {
  open: boolean;
  onClose: () => void;
  layer: Layer;
  problems: string[];
}) {
  const [reason, setReason] = useState("");
  const field = useRef<HTMLTextAreaElement>(null);
  return (
    <Dialog
      open={open}
      onClose={onClose}
      title="Close the interview early"
      description="The override is recorded in state.toml and stays visible on Home and in the status bar."
      initialFocus={field}
    >
      <ul className="dialog-list">
        {problems.map((p) => (
          <li key={p} className="muted">
            {p}
          </li>
        ))}
      </ul>
      <label className="field-label" htmlFor="close-reason">
        Reason
      </label>
      <textarea
        id="close-reason"
        ref={field}
        className="input input-area"
        rows={3}
        value={reason}
        onChange={(e) => setReason(e.target.value)}
        placeholder="Why this is good enough for now"
      />
      <div className="dialog-actions">
        <button className="button button-ghost" onClick={onClose}>
          Keep interviewing
        </button>
        <button
          className="button button-primary"
          aria-disabled={!reason.trim()}
          onClick={() => {
            if (!reason.trim()) return;
            void closeInterview(layer, reason.trim()).then((o) => o && onClose());
          }}
        >
          Close with override
        </button>
      </div>
    </Dialog>
  );
}

// ── escalation (spec/09 §5.13) ───────────────────────────────────────────

export function EscalationCard({ e }: { e: Escalation }) {
  const [note, setNote] = useState<string | null>(null);
  const [reason, setReason] = useState<string | null>(null);
  const noteField = useRef<HTMLTextAreaElement>(null);
  const reasonField = useRef<HTMLTextAreaElement>(null);
  const noteOpen = note !== null;
  const reasonOpen = reason !== null;
  useEffect(() => {
    if (noteOpen) noteField.current?.focus();
  }, [noteOpen]);
  useEffect(() => {
    if (reasonOpen) reasonField.current?.focus();
  }, [reasonOpen]);
  const blocked = modelBlocked();
  const kind = e.kind.replace("_", " ");
  return (
    <section className="escalation" aria-label="Review needs you">
      <header className="escalation-head">
        <StatusIcon status="open" size={14} label="" />
        <h2>Review needs you · {kind}</h2>
        <span className="mono faint small">{plural(e.attempts.length, "attempt")}</span>
      </header>
      <p className="escalation-reason">
        Stopped because {e.stopText}. Nothing was written to {e.artifact}.
      </p>
      <div className="escalation-cols">
        <div>
          <div className="section-label">What failed</div>
          <ul className="digest">
            {e.digest.map((d) => (
              <li key={d} className="mono small selectable">
                {d}
              </li>
            ))}
          </ul>
        </div>
        <div>
          <div className="section-label">Ledger</div>
          <ol className="ledger">
            {e.attempts.map((a) => (
              <li key={a.n}>
                <span className="mono faint">{a.n}</span>
                <span>
                  {a.role} · {a.summary}
                </span>
                <span className={`mono small ${a.passed ? "tone-good" : "tone-critical"}`}>
                  {a.passed ? "passed" : `${a.failingChecks} failing`}
                </span>
                <span className="mono faint small">
                  {a.signature ? `sig ${a.signature.replace("sha256:", "").slice(0, 4)}` : ""}
                </span>
              </li>
            ))}
          </ol>
          {e.notes.map((n) => (
            <p key={n} className="muted small">
              {n}
            </p>
          ))}
        </div>
      </div>
      {e.fixing && (
        <p className="escalation-fixing" role="status">
          <StatusIcon status="progress" size={12} label="" />
          Waiting for your edit to <code>{e.pendingFile}</code>. The review resumes when you save.
        </p>
      )}
      {note !== null && (
        <div className="escalation-note">
          <label className="field-label" htmlFor={`note-${e.runId}`}>
            Note for the repair
          </label>
          <textarea
            id={`note-${e.runId}`}
            className="input input-area"
            rows={2}
            ref={noteField}
            value={note}
            onChange={(ev) => setNote(ev.target.value)}
            placeholder="What the repair should do differently"
          />
        </div>
      )}
      {reason !== null && (
        <div className="escalation-note">
          <label className="field-label" htmlFor={`reason-${e.runId}`}>
            Why accept it as it is
          </label>
          <textarea
            id={`reason-${e.runId}`}
            className="input input-area"
            rows={2}
            ref={reasonField}
            value={reason}
            onChange={(ev) => setReason(ev.target.value)}
            placeholder="Recorded with the override and shown wherever the artifact is"
          />
        </div>
      )}
      <div className="escalation-actions">
        <button
          className="button"
          aria-disabled={useUi.getState().boot?.readOnly ?? false}
          onClick={() => void resolveEscalation(e.runId, { type: "fix_myself" })}
        >
          Fix it myself <Kbd shortcut="mod+E" />
        </button>
        {note === null ? (
          <ActionButton
            blocked={blocked}
            onClick={() => {
              setReason(null);
              setNote("");
            }}
          >
            Retry with a note
          </ActionButton>
        ) : (
          <ActionButton
            blocked={blocked ?? (note.trim() ? null : "Write a note first")}
            primary
            onClick={() =>
              void resolveEscalation(e.runId, { type: "retry_with_note", note: note.trim() })
            }
          >
            Retry with this note
          </ActionButton>
        )}
        {reason === null ? (
          <ActionButton
            blocked={
              e.canOverride
                ? null
                : "Overrides are only for review findings; a deterministic check failed"
            }
            onClick={() => {
              setNote(null);
              setReason("");
            }}
          >
            Accept with override
          </ActionButton>
        ) : (
          <ActionButton
            blocked={reason.trim() ? null : "Write a reason first"}
            primary
            onClick={() =>
              void resolveEscalation(e.runId, { type: "accept_override", reason: reason.trim() })
            }
          >
            Accept with this reason
          </ActionButton>
        )}
        <button
          className="button button-ghost"
          onClick={() => void resolveEscalation(e.runId, { type: "discard" })}
        >
          Discard
        </button>
      </div>
    </section>
  );
}

// ── the screen ───────────────────────────────────────────────────────────

function AllAnsweredBar({ scope }: { scope: string }) {
  const busy = useUi((s) => s.busy);
  const blocked = modelBlocked();
  return (
    <div className="answered-bar" role="status">
      <span>
        <strong>All answered.</strong> The answer analyst turns them into requirements.
      </span>
      <ActionButton
        blocked={busy === "ingest" ? "Analysing…" : blocked}
        primary
        shortcut="mod+Enter"
        onClick={() => analyse(scope)}
      >
        {busy === "ingest" ? "Analysing answers…" : "Analyse answers"}
      </ActionButton>
    </div>
  );
}

function Hints() {
  return (
    <div className="interview-hints faint small" aria-hidden>
      <span>
        <Kbd shortcut="Enter" /> answer
      </span>
      <span>
        <Kbd shortcut="D" /> default
      </span>
      <span>
        <Kbd shortcut="shift+D" /> all defaults
      </span>
      <span>
        <Kbd shortcut="S" /> skip
      </span>
      <span>
        <Kbd shortcut="J" /> <Kbd shortcut="K" /> move
      </span>
    </div>
  );
}

export function Interview({
  view,
  layer,
  readOnly,
}: {
  view: ProjectView;
  layer: Layer;
  readOnly: boolean;
}) {
  const interview = view.project.interview;
  const summary = useUi((s) => s.summary);
  const filter = useUi((s) => s.coverageFilter);
  const selected = useUi((s) => s.selectedQuestion);
  const busy = useUi((s) => s.busy);
  const [closing, setClosing] = useState(false);
  const [allDefaults, setAllDefaults] = useState(false);
  const snap = layerOf(view, layer);

  const active = interview && interview.scope === layer ? interview : null;
  const questions = active ? active.questions.filter((q) => !filter || q.category === filter) : [];
  const escalation = view.project.escalations.find((e) => e.scope === layer) ?? null;
  const writable = !readOnly && escalation === null;
  const current =
    questions.find((q) => q.id === selected) ??
    questions.find((q) => !isAnswered(q)) ??
    questions[0] ??
    null;

  const answerQ = (q: QuestionCard, text: string) => {
    if (!active) return;
    void answer(active.scope, q.id, text).then((ok) => {
      if (!ok) return;
      const next = afterAnswer(active.questions, q.id);
      useUi.getState().selectQuestion(next ?? q.id);
    });
  };

  // Screen bindings (spec/09 §5.6); inactive while typing or another region has focus.
  useEffect(() => {
    if (!active) return;
    const onKey = (e: KeyboardEvent) => {
      const ui = useUi.getState();
      if (ui.overlay || ui.focus !== "main" || isTyping(e.target) || e.defaultPrevented) return;
      const key = keyName(e);
      const i = current ? questions.indexOf(current) : -1;
      const move = (d: number) => {
        const q = questions[Math.max(0, Math.min(questions.length - 1, i + d))];
        if (q) ui.selectQuestion(q.id);
      };
      const can = writable && current && !isAnswered(current);
      if (key === "j" || key === "ArrowDown") move(1);
      else if (key === "k" || key === "ArrowUp") move(-1);
      else if (key === "Enter" && can) {
        ui.setAnswerTarget(current.id);
        ui.setFocus("composer");
      } else if (key === "d" && can && current.proposedDefault) answerQ(current, "default");
      else if (key === "D" && writable) setAllDefaults(true);
      else if (key === "s" && can) answerQ(current, "skip");
      else if (/^[1-6]$/.test(key) && can) {
        const o = current.options[Number(key) - 1];
        if (o) answerQ(current, `option: ${o}`);
        else return;
      } else if (key === "n" && active.ingested && !active.capReached && writable) {
        if (modelBlocked() === null) void runRound(active.scope);
      } else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  if (!snap) return null;
  if (snap.state === "not_started") return <StartPanel view={view} layer={layer} />;
  if (!active) return null;

  const total = active.questions.length;
  const answered = active.questions.filter(isAnswered).length;
  const showSummary = summary !== null && active.ingested && summary.round === active.round;
  const remainingDefaults = active.questions.filter((q) => !isAnswered(q) && q.proposedDefault);

  return (
    <div className="interview">
      <div className="pane-title">
        <h1>
          {active.round === 0
            ? `${LAYER_NAMES[layer]} interview`
            : `${LAYER_NAMES[layer]} · Round ${active.round}`}
        </h1>
        <TitleMeta
          cells={[
            active.round === 0 ? "no rounds yet" : `${answered} of ${total} answered`,
            `round cap ${active.maxRounds}`,
          ]}
        />
      </div>
      <div className="pane-body interview-body" role="region" tabIndex={0} aria-label="Questions">
        {showSummary && (
          <SummaryCard
            summary={summary}
            interview={active}
            layer={layer}
            onClose={() => setClosing(true)}
          />
        )}
        {active.round === 0 && (
          <div className="empty-state">
            <p>
              No questions yet. Each round asks up to {active.batchSize} questions about the{" "}
              {active.coverage.length} {LAYER_NAMES[layer]} categories.
            </p>
            <ActionButton
              blocked={
                busy === "round"
                  ? "Writing questions…"
                  : escalation
                    ? "Resolve the review below first"
                    : modelBlocked()
              }
              primary
              onClick={() => runRound(active.scope)}
            >
              {busy === "round" ? "Writing round 1…" : "Run round 1"}
            </ActionButton>
          </div>
        )}
        {active.ingested && !showSummary && active.round > 0 && (
          <Card title={`Round ${active.round} analysed`} className="round-summary">
            <p className="muted">
              {active.stopRuleMet
                ? "Coverage is complete. Close the interview, or ask one more round."
                : active.capReached
                  ? `The round cap (${active.maxRounds}) is reached. Answer the remaining categories in the inspector, or close with a reason.`
                  : "Run the next round to cover what is still unknown."}
            </p>
            <RoundActions
              interview={active}
              layer={layer}
              blocked={modelBlocked()}
              onClose={() => setClosing(true)}
            />
          </Card>
        )}
        {filter && (
          <p className="filter-note small">
            Showing {LAYER_NAMES[layer]} · <strong>{filter}</strong>{" "}
            <button
              className="doc-link small"
              onClick={() => useUi.getState().setCoverageFilter(null)}
            >
              Show all
            </button>
          </p>
        )}
        <div className="qcards">
          {questions.map((q, i) => (
            <QuestionCardView
              key={q.id}
              q={q}
              index={i}
              selected={current?.id === q.id}
              writable={writable}
              onSelect={() => useUi.getState().selectQuestion(q.id)}
              onAnswer={(text) => answerQ(q, text)}
            />
          ))}
          {filter && questions.length === 0 && (
            <p className="muted">No question of this round is about {filter}.</p>
          )}
        </div>
      </div>
      {escalation ? (
        <EscalationCard e={escalation} />
      ) : active.allAnswered && !active.ingested && !readOnly ? (
        <AllAnsweredBar scope={active.scope} />
      ) : (
        active.round > 0 && !active.ingested && !readOnly && <Hints />
      )}
      <CloseDialog
        open={closing}
        onClose={() => setClosing(false)}
        layer={layer}
        problems={active.stopRuleProblems}
      />
      <Dialog
        open={allDefaults}
        onClose={() => setAllDefaults(false)}
        title="Accept every remaining default?"
        description={`${plural(remainingDefaults.length, "question")} will be answered with its proposed default and recorded as assumptions.`}
      >
        <div className="dialog-actions">
          <button className="button button-ghost" onClick={() => setAllDefaults(false)}>
            Cancel
          </button>
          <button
            className="button button-primary"
            onClick={() => {
              setAllDefaults(false);
              void (async () => {
                for (const q of remainingDefaults) await answer(active.scope, q.id, "default");
              })();
            }}
          >
            Accept {plural(remainingDefaults.length, "default")}
          </button>
        </div>
      </Dialog>
    </div>
  );
}
