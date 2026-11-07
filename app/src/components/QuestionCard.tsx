// Shared rendering for canonical questions in interview, playback and design review.
import { useEffect, useRef } from "react";
import type { QuestionCard } from "../ipc/bindings.gen";
import { answerLine, isAnswered } from "../lib/interview";
import { useUi } from "../store/ui";
import { Badge, Kbd, StatusIcon } from "./primitives";

export function QuestionCardView({
  q,
  scope,
  index,
  selected,
  writable,
  onSelect,
  onAnswer,
}: {
  q: QuestionCard;
  scope?: string;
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
              <dt>Recommended</dt>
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
      {!answered && (
        <div className="qcard-actions">
          <button
            className="button button-ghost"
            disabled={!writable}
            onClick={(e) => {
              e.stopPropagation();
              onSelect();
              useUi.getState().setAnswerTarget(q.id, scope);
              useUi.getState().setFocus("composer");
            }}
          >
            Write your own answer <Kbd shortcut="Enter" />
          </button>
          {q.proposedDefault && (
            <button
              className="button button-ghost"
              disabled={!writable}
              onClick={(e) => {
                e.stopPropagation();
                onAnswer("default");
              }}
            >
              Use recommendation <Kbd shortcut="D" />
            </button>
          )}
          <button
            className="button button-ghost"
            disabled={!writable}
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
