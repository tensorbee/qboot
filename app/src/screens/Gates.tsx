import { useRef } from "react";

import { Dialog } from "../components/Dialog";
import { Kbd, StatusIcon } from "../components/primitives";
import { useUi } from "../store/ui";

/** Gate report sheet (spec/09 §5.9) for Layer › Check Gates. */
export function GatesSheet() {
  const open = useUi((s) => s.overlay === "gates");
  const close = useUi((s) => s.close);
  const outcome = useUi((s) => s.gates);
  const showFile = useUi((s) => s.showFile);
  const done = useRef<HTMLButtonElement>(null);
  const reports = outcome?.type === "checked" ? outcome.reports : [];
  const reportPath = outcome?.type === "checked" ? outcome.reportPath : null;
  const passed = reports.every((r) => r.passed);
  return (
    <Dialog
      open={open}
      onClose={close}
      title="Check gates"
      width={640}
      className="gates"
      initialFocus={done}
    >
      <ol className="gate-list" aria-label="Gates">
        {reports.map((r) => (
          <li key={r.gate} className={`gate-row${r.passed ? "" : " gate-row-failed"}`}>
            <div className="gate-line">
              <StatusIcon
                status={r.passed ? "approved" : "failed"}
                size={14}
                label={r.passed ? "passed" : "failed"}
              />
              <span className="gate-id mono">{r.gate}</span>
              <span className="gate-title">{r.title}</span>
              <span className="gate-summary muted small">{r.summary}</span>
            </div>
            {r.items.length > 0 && (
              <ul className="gate-items">
                {r.items.map((item, i) => (
                  <li key={i}>
                    <StatusIcon
                      status={item.severity === "error" ? "failed" : "open"}
                      size={11}
                      label={item.severity}
                    />
                    <span>{item.message}</span>
                    {item.location && (
                      <button
                        className="doc-link mono small"
                        onClick={() => {
                          close();
                          showFile(item.location?.path ?? "", item.location?.line ?? null);
                        }}
                      >
                        {item.location.path}
                        {item.location.line ? `:${item.location.line}` : ""}
                      </button>
                    )}
                  </li>
                ))}
              </ul>
            )}
          </li>
        ))}
      </ol>
      <footer className="gates-footer">
        <span className={`small${passed ? " muted" : " tone-critical"}`} role="status">
          {passed ? "Every gate that applies now passes." : "Some gates fail."}{" "}
          {reportPath ? `Report saved to ${reportPath}.` : "Read-only: no report was written."}
        </span>
        {reportPath && (
          <button
            className="button"
            onClick={() => {
              close();
              showFile(reportPath);
            }}
          >
            Open report
          </button>
        )}
        <button className="button button-primary" onClick={close} ref={done}>
          Done <Kbd shortcut="Enter" />
        </button>
      </footer>
    </Dialog>
  );
}
