import { ArrowLeft, Copy, Download, RefreshCw } from "lucide-react";
import { memo, useEffect, useRef, useState } from "react";
import { StatusIcon, TitleMeta } from "../components/primitives";
import type { CallDetail, CallList, CallSummary } from "../ipc/bindings.gen";
import { errorMessage, ipc } from "../ipc/client";
import { duration, shortTime } from "../lib/format";
import { useUi } from "../store/ui";

const TABS = ["Prompt", "Output", "Reasoning", "Validation", "Raw JSON"] as const;
type Tab = (typeof TABS)[number];
const tabId = (tab: Tab) => `call-tab-${tab.replaceAll(" ", "-")}`;
const ROW_HEIGHT = 36;

const CallRow = memo(function CallRow({
  call,
  rowIndex,
  onOpen,
}: {
  call: CallSummary;
  rowIndex: number;
  onOpen: (file: string) => void;
}) {
  return (
    <tr aria-rowindex={rowIndex} style={{ height: ROW_HEIGHT }}>
      <td>
        <button
          className="doc-link calls-open"
          onClick={() => onOpen(call.path)}
          aria-label={`${shortTime(call.startedAt)} ${call.role}: open call at ${call.startedAt}`}
        >
          <span className="mono faint small">{shortTime(call.startedAt)}</span> {call.role}
        </button>
      </td>
      <td>{call.scope ?? "—"}</td>
      <td>
        <StatusIcon
          status={call.status === "ok" ? "approved" : call.status === "failed" ? "failed" : "open"}
          size={12}
          label={call.status}
        />
      </td>
      <td className="tabular">{call.attempts}</td>
      <td className="tabular">
        {call.estimated ? "~" : ""}
        {call.promptTokens.toLocaleString()} / {call.completionTokens.toLocaleString()}
      </td>
      <td>{duration(call.elapsedMs)}</td>
      <td>{call.tokensPerSecond.toFixed(1)}</td>
    </tr>
  );
});

function CallTable({ calls, onOpen }: { calls: CallSummary[]; onOpen: (file: string) => void }) {
  const viewport = useRef<HTMLDivElement>(null);
  const [range, setRange] = useState({ top: 0, height: 600 });
  useEffect(() => {
    const el = viewport.current;
    if (!el) return;
    const observer = new ResizeObserver(() =>
      setRange({ top: el.scrollTop, height: el.clientHeight }),
    );
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  const start = calls.length > 200 ? Math.max(0, Math.floor(range.top / ROW_HEIGHT) - 8) : 0;
  const end =
    calls.length > 200
      ? Math.min(calls.length, Math.ceil((range.top + range.height) / ROW_HEIGHT) + 8)
      : calls.length;
  return (
    <div
      className="calls-viewport"
      ref={viewport}
      onScroll={(e) =>
        setRange({ top: e.currentTarget.scrollTop, height: e.currentTarget.clientHeight })
      }
    >
      <table className="calls-table" aria-label="Model calls" aria-rowcount={calls.length + 1}>
        <colgroup>
          {["identity", "scope", "status", "attempts", "tokens", "duration", "speed"].map(
            (name) => (
              <col key={name} className={`calls-col-${name}`} />
            ),
          )}
        </colgroup>
        <thead>
          <tr>
            {[
              "Time / role",
              "Layer",
              "Status",
              "Attempts",
              "Tokens in / out",
              "Duration",
              "Tok/s",
            ].map((title) => (
              <th key={title} scope="col">
                {title}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {start > 0 && (
            <tr aria-hidden>
              <td colSpan={7} style={{ height: start * ROW_HEIGHT }} />
            </tr>
          )}
          {calls.slice(start, end).map((call, index) => (
            <CallRow key={call.path} call={call} rowIndex={start + index + 2} onOpen={onOpen} />
          ))}
          {end < calls.length && (
            <tr aria-hidden>
              <td colSpan={7} style={{ height: (calls.length - end) * ROW_HEIGHT }} />
            </tr>
          )}
        </tbody>
      </table>
    </div>
  );
}

function Detail({ call, onBack }: { call: CallDetail; onBack: () => void }) {
  const [tab, setTab] = useState<Tab>("Prompt");
  const [attemptIndex, setAttempt] = useState(0);
  const [exporting, setExporting] = useState(false);
  const attempt = call.attempts[attemptIndex];
  const pushToast = useUi((s) => s.pushToast);
  const text =
    tab === "Raw JSON"
      ? call.rawJson
      : !attempt
        ? "No completed attempts were recorded."
        : tab === "Prompt"
          ? attempt.prompt
          : tab === "Output"
            ? attempt.output
            : tab === "Reasoning"
              ? attempt.reasoning || "No reasoning was recorded."
              : attempt.validation;
  const copy = () =>
    navigator.clipboard
      .writeText(text)
      .then(() => pushToast("good", "Copied"))
      .catch((e) => pushToast("critical", errorMessage(e)));
  const exportScenario = async () => {
    setExporting(true);
    try {
      const path = await ipc.exportCall(call.summary.path);
      if (path) pushToast("good", `Scenario exported to ${path}`);
    } catch (e) {
      pushToast("critical", errorMessage(e));
    } finally {
      setExporting(false);
    }
  };
  return (
    <>
      <div className="pane-title">
        <h1>{call.summary.role}</h1>
        <TitleMeta cells={[call.summary.status, duration(call.summary.elapsedMs)]} />
      </div>
      <div className="calls-toolbar">
        <button className="button" onClick={onBack}>
          <ArrowLeft size={14} aria-hidden /> All calls
        </button>
        <label className="small">
          Attempt{" "}
          <select
            aria-label="Attempt"
            value={attemptIndex}
            onChange={(e) => setAttempt(Number(e.target.value))}
          >
            {call.attempts.map((a, index) => (
              <option key={a.attempt} value={index}>
                {a.attempt}
              </option>
            ))}
          </select>
        </label>
        <button className="button" onClick={() => void copy()}>
          <Copy size={14} aria-hidden /> Copy
        </button>
        <button
          className="button"
          disabled={exporting || !call.attempts.length || call.summary.status === "cancelled"}
          onClick={() => void exportScenario()}
        >
          <Download size={14} aria-hidden /> Export as test scenario…
        </button>
      </div>
      <div className="refine-tabs" role="tablist" aria-label="Call detail">
        {TABS.map((name) => (
          <button
            key={name}
            id={tabId(name)}
            role="tab"
            aria-selected={tab === name}
            aria-controls="call-panel"
            tabIndex={tab === name ? 0 : -1}
            onClick={() => setTab(name)}
            onKeyDown={(e) => {
              const index = TABS.indexOf(name);
              const next =
                e.key === "ArrowRight"
                  ? (index + 1) % TABS.length
                  : e.key === "ArrowLeft"
                    ? (index + TABS.length - 1) % TABS.length
                    : null;
              if (next !== null) {
                e.preventDefault();
                const target = TABS[next];
                if (!target) return;
                setTab(target);
                document.getElementById(tabId(target))?.focus();
              }
            }}
          >
            {name}
          </button>
        ))}
      </div>
      <div
        className="pane-body calls-detail"
        role="tabpanel"
        id="call-panel"
        aria-labelledby={tabId(tab)}
        tabIndex={0}
      >
        <p className="mono faint small">.qboot/log/calls/{call.summary.path}</p>
        <pre className="selectable mono">{text}</pre>
      </div>
    </>
  );
}

export function Calls() {
  const [list, setList] = useState<CallList | null>(null);
  const [detail, setDetail] = useState<CallDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  const [revision, setRevision] = useState(0);
  const finished = useUi((s) => s.activity?.finished);
  const request = useRef(0);
  useEffect(() => {
    let active = true;
    ipc
      .calls()
      .then((value) => {
        if (active) {
          setList(value);
          setError(null);
        }
      })
      .catch((e) => {
        if (active) setError(errorMessage(e));
      });
    return () => {
      active = false;
    };
  }, [revision, finished]);
  const open = async (file: string) => {
    const id = ++request.current;
    try {
      const value = await ipc.call(file);
      if (id === request.current) {
        setDetail(value);
        setError(null);
      }
    } catch (e) {
      if (id === request.current) setError(errorMessage(e));
    }
  };
  if (detail)
    return (
      <Detail
        key={detail.summary.id}
        call={detail}
        onBack={() => {
          request.current++;
          setDetail(null);
        }}
      />
    );
  const calls =
    list?.calls.filter((call) =>
      `${call.role} ${call.scope ?? ""} ${call.status}`
        .toLowerCase()
        .includes(filter.toLowerCase()),
    ) ?? [];
  return (
    <>
      <div className="pane-title">
        <h1>Calls</h1>
        <TitleMeta cells={[`${list?.calls.length ?? 0} calls`]} />
      </div>
      <div className="calls-toolbar">
        <label className="calls-filter">
          Filter calls{" "}
          <input
            type="search"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            placeholder="Role, layer or status"
          />
        </label>
        <button className="button" onClick={() => setRevision((n) => n + 1)}>
          <RefreshCw size={14} aria-hidden /> Refresh
        </button>
      </div>
      {error && (
        <p className="banner banner-warning" role="alert">
          {error}
        </p>
      )}
      {!!list?.problems.length && (
        <details className="calls-problems">
          <summary>{list.problems.length} unreadable call logs</summary>
          {list.problems.map((problem) => (
            <p key={problem}>{problem}</p>
          ))}
        </details>
      )}
      {!list && !error ? (
        <p className="muted calls-empty" role="status">
          Loading call history…
        </p>
      ) : !calls.length ? (
        <p className="muted calls-empty">
          {filter
            ? "No calls match this filter."
            : "No model calls recorded yet. Run an interview or generate an artifact to see its requests and results here."}
        </p>
      ) : (
        <CallTable calls={calls} onOpen={(file) => void open(file)} />
      )}
    </>
  );
}
