// Model activity panel (spec/09 §6.3): the running call's progress, context use,
// reasoning (collapsed) and the tail of its output; retries and the review
// state appear in the title (spec/09 §5.13).

import { useEffect, useRef, useState } from "react";

import { Kbd, StatusIcon } from "../components/primitives";
import type { Progress } from "../ipc/bindings.gen";
import { cancelCall } from "../lib/interview";
import { useUi, type Activity } from "../store/ui";

/** Characters per token for estimates while the server has not reported usage. */
const CHARS_PER_TOKEN = 4;

const k = (n: number) => (n >= 1000 ? `${(n / 1000).toFixed(1)}k` : String(n));

const REVIEW_STATE: Record<Progress["state"], string> = {
  author: "writing",
  precheck: "checking",
  verify: "verifying",
  critique: "reviewing",
  repair: "repairing",
  accept: "accepted",
  escalate: "needs you",
};

function useElapsed(a: Activity | null): number {
  const [now, setNow] = useState(() => Date.now());
  const running = a !== null && a.finished === null;
  useEffect(() => {
    if (!running) return;
    const t = window.setInterval(() => setNow(Date.now()), 100);
    return () => window.clearInterval(t);
  }, [running]);
  if (!a) return 0;
  return a.finished ? a.finished.elapsedMs : Math.max(0, now - a.startedAt);
}

export function ModelPanel({ sheet }: { sheet?: boolean }) {
  const a = useUi((s) => s.activity);
  const review = useUi((s) => s.review);
  const busy = useUi((s) => s.busy);
  const showReasoning = useUi((s) => s.settings?.ui.showReasoning ?? false);
  const [reasoningOpen, setReasoningOpen] = useState(showReasoning);
  const elapsed = useElapsed(a);
  const tail = useRef<HTMLPreElement>(null);
  useEffect(() => {
    const el = tail.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [a?.output]);

  if (!busy || !a) return null;
  const outTokens = a.finished?.completionTokens ?? Math.round(a.outputChars / CHARS_PER_TOKEN);
  const thinkTokens = Math.round(a.reasoningChars / CHARS_PER_TOKEN);
  const rate = elapsed > 500 ? Math.round(((outTokens + thinkTokens) * 1000) / elapsed) : 0;
  const ctx = a.budget > 0 ? Math.min(100, Math.round((a.estPromptTokens * 100) / a.budget)) : 0;
  const attempt =
    review && review.attempt > 1 ? ` · attempt ${review.attempt}/${review.maxAttempts}` : "";
  const status = a.finished
    ? review
      ? REVIEW_STATE[review.state]
      : "done"
    : a.output || a.reasoning
      ? "generating"
      : "waiting";
  return (
    <section className={`model-panel${sheet ? " model-sheet" : ""}`} aria-label="Model activity">
      <header className="model-panel-title">
        <h3>
          Model · {a.role}
          {review?.lens && a.role === "reviewer" ? ` (${review.lens})` : ""}
          {attempt}
        </h3>
        {review && <span className="mono faint small">{REVIEW_STATE[review.state]}</span>}
      </header>
      <div className="model-panel-body">
        <div className="model-line mono small tabular">
          <StatusIcon status="progress" size={12} label="" />
          <span>{status}</span>
          <span>{(elapsed / 1000).toFixed(1)}s</span>
          <span>{outTokens} tok</span>
          {rate > 0 && <span>{rate} t/s</span>}
        </div>
        {a.budget > 0 && (
          <div className="model-line mono small tabular">
            <span>
              ctx ~{k(a.estPromptTokens)} / {k(a.budget)}
            </span>
            <span className="progress" aria-hidden>
              <span className="progress-fill" style={{ transform: `scaleX(${ctx / 100})` }} />
            </span>
            <span>{ctx}%</span>
          </div>
        )}
        {a.retry && (
          <p className="model-retry mono small" role="status">
            ↻ attempt {a.retry.attempt} — {a.retry.reason}
          </p>
        )}
        {a.reasoningChars > 0 && (
          <div className="model-reasoning">
            <button
              className="doc-link small"
              aria-expanded={reasoningOpen}
              onClick={() => setReasoningOpen(!reasoningOpen)}
            >
              {reasoningOpen ? "▾" : "▸"} Reasoning ({k(thinkTokens)} tok)
            </button>
            {reasoningOpen && <pre className="model-reasoning-text">{a.reasoning}</pre>}
          </div>
        )}
        <pre className="model-tail" ref={tail} aria-live="off">
          {a.output}
          {!a.finished && <span className="caret">▌</span>}
        </pre>
        <button className="button button-ghost model-cancel" onClick={() => void cancelCall()}>
          Cancel <Kbd shortcut="Escape" />
        </button>
      </div>
    </section>
  );
}
