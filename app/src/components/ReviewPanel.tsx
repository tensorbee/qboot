// Review panel (spec/09 §5.13): the state chain, attempts, lenses, verified
// findings with their evidence, and the ledger of one artifact's review run.

import type {
  FindingRecord,
  Progress,
  ReviewPanel as Panel,
  ReviewState,
  FindingSeverity,
} from "../ipc/bindings.gen";
import { useUi } from "../store/ui";
import { Glyph, Kbd, SectionLabel, StatusIcon, type Tone } from "./primitives";

export const SEVERITY_TONE: Record<FindingSeverity, Tone> = {
  blocking: "critical",
  major: "warning",
  minor: "info",
};

const CHAIN: [ReviewState, string][] = [
  ["precheck", "Precheck"],
  ["verify", "Verify"],
  ["critique", "Critique"],
];

/** Where each step stands: done, running, failed or not reached. */
function chain(panel: Panel | null, live: Progress | null) {
  const at: ReviewState | null = live?.state ?? panel?.endedIn ?? null;
  const done = !live && panel && (panel.status === "accepted" || panel.status === "overridden");
  const order = CHAIN.map(([s]) => s);
  const reached = at ? order.indexOf(at === "repair" || at === "author" ? "precheck" : at) : -1;
  return CHAIN.map(([state, name], i) => {
    let mark: "done" | "run" | "fail" | "todo" = "todo";
    if (done || at === "accept") mark = "done";
    else if (live) {
      if (i < reached) mark = "done";
      else if (state === live.state) mark = "run";
    } else if (panel) {
      if (i < reached) mark = "done";
      else if (i === reached) mark = "fail";
    }
    return { state, name, mark };
  });
}

function Finding({
  f,
  index,
  selected,
  onSelect,
}: {
  f: FindingRecord;
  index: number;
  selected: boolean;
  onSelect?: (i: number) => void;
}) {
  const verified = f.verdict.verdict === "verified";
  const body = (
    <>
      <span className="finding-head">
        <Glyph
          shape="diamond"
          tone={verified ? SEVERITY_TONE[f.severity] : "faint"}
          size={10}
          label=""
        />
        <span className="small">
          {f.severity} · {f.lens}
        </span>
      </span>
      <span className="finding-claim small">{f.claim}</span>
      <span className="finding-evidence mono small">{f.evidence}</span>
      <span className={`small ${verified ? "tone-good" : "faint"}`}>
        {f.verdict.verdict === "verified" ? "evidence verified ✓" : `dropped: ${f.verdict.reason}`}
      </span>
      {verified && f.fix && <span className="muted small">Fix: {f.fix}</span>}
      {verified && f.questionPrompt ? (
        <>
          <span className="muted small">Ask: {f.questionPrompt.question}</span>
          <span className="muted small">Why: {f.questionPrompt.why}</span>
          <span className="muted small">Recommended: {f.questionPrompt.proposed_default}</span>
          <span className="muted small">
            Why recommended: {f.questionPrompt.recommendation_reason}
          </span>
          <span className="muted small">Options: {f.questionPrompt.options.join(" · ")}</span>
          <span className="muted small">You can also write your own answer.</span>
        </>
      ) : (
        verified &&
        f.question && (
          <span className="muted small">Earlier question (needs framing): {f.question}</span>
        )
      )}
    </>
  );
  return (
    <li className={`finding${selected ? " finding-on" : ""}${verified ? "" : " finding-dropped"}`}>
      {onSelect && verified ? (
        <button className="finding-button" aria-pressed={selected} onClick={() => onSelect(index)}>
          {body}
        </button>
      ) : (
        <div className="finding-button">{body}</div>
      )}
    </li>
  );
}

/** One artifact's review: live while its loop runs, else from its ledger. */
export function ReviewPanel({
  panel,
  artifact,
  selected,
  onSelect,
  actions,
}: {
  panel: Panel | null;
  artifact: string;
  selected?: number | null;
  onSelect?: (i: number) => void;
  /** Shown under the selected finding (repair, ask). */
  actions?: React.ReactNode;
}) {
  const progress = useUi((s) => s.review);
  const live = progress && progress.artifact === artifact ? progress : null;
  if (!panel && !live) return null;
  const steps = chain(panel, live);
  const attempt = live?.attempt ?? panel?.attempt ?? 0;
  const max = live?.maxAttempts ?? panel?.maxAttempts ?? 0;
  const findings = live ? [] : (panel?.findings ?? []);
  const verified = findings.filter((f) => f.verdict.verdict === "verified");
  const dropped = findings.length - verified.length;
  return (
    <section className="review-panel inspector-group" aria-label={`Review of ${artifact}`}>
      <SectionLabel>Review · {artifact.split("/").pop()}</SectionLabel>
      <ol className="review-chain" aria-label="Review states">
        {steps.map((s) => (
          <li key={s.state} className={`review-step review-step-${s.mark}`}>
            <StatusIcon
              status={
                s.mark === "done"
                  ? "approved"
                  : s.mark === "run"
                    ? "progress"
                    : s.mark === "fail"
                      ? "failed"
                      : "not-started"
              }
              size={11}
              label=""
            />
            <span className="small">{s.name}</span>
          </li>
        ))}
      </ol>
      <div className="mono small faint">
        attempt {attempt} of {max}
        {panel && !live && ` · ${panel.status.replace("_", " ")}`}
      </div>
      {!live && panel && panel.lenses.length > 0 && (
        <div className="review-lenses small">
          <span className="section-label">Lens</span>
          {panel.lenses.map((l) => (
            <span key={l.lens} className="review-lens">
              {l.lens}{" "}
              {l.verified === 0 ? (
                <span className="tone-good">✓</span>
              ) : (
                <span className={l.blocking > 0 ? "tone-critical" : "tone-warning"}>
                  ◆{l.verified}
                </span>
              )}
            </span>
          ))}
        </div>
      )}
      {verified.length > 0 && (
        <ul className="finding-list" aria-label="Verified findings">
          {findings.map((f, i) =>
            f.verdict.verdict === "verified" ? (
              <Finding
                key={`${f.lens}-${i}`}
                f={f}
                index={i}
                selected={selected === i}
                onSelect={onSelect}
              />
            ) : null,
          )}
        </ul>
      )}
      {selected != null && actions}
      {dropped > 0 && (
        <details className="finding-dropped-list">
          <summary className="small muted">
            {dropped} finding{dropped === 1 ? "" : "s"} dropped: evidence did not check out
          </summary>
          <ul className="finding-list">
            {findings.map((f, i) =>
              f.verdict.verdict === "verified" ? null : (
                <Finding key={`${f.lens}-${i}`} f={f} index={i} selected={false} />
              ),
            )}
          </ul>
        </details>
      )}
      {!live && panel && panel.ledger.length > 0 && (
        <>
          <span className="section-label">Ledger</span>
          <ol className="review-ledger mono small">
            {panel.ledger.map((l) => (
              <li key={l}>{l}</li>
            ))}
          </ol>
        </>
      )}
      {onSelect && verified.length > 0 && selected == null && (
        <p className="faint small">
          Select a finding: <Kbd shortcut="Enter" /> jumps to it in the document.
        </p>
      )}
    </section>
  );
}
