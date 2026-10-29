// Approval dialog (spec/09 §5.9): the layer's approval gates run with per-line
// spinners; when every gate passes the primary action approves and freezes the
// layer, otherwise it opens the first issue.

import { useEffect, useRef, useState } from "react";

import { Dialog } from "../components/Dialog";
import { Kbd, StatusIcon } from "../components/primitives";
import type { GateReport, Layer, Outcome } from "../ipc/bindings.gen";
import { approvalGates, approve } from "../lib/drafting";
import { LAYER_NAMES } from "../layout/project";
import { useUi } from "../store/ui";

/** The gates spec/06 runs for review → approved, in order. */
const GATES: [string, string][] = [
  ["G4", "No open questions"],
  ["G5", "Traceability"],
  ["G6", "Template completeness"],
  ["G7", "Diagrams render"],
  ["G11", "Upstream unchanged"],
  ["G13", "Reviewed"],
];

type Check = Extract<Outcome, { type: "approval_check" }>;

const shortHash = (h: string) => {
  const hex = h.replace("sha256:", "");
  return `sha256:${hex.slice(0, 4)}…${hex.slice(-2)}`;
};

function Row({ gate, title, report }: { gate: string; title: string; report?: GateReport }) {
  const errors = report?.items.filter((i) => i.severity === "error") ?? [];
  // Warn-only checks pass with warnings: show those instead.
  const shown = errors.length > 0 ? errors : (report?.items ?? []);
  const warned = report?.passed && shown.length > 0;
  return (
    <li className={`gate-row${report && !report.passed ? " gate-row-failed" : ""}`}>
      <div className="gate-line">
        <StatusIcon
          status={!report ? "progress" : warned ? "open" : report.passed ? "approved" : "failed"}
          size={14}
          label={
            !report
              ? "checking"
              : warned
                ? "passed with warnings"
                : report.passed
                  ? "passed"
                  : "failed"
          }
        />
        <span className="gate-id mono">{gate}</span>
        <span className="gate-title">{report?.title ?? title}</span>
        <span className="gate-summary muted small">{report?.summary ?? ""}</span>
      </div>
      {shown.length > 0 && (
        <ul className="gate-items">
          {shown.slice(0, 3).map((item, i) => (
            <li key={i} className="small">
              {item.message}
            </li>
          ))}
          {shown.length > 3 && <li className="faint small">and {shown.length - 3} more</li>}
        </ul>
      )}
    </li>
  );
}

export function ApprovalDialog() {
  const open = useUi((s) => s.overlay === "approve");
  const layer = useUi((s) => s.approveLayer);
  const close = useUi((s) => s.close);
  const primary = useRef<HTMLButtonElement>(null);
  if (!layer) return null;
  return (
    <Dialog
      open={open}
      onClose={close}
      title={`Approve ${LAYER_NAMES[layer]}`}
      width={600}
      className="approve"
      initialFocus={primary}
    >
      {/* Mounted only while open, so every opening checks the gates afresh. */}
      {open && <ApprovalBody layer={layer} primary={primary} />}
    </Dialog>
  );
}

function ApprovalBody({
  layer,
  primary,
}: {
  layer: Layer;
  primary: React.RefObject<HTMLButtonElement | null>;
}) {
  const close = useUi((s) => s.close);
  const showFile = useUi((s) => s.showFile);
  const busy = useUi((s) => s.busy);
  const [check, setCheck] = useState<Check | null>(null);
  const [done, setDone] = useState(false);

  useEffect(() => {
    let live = true;
    void approvalGates(layer).then((o) => {
      if (!live) return;
      if (o?.type === "approval_check") setCheck(o);
      else close();
    });
    return () => {
      live = false;
    };
  }, [layer, close]);

  // The success state shows briefly, then the dialog closes.
  useEffect(() => {
    if (!done) return;
    const t = window.setTimeout(close, 1400);
    return () => window.clearTimeout(t);
  }, [done, close]);

  const name = LAYER_NAMES[layer];
  const passed = check?.reports.every((r) => r.passed) ?? false;
  const firstIssue = check?.reports.flatMap((r) => r.items).find((i) => i.severity === "error");

  const act = () => {
    if (!check) return;
    if (passed) {
      void approve(layer).then((o) => {
        if (o?.type === "approval_check" && o.approved) setDone(true);
        else if (o?.type === "approval_check") setCheck(o);
      });
    } else {
      close();
      const loc = firstIssue?.location;
      if (loc) showFile(loc.path, loc.line ?? null);
    }
  };

  return done ? (
    <div className="approve-done" role="status">
      <StatusIcon status="approved" size={28} label="" />
      <p className="approve-done-title">{name} approved</p>
      <p className="muted small">
        {check?.files.length} files frozen · {check ? shortHash(check.hash) : ""}
      </p>
    </div>
  ) : (
    <>
      <ol className="gate-list approve-gates" aria-label="Approval gates" aria-busy={!check}>
        {GATES.map(([gate, title]) => (
          <Row
            key={gate}
            gate={gate}
            title={title}
            report={check?.reports.find((r) => r.gate === gate)}
          />
        ))}
        {/* Layer-specific checks (contracts: D6 signatures compile, warn-only). */}
        {check?.reports
          .filter((r) => !GATES.some(([g]) => g === r.gate))
          .map((r) => (
            <Row key={r.gate} gate={r.gate} title={r.title} report={r} />
          ))}
      </ol>
      <footer className="gates-footer approve-footer">
        <span className="small muted mono">
          {check
            ? `Freezes ${check.files.length} files · ${shortHash(check.hash)}`
            : "Running the gates…"}
        </span>
        <button className="button" onClick={close}>
          Cancel
        </button>
        <button
          ref={primary}
          className={`button${passed ? " button-primary" : ""}`}
          aria-disabled={!check || busy === "approve"}
          onClick={act}
        >
          {busy === "approve"
            ? "Approving…"
            : passed
              ? "Approve"
              : firstIssue
                ? "Fix first issue"
                : "Close"}{" "}
          <Kbd shortcut="Enter" />
        </button>
      </footer>
    </>
  );
}
