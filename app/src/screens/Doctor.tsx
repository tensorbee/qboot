import { ChevronDown, ChevronRight, Copy } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

import { Dialog } from "../components/Dialog";
import { Kbd, StatusIcon, TitleMeta, type Status } from "../components/primitives";
import type { CheckId, CheckStatus, DoctorCheck, DoctorReport } from "../ipc/bindings.gen";
import { errorMessage, ipc, onDoctorCheck } from "../ipc/client";
import { doctorChecks } from "../ipc/fixtures.gen";
import { duration, homePath, hostOf, plural } from "../lib/format";
import { keyName } from "../lib/keys";
import { useUi } from "../store/ui";

const MARKER: Record<CheckStatus | "waiting", [Status, string]> = {
  running: ["progress", "running"],
  pass: ["approved", "passed"],
  warn: ["open", "warning"],
  fail: ["failed", "failed"],
  skipped: ["not-started", "skipped"],
  waiting: ["not-started", "waiting"],
};

type Phase =
  { kind: "running" } | { kind: "done"; report: DoctorReport } | { kind: "error"; message: string };

function CheckRow({
  title,
  check,
  onApplied,
}: {
  title: string;
  check: DoctorCheck | undefined;
  onApplied: () => void;
}) {
  const status = check?.status ?? "waiting";
  const [marker, word] = MARKER[status];
  // Failures open by default; the row remounts when its status changes.
  const [open, setOpen] = useState(status === "fail");
  const [applying, setApplying] = useState(false);
  const pushToast = useUi((s) => s.pushToast);
  const fix = check?.fix;
  const apply = check?.apply;
  const done = status !== "running" && status !== "waiting";
  return (
    <li className={`doctor-row doctor-${status}`}>
      <div className="doctor-line">
        <StatusIcon status={marker} size={14} label={word} />
        <span className="doctor-title">{title}</span>
        <span className="doctor-detail truncate" title={check?.detail}>
          {status === "waiting" ? "" : status === "running" ? "checking…" : check?.detail}
        </span>
        <span className="doctor-time">{done && check ? duration(check.elapsedMs) : ""}</span>
        {fix ? (
          <button
            className="icon-button"
            aria-expanded={open}
            aria-label={`${open ? "Hide" : "Show"} the fix for ${title}`}
            onClick={() => setOpen(!open)}
          >
            {open ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
          </button>
        ) : (
          <span className="doctor-spacer" />
        )}
      </div>
      {fix && open && (
        <div className="doctor-fix">
          <span className="doctor-fix-label">Fix</span>
          <code className="doctor-fix-text">{fix}</code>
          <div className="doctor-fix-actions">
            {apply && (
              <button
                className="button button-primary"
                disabled={applying}
                onClick={() => {
                  setApplying(true);
                  ipc
                    .settingsSet(apply.key, apply.value)
                    .then((view) => {
                      useUi.getState().setSettings(view);
                      pushToast("good", `Saved · ${apply.label.replace(/^Use /, "")}`);
                      onApplied();
                    })
                    .catch((e) => pushToast("critical", errorMessage(e)))
                    .finally(() => setApplying(false));
                }}
              >
                {apply.label}
              </button>
            )}
            <button
              className="button"
              onClick={() => {
                navigator.clipboard
                  .writeText(fix)
                  .then(() => pushToast("info", "Fix copied"))
                  .catch(() => pushToast("warning", "Copying is not available here"));
              }}
            >
              <Copy size={14} aria-hidden /> Copy
            </button>
          </div>
        </div>
      )}
    </li>
  );
}

function summary(phase: Phase, checks: Partial<Record<CheckId, DoctorCheck>>): string {
  if (phase.kind === "error") return phase.message;
  const list = Object.values(checks);
  if (phase.kind === "running") {
    const finished = list.filter((c) => c.status !== "running").length;
    return `Running check ${Math.min(finished + 1, doctorChecks.length)} of ${doctorChecks.length}…`;
  }
  const failed = list.filter((c) => c.status === "fail").length;
  const warned = list.filter((c) => c.status === "warn").length;
  if (failed > 0) return `${plural(failed, "check")} failed. Apply a fix, then re-run.`;
  const saved = phase.report.capabilitiesPath
    ? ` Saved to ${homePath(phase.report.capabilitiesPath)}.`
    : "";
  return warned > 0
    ? `Ready, with ${plural(warned, "warning")}.${saved}`
    : `All checks passed.${saved}`;
}

/** The sheet's content: mounted while the sheet is open, so each opening runs afresh. */
function DoctorBody({ rerunRef }: { rerunRef: React.RefObject<HTMLButtonElement | null> }) {
  const openOverlay = useUi((s) => s.open);
  const model = useUi((s) => s.model);
  const [checks, setChecks] = useState<Partial<Record<CheckId, DoctorCheck>>>({});
  const [phase, setPhase] = useState<Phase>({ kind: "running" });
  // Results of a superseded run are ignored.
  const run = useRef(0);

  const launch = useCallback(() => {
    const id = ++run.current;
    ipc
      .doctorRun()
      .then((report) => {
        if (run.current !== id) return;
        setChecks(Object.fromEntries(report.checks.map((c) => [c.id, c])));
        setPhase({ kind: "done", report });
      })
      .catch((e) => {
        if (run.current === id) setPhase({ kind: "error", message: errorMessage(e) });
      });
  }, []);

  const rerun = useCallback(() => {
    setChecks({});
    setPhase({ kind: "running" });
    launch();
  }, [launch]);

  useEffect(() => {
    const runs = run;
    const unlisten = onDoctorCheck((c) => setChecks((prev) => ({ ...prev, [c.id]: c })));
    launch();
    const onKey = (e: KeyboardEvent) => {
      if (keyName(e) === "mod+r") {
        e.preventDefault();
        rerun();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      runs.current++;
      window.removeEventListener("keydown", onKey);
      unlisten.then((f) => f()).catch(() => {});
      ipc.doctorCancel().catch(() => {});
    };
  }, [launch, rerun]);

  const report = phase.kind === "done" ? phase.report : null;
  const meta = [
    report ? `${report.server}${report.serverVersion ? ` ${report.serverVersion}` : ""}` : null,
    model ? hostOf(model.baseUrl) : null,
    model?.name ?? null,
  ].filter((c): c is string => c !== null);
  const failed = phase.kind === "done" && !phase.report.passed;

  return (
    <>
      <div className="doctor-meta">
        <span className="muted small">Checks what the local model server really supports.</span>
        <TitleMeta cells={meta} />
      </div>
      <ol className="doctor-list" aria-label="Checks">
        {doctorChecks.map(({ id, title }) => (
          <CheckRow
            key={`${id}:${checks[id]?.status ?? "waiting"}`}
            title={title}
            check={checks[id]}
            onApplied={rerun}
          />
        ))}
      </ol>
      <footer className="doctor-footer">
        <span
          className={`doctor-summary${failed || phase.kind === "error" ? " tone-critical" : ""}`}
          role="status"
        >
          {summary(phase, checks)}
        </span>
        <button className="button" onClick={() => openOverlay("settings")}>
          Edit model settings
        </button>
        <button className="button button-primary" onClick={rerun} ref={rerunRef}>
          Re-run <Kbd shortcut="mod+R" />
        </button>
      </footer>
    </>
  );
}

/** Doctor (spec/09 §5.3): checks fill in live as the probes run. */
export function DoctorSheet() {
  const open = useUi((s) => s.overlay === "doctor");
  const close = useUi((s) => s.close);
  const rerun = useRef<HTMLButtonElement>(null);
  return (
    <Dialog
      open={open}
      onClose={close}
      title="Doctor"
      width={760}
      className="doctor"
      initialFocus={rerun}
    >
      <DoctorBody rerunRef={rerun} />
    </Dialog>
  );
}
