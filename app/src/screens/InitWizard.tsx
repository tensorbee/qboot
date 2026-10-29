import { Minus, Plus, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { Kbd, StatusIcon, TitleMeta } from "../components/primitives";
import type {
  Checks,
  GateReport,
  InitOutput,
  InitReport,
  InitStart,
  Intake,
  IntakeAnswers,
  IntakeCheck,
  IntakeQuestion,
} from "../ipc/bindings.gen";
import { errorMessage, ipc, onInitOutput } from "../ipc/client";
import { homePath } from "../lib/format";
import { keyName } from "../lib/keys";
import { useUi } from "../store/ui";

const EMPTY: IntakeAnswers = {
  name: null,
  purpose: null,
  users: [],
  projectType: null,
  languages: [],
  runsOn: null,
  dataStores: null,
  sensitiveData: null,
  externalSystems: null,
  constraints: null,
  checks: null,
  baseUrl: null,
  model: null,
  contextTokens: null,
  maxTaskLines: null,
  sprintTasks: null,
  batchSize: null,
};

type Phase =
  | { kind: "ask"; step: number }
  | { kind: "summary" }
  | { kind: "creating" }
  | { kind: "checking"; report: InitReport }
  | { kind: "done"; report: InitReport; g12: GateReport }
  | { kind: "failed"; message: string };

const NUMBER_FIELD = {
  I13: "contextTokens",
  I14: "maxTaskLines",
  I15: "sprintTasks",
  I16: "batchSize",
} as const;
const TEXT_FIELD = { I1: "name", I2: "purpose", I7: "dataStores", I10: "constraints" } as const;
const CHOICE_FIELD = { I4: "projectType", I6: "runsOn", I8: "sensitiveData" } as const;

/** Was question `id` answered (not left to its default)? */
function answered(id: string, a: IntakeAnswers): boolean {
  if (id in TEXT_FIELD) return !!a[TEXT_FIELD[id as keyof typeof TEXT_FIELD]]?.trim();
  if (id in CHOICE_FIELD) return !!a[CHOICE_FIELD[id as keyof typeof CHOICE_FIELD]];
  if (id in NUMBER_FIELD) return a[NUMBER_FIELD[id as keyof typeof NUMBER_FIELD]] !== null;
  switch (id) {
    case "I3":
      return a.users.some((u) => u.trim());
    case "I5":
      return a.languages.length > 0;
    case "I9":
      return a.externalSystems !== null;
    case "I11":
      return a.checks !== null;
    case "I12":
      return !!a.baseUrl || !!a.model;
  }
  return false;
}

/** The default shown for a question, as text (placeholder and summary). */
function defaultText(q: IntakeQuestion, start: InitStart, template: string): string {
  const d = start.defaults;
  switch (q.id) {
    case "I1":
      return d.name;
    case "I5":
      return d.languages.join(", ");
    case "I6":
      return d.runsOn;
    case "I7":
      return d.dataStores;
    case "I8":
      return d.sensitiveData;
    case "I9":
      return "none";
    case "I10":
      return "none";
    case "I11": {
      const c = d.checks.find(([t]) => t === template)?.[1];
      return c ? `${template} template commands` : "";
    }
    case "I12":
      return `${d.model} at ${d.baseUrl}`;
    case "I13":
      return String(d.contextTokens);
    case "I14":
      return String(d.maxTaskLines);
    case "I15":
      return String(d.sprintTasks);
    case "I16":
      return String(d.batchSize);
  }
  return "";
}

function useTemplateChecks(start: InitStart, template: string): Checks {
  return (
    start.defaults.checks.find(([t]) => t === template)?.[1] ?? {
      build: "",
      test: "",
      lint: "",
      fmt: "",
    }
  );
}

/** Tab in an empty field fills the default (spec/09 §5.5). */
function tabAccepts(value: string, fallback: string, set: (v: string) => void) {
  return (e: React.KeyboardEvent) => {
    if (e.key === "Tab" && !e.shiftKey && !value && fallback) {
      e.preventDefault();
      set(fallback);
    }
  };
}

function TextInput({
  q,
  value,
  fallback,
  onChange,
  id,
}: {
  q: IntakeQuestion & { input: { type: "text" } };
  value: string;
  fallback: string;
  onChange: (v: string | null) => void;
  id: string;
}) {
  const long = q.input.max > 100;
  const Tag = long ? "textarea" : "input";
  return (
    <div className="wiz-field">
      <Tag
        id={id}
        aria-labelledby="wiz-question"
        className={`input wiz-input${long ? " wiz-textarea" : ""}`}
        value={value}
        placeholder={fallback || undefined}
        maxLength={q.input.max + 50}
        spellCheck={!q.input.slug}
        onChange={(e) => onChange(e.target.value || null)}
        onKeyDown={tabAccepts(value, fallback, onChange)}
      />
      {long && (
        <span
          className={`wiz-count small${value.length > q.input.max ? " tone-critical" : " muted"}`}
        >
          {value.length} / {q.input.max}
        </span>
      )}
    </div>
  );
}

function ListInput({
  value,
  placeholder,
  onChange,
  label,
}: {
  value: string[];
  placeholder: string;
  onChange: (v: string[]) => void;
  label: string;
}) {
  const rows = value.length === 0 ? [""] : value;
  const refs = useRef<(HTMLInputElement | null)[]>([]);
  const focusRow = (i: number) => setTimeout(() => refs.current[i]?.focus(), 0);
  return (
    <div className="wiz-list">
      {rows.map((row, i) => (
        <div key={i} className="wiz-list-row">
          <span className="wiz-list-n mono faint" aria-hidden>
            {i + 1}
          </span>
          <input
            ref={(el) => {
              refs.current[i] = el;
            }}
            className="input"
            value={row}
            aria-label={`${label} ${i + 1}`}
            placeholder={i === 0 ? placeholder : undefined}
            onChange={(e) => onChange(rows.map((r, j) => (j === i ? e.target.value : r)))}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.metaKey && !e.ctrlKey && row.trim()) {
                e.preventDefault();
                e.stopPropagation();
                onChange([...rows.slice(0, i + 1), "", ...rows.slice(i + 1)]);
                focusRow(i + 1);
              }
            }}
          />
          <button
            className="icon-button"
            aria-label={`Remove ${label.toLowerCase()} ${i + 1}`}
            onClick={() => onChange(rows.filter((_, j) => j !== i))}
          >
            <X size={14} />
          </button>
        </div>
      ))}
      <button
        className="button button-ghost wiz-add"
        onClick={() => {
          onChange([...rows, ""]);
          focusRow(rows.length);
        }}
      >
        <Plus size={14} aria-hidden /> Add row
      </button>
    </div>
  );
}

function ChoiceInput({
  q,
  value,
  fallback,
  onChange,
}: {
  q: IntakeQuestion & { input: { type: "choice" } };
  value: string | null;
  fallback: string;
  onChange: (v: string) => void;
}) {
  const current = value ?? "";
  return (
    <div className="wiz-cards" role="radiogroup" aria-label={q.label}>
      {q.input.options.map((o) => {
        const checked = current === o.value;
        const isDefault = !value && o.value === fallback;
        return (
          <button
            key={o.value}
            role="radio"
            aria-checked={checked}
            className={`wiz-card${checked ? " wiz-card-on" : ""}${isDefault ? " wiz-card-default" : ""}`}
            onClick={() => onChange(o.value)}
          >
            <span className="wiz-radio" aria-hidden />
            <span>{o.label}</span>
            {isDefault && <span className="wiz-card-tag mono">default</span>}
          </button>
        );
      })}
    </div>
  );
}

function TokenInput({
  value,
  fallback,
  suggestions,
  onChange,
  id,
}: {
  value: string[];
  fallback: string[];
  suggestions: string[];
  onChange: (v: string[]) => void;
  id: string;
}) {
  const [draft, setDraft] = useState("");
  const add = (t: string) => {
    const token = t.trim().toLowerCase();
    if (token && !value.includes(token)) onChange([...value, token]);
    setDraft("");
  };
  return (
    <div className="wiz-tokens-wrap">
      <div className="wiz-tokens">
        {value.map((t) => (
          <span key={t} className="wiz-token mono">
            {t}
            <button
              className="wiz-token-x"
              aria-label={`Remove ${t}`}
              onClick={() => onChange(value.filter((v) => v !== t))}
            >
              <X size={12} />
            </button>
          </span>
        ))}
        <input
          id={id}
          aria-labelledby="wiz-question"
          className="wiz-token-input"
          value={draft}
          placeholder={value.length === 0 ? fallback.join(", ") : "Add another"}
          onChange={(e) => {
            const v = e.target.value;
            if (v.endsWith(",")) add(v.slice(0, -1));
            else setDraft(v);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.metaKey && !e.ctrlKey && draft.trim()) {
              e.preventDefault();
              e.stopPropagation();
              add(draft);
            } else if (e.key === "Backspace" && !draft && value.length) {
              onChange(value.slice(0, -1));
            } else if (
              e.key === "Tab" &&
              !e.shiftKey &&
              !draft &&
              value.length === 0 &&
              fallback.length
            ) {
              e.preventDefault();
              onChange(fallback);
            }
          }}
        />
      </div>
      <div className="wiz-suggest" aria-label="Suggestions">
        {suggestions
          .filter((s) => !value.includes(s))
          .map((s) => (
            <button key={s} className="chip wiz-suggest-chip" onClick={() => add(s)}>
              + {s}
            </button>
          ))}
      </div>
    </div>
  );
}

function NumberInput({
  q,
  value,
  fallback,
  onChange,
  id,
}: {
  q: IntakeQuestion & { input: { type: "number" } };
  value: number | null;
  fallback: number;
  onChange: (v: number | null) => void;
  id: string;
}) {
  const { min, max } = q.input;
  const shown = value ?? fallback;
  const step = max > 10_000 ? 1024 : max >= 100 ? 10 : 1;
  const clampSet = (n: number) => onChange(Math.min(max, Math.max(min, n)));
  return (
    <div className="wiz-stepper">
      <button
        className="button"
        aria-label="Decrease"
        onClick={() => clampSet(shown - step)}
        disabled={shown <= min}
      >
        <Minus size={14} />
      </button>
      <input
        id={id}
        aria-labelledby="wiz-question"
        className="input input-number wiz-number"
        inputMode="numeric"
        value={value === null ? "" : String(value)}
        placeholder={String(fallback)}
        onChange={(e) => {
          const t = e.target.value.replace(/[^\d]/g, "");
          onChange(t === "" ? null : Number(t));
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowUp") {
            e.preventDefault();
            clampSet(shown + step);
          } else if (e.key === "ArrowDown") {
            e.preventDefault();
            clampSet(shown - step);
          } else
            tabAccepts(value === null ? "" : "x", String(fallback), () => onChange(fallback))(e);
        }}
      />
      <button
        className="button"
        aria-label="Increase"
        onClick={() => clampSet(shown + step)}
        disabled={shown >= max}
      >
        <Plus size={14} />
      </button>
      <span className="muted small mono">
        {min.toLocaleString("en-GB")}–{max.toLocaleString("en-GB")}
      </span>
    </div>
  );
}

function PairInputs({
  fields,
}: {
  fields: { label: string; value: string; fallback: string; set: (v: string) => void }[];
}) {
  return (
    <div className="wiz-pairs">
      {fields.map((f) => (
        <label key={f.label} className="wiz-pair">
          <span className="wiz-pair-label">{f.label}</span>
          <input
            className="input"
            value={f.value}
            placeholder={f.fallback || "(none)"}
            spellCheck={false}
            onChange={(e) => f.set(e.target.value)}
            onKeyDown={tabAccepts(f.value, f.fallback, f.set)}
          />
        </label>
      ))}
    </div>
  );
}

function Question({
  q,
  start,
  answers,
  set,
  template,
}: {
  q: IntakeQuestion;
  start: InitStart;
  answers: IntakeAnswers;
  set: (patch: Partial<IntakeAnswers>) => void;
  template: string;
}) {
  const d = start.defaults;
  const id = `wiz-${q.id}`;
  const checks = useTemplateChecks(start, template);
  const input = q.input;
  switch (input.type) {
    case "text": {
      const field = TEXT_FIELD[q.id as keyof typeof TEXT_FIELD];
      return (
        <TextInput
          q={{ ...q, input }}
          id={id}
          value={answers[field] ?? ""}
          fallback={q.id === "I1" ? d.name : q.id === "I7" ? d.dataStores : ""}
          onChange={(v) => set({ [field]: v })}
        />
      );
    }
    case "list":
      return (
        <ListInput
          label={q.label}
          placeholder={input.placeholder}
          value={q.id === "I3" ? answers.users : (answers.externalSystems ?? [])}
          onChange={(v) => set(q.id === "I3" ? { users: v } : { externalSystems: v })}
        />
      );
    case "choice": {
      const field = CHOICE_FIELD[q.id as keyof typeof CHOICE_FIELD];
      const fallback = q.id === "I6" ? d.runsOn : q.id === "I8" ? d.sensitiveData : "";
      return (
        <ChoiceInput
          q={{ ...q, input }}
          value={answers[field]}
          fallback={fallback}
          onChange={(v) => set({ [field]: v })}
        />
      );
    }
    case "multi_text":
      return (
        <TokenInput
          id={id}
          value={answers.languages}
          fallback={d.languages}
          suggestions={input.suggestions}
          onChange={(v) => set({ languages: v })}
        />
      );
    case "number": {
      const field = NUMBER_FIELD[q.id as keyof typeof NUMBER_FIELD];
      const fallback = {
        I13: d.contextTokens,
        I14: d.maxTaskLines,
        I15: d.sprintTasks,
        I16: d.batchSize,
      }[q.id as keyof typeof NUMBER_FIELD];
      return (
        <NumberInput
          q={{ ...q, input }}
          id={id}
          value={answers[field]}
          fallback={fallback}
          onChange={(v) => set({ [field]: v })}
        />
      );
    }
    case "commands": {
      const current = answers.checks;
      const field = (key: keyof Checks, label: string) => ({
        label,
        value: current?.[key] ?? "",
        fallback: checks[key],
        set: (v: string) => set({ checks: { ...(current ?? checks), [key]: v } }),
      });
      return (
        <PairInputs
          fields={[
            field("build", "Build"),
            field("test", "Test"),
            field("lint", "Lint"),
            field("fmt", "Format"),
          ]}
        />
      );
    }
    case "endpoint":
      return (
        <PairInputs
          fields={[
            {
              label: "Address",
              value: answers.baseUrl ?? "",
              fallback: d.baseUrl,
              set: (v) => set({ baseUrl: v || null }),
            },
            {
              label: "Model",
              value: answers.model ?? "",
              fallback: d.model,
              set: (v) => set({ model: v || null }),
            },
          ]}
        />
      );
  }
}

/** The label of a choice answer (`web-app` → `Web app`). */
function optionLabel(start: InitStart, id: string, value: string): string {
  const input = start.questions.find((q) => q.id === id)?.input;
  return (input?.type === "choice" && input.options.find((o) => o.value === value)?.label) || value;
}

function Summary({
  start,
  intake,
  gitInit,
  setGitInit,
}: {
  start: InitStart;
  intake: Intake;
  gitInit: boolean;
  setGitInit: (v: boolean) => void;
}) {
  const rows: [string, string, string][] = [
    ["I1", "Name", intake.name],
    ["I2", "Purpose", intake.purpose],
    ["I3", "Users", intake.users.join(" · ")],
    ["I4", "Project type", optionLabel(start, "I4", intake.projectType)],
    ["I5", "Languages", `${intake.languages.join(", ")} (${intake.template} template)`],
    ["I6", "Runs on", optionLabel(start, "I6", intake.runsOn)],
    ["I7", "Data stores", intake.dataStores],
    ["I8", "Sensitive data", optionLabel(start, "I8", intake.sensitiveData)],
    ["I9", "External systems", intake.externalSystems.join(" · ") || "none"],
    ["I10", "Constraints", intake.constraints || "none"],
    [
      "I11",
      "Checks",
      [intake.checks.build, intake.checks.test, intake.checks.lint, intake.checks.fmt]
        .filter(Boolean)
        .join(" → ") || "none",
    ],
    ["I12", "Model", `${intake.model} at ${intake.baseUrl}`],
    ["I13", "Context", intake.contextTokens.toLocaleString("en-GB")],
    ["I14", "Task size", `${intake.maxTaskLines} lines`],
    ["I15", "Sprint length", `${intake.sprintTasks} tasks`],
    ["I16", "Questions per round", String(intake.batchSize)],
  ];
  return (
    <div className="wiz-summary">
      <table className="wiz-summary-table">
        <tbody>
          {rows.map(([id, label, value]) => (
            <tr key={id}>
              <th className="mono faint">{id}</th>
              <td className="wiz-summary-label">{label}</td>
              <td className="wiz-summary-value">
                {value}
                {intake.defaulted.includes(id) && (
                  <span className="wiz-assumed mono">A-INTAKE-{id}</span>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="muted small">
        Defaults you accepted are recorded as assumptions (A-INTAKE-…) so the interviews can revisit
        them.
      </p>
      {start.nonEmpty && (
        <p className="wiz-note small">
          <StatusIcon status="open" size={12} label="" /> The folder has files already. qboot adds
          its files and keeps every existing one.
        </p>
      )}
      {!start.gitRepo && (
        <div className="wiz-git">
          <input
            id="wiz-git"
            type="checkbox"
            checked={gitInit}
            onChange={(e) => setGitInit(e.target.checked)}
          />
          <label htmlFor="wiz-git">
            <strong>Create a git repository here</strong>
            <span className="muted small">
              {" "}
              and commit the new files as “qboot init”. Checks run in a git worktree.
            </span>
          </label>
        </div>
      )}
    </div>
  );
}

function OutputPanel({ lines, running }: { lines: InitOutput[]; running: boolean }) {
  const end = useRef<HTMLLIElement>(null);
  useEffect(() => end.current?.scrollIntoView({ block: "end" }), [lines.length]);
  return (
    <ol className="wiz-output" aria-label="Check output" aria-live="off">
      {lines.map((l, i) => (
        <li
          key={i}
          className={`${l.stream === "stderr" ? "wiz-err " : ""}${/^== .* ==$/.test(l.line) ? "wiz-step" : ""}`}
        >
          {l.line || " "}
        </li>
      ))}
      <li ref={end} className="wiz-cursor" aria-hidden>
        {running ? "▌" : ""}
      </li>
    </ol>
  );
}

/** Init wizard (spec/09 §5.5): one question per step, then summary, creation and G12. */
export function InitWizard({ start }: { start: InitStart }) {
  const closeWizard = useUi((s) => s.closeInit);
  const pushToast = useUi((s) => s.pushToast);
  const [answers, setAnswers] = useState<IntakeAnswers>(EMPTY);
  const [phase, setPhase] = useState<Phase>({ kind: "ask", step: 0 });
  const [check, setCheck] = useState<IntakeCheck | null>(null);
  const [gitInit, setGitInit] = useState(!start.gitRepo);
  const [lines, setLines] = useState<InitOutput[]>([]);
  // Steps the user has left: only those show a failed marker.
  const [visited, setVisited] = useState<Set<number>>(() => new Set());
  const questions = start.questions;
  const total = questions.length;

  const set = useCallback(
    (patch: Partial<IntakeAnswers>) => setAnswers((a) => ({ ...a, ...patch })),
    [],
  );

  // Validation and the resolved intake come from Rust (no rules duplicated here).
  useEffect(() => {
    let live = true;
    ipc
      .intakeValidate(answers, start.defaults)
      .then((c) => live && setCheck(c))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [answers, start.defaults]);

  const template = check?.template ?? "rust";
  const errorFor = (id: string) => check?.errors.find((e) => e.id === id)?.message;
  const firstBad = useMemo(
    () => questions.findIndex((q) => check?.errors.some((e) => e.id === q.id)),
    [questions, check],
  );

  const create = useCallback(async () => {
    setPhase({ kind: "creating" });
    try {
      const report = await ipc.initProject(start.path, answers, start.defaults, gitInit);
      setLines([]);
      setPhase({ kind: "checking", report });
      const g12 = await ipc.initCheck(start.path);
      setPhase({ kind: "done", report, g12 });
    } catch (e) {
      setPhase({ kind: "failed", message: errorMessage(e) });
    }
  }, [start, answers, gitInit]);

  const rerun = async (report: InitReport) => {
    setLines([]);
    setPhase({ kind: "checking", report });
    try {
      const g12 = await ipc.initCheck(start.path);
      setPhase({ kind: "done", report, g12 });
    } catch (e) {
      setPhase({ kind: "failed", message: errorMessage(e) });
    }
  };

  useEffect(() => {
    const un = onInitOutput((l) => setLines((prev) => [...prev, l].slice(-2000)));
    return () => {
      un.then((f) => f()).catch(() => {});
    };
  }, []);

  const step = phase.kind === "ask" ? phase.step : null;
  const leave = (to: Phase) => {
    if (step !== null) setVisited((v) => new Set(v).add(step));
    setPhase(to);
  };
  // Each step starts with its control focused: the chosen option, else the first field.
  const answerRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const root = answerRef.current;
    if (step === null || !root) return;
    const target =
      root.querySelector<HTMLElement>('[role="radio"][aria-checked="true"]') ??
      root.querySelector<HTMLElement>("input, textarea, [role='radio'], button");
    target?.focus();
  }, [step]);
  const q = step !== null ? questions[step] : undefined;
  const stepError =
    q && answered(q.id, answers) ? errorFor(q.id) : q?.required ? errorFor(q.id) : undefined;
  const next = () => {
    if (step === null) return;
    if (q?.required && errorFor(q.id)) return;
    leave(step + 1 < total ? { kind: "ask", step: step + 1 } : { kind: "summary" });
  };
  const finish = () => {
    if (firstBad >= 0) {
      leave({ kind: "ask", step: firstBad });
      pushToast("warning", `Answer ${questions[firstBad]?.label ?? "the marked question"} first.`);
    } else leave({ kind: "summary" });
  };

  // ⏎ next, ⌘⏎ finish / create, esc back.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const name = keyName(e);
      if (name === "mod+Enter") {
        e.preventDefault();
        if (phase.kind === "ask") finish();
        else if (phase.kind === "summary" && check?.intake) void create();
      } else if (
        name === "Enter" &&
        phase.kind === "ask" &&
        !(e.target instanceof HTMLButtonElement)
      ) {
        e.preventDefault();
        next();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const title =
    phase.kind === "ask"
      ? `New project · ${phase.step + 1} of ${total}`
      : phase.kind === "summary"
        ? "New project · Summary"
        : phase.kind === "creating" || phase.kind === "checking"
          ? "New project · Creating"
          : phase.kind === "done"
            ? "New project · Ready"
            : "New project · Failed";

  return (
    <div className="wiz" role="region" aria-label="New project">
      <div className="pane-title wiz-title">
        <h1>{title}</h1>
        <TitleMeta cells={[homePath(start.path)]} />
      </div>
      <div className="wiz-body">
        <ol className="wiz-rail" aria-label="Questions">
          {questions.map((x, i) => {
            const current = step === i;
            const ok = !errorFor(x.id);
            // Answered, or a required question whose default applies (name, languages).
            const done =
              ok && (answered(x.id, answers) || (x.required && !!defaultText(x, start, template)));
            const bad = !ok && !current && (answered(x.id, answers) || visited.has(i));
            return (
              <li key={x.id}>
                <button
                  className={`wiz-rail-row${current ? " wiz-rail-current" : ""}`}
                  aria-current={current ? "step" : undefined}
                  disabled={phase.kind !== "ask" && phase.kind !== "summary"}
                  onClick={() => leave({ kind: "ask", step: i })}
                >
                  <StatusIcon
                    status={
                      bad ? "failed" : current ? "current" : done ? "approved" : "not-started"
                    }
                    size={12}
                    label=""
                  />
                  <span className="wiz-rail-label">{x.label}</span>
                  {!x.required && !done && <span className="wiz-rail-opt mono">opt</span>}
                </button>
              </li>
            );
          })}
        </ol>
        <section className="wiz-main">
          {phase.kind === "ask" && q && (
            <>
              <div className="wiz-q-head">
                <span className="mono faint">{q.id}</span>
                <h2 className="wiz-q" id="wiz-question">
                  {q.question}
                </h2>
                {!q.required && <span className="badge badge-neutral">Optional</span>}
              </div>
              <div className="wiz-answer" ref={answerRef}>
                <Question
                  key={q.id}
                  q={q}
                  start={start}
                  answers={answers}
                  set={set}
                  template={template}
                />
              </div>
              <p className="wiz-drives muted small">
                <span className="wiz-drives-label">Drives</span> {q.drives}
              </p>
              {!answered(q.id, answers) && defaultText(q, start, template) && (
                <p className="wiz-default small">
                  Default: <span className="mono">{defaultText(q, start, template)}</span> ·{" "}
                  <Kbd shortcut="Tab" /> accepts it
                  {q.required ? "." : ", or leave it to record an assumption."}
                </p>
              )}
              {stepError && (
                <p className="setting-error" role="alert">
                  <StatusIcon status="failed" size={12} label="" />
                  {stepError}
                </p>
              )}
            </>
          )}
          {phase.kind === "summary" &&
            (check?.intake ? (
              <Summary
                start={start}
                intake={check.intake}
                gitInit={gitInit}
                setGitInit={setGitInit}
              />
            ) : (
              <p className="setting-error" role="alert">
                Some answers are not valid yet; they are marked in the list.
              </p>
            ))}
          {(phase.kind === "creating" || phase.kind === "checking" || phase.kind === "done") && (
            <div className="wiz-run">
              <ul className="wiz-run-steps">
                <li>
                  <StatusIcon
                    status={phase.kind === "creating" ? "progress" : "approved"}
                    size={14}
                    label=""
                  />
                  {phase.kind === "creating"
                    ? "Writing the project files…"
                    : `Wrote ${phase.report.written.length} files${phase.report.kept.length ? `, kept ${phase.report.kept.length} that existed` : ""}`}
                </li>
                {phase.kind !== "creating" && (
                  <li>
                    <StatusIcon
                      status={phase.report.git.committed ? "approved" : "open"}
                      size={14}
                      label=""
                    />
                    {phase.report.git.committed
                      ? `Committed “qboot init”${phase.report.git.initialised ? " in a new git repository" : ""}`
                      : `No commit: ${phase.report.git.note ?? "git is not set up"}`}
                  </li>
                )}
                {phase.kind !== "creating" && (
                  <li>
                    <StatusIcon
                      status={
                        phase.kind === "checking"
                          ? "progress"
                          : phase.g12.passed
                            ? "approved"
                            : "failed"
                      }
                      size={14}
                      label=""
                    />
                    {phase.kind === "checking"
                      ? "G12 · running scripts/check.sh in a scratch workspace…"
                      : `G12 · ${phase.g12.summary}`}
                  </li>
                )}
              </ul>
              {phase.kind !== "creating" && (
                <OutputPanel lines={lines} running={phase.kind === "checking"} />
              )}
              {phase.kind === "done" && !phase.g12.passed && (
                <ul className="gate-items wiz-g12-items">
                  {phase.g12.items.map((it, i) => (
                    <li key={i}>
                      <StatusIcon
                        status={it.severity === "error" ? "failed" : "open"}
                        size={11}
                        label={it.severity}
                      />
                      <span className={it.severity === "warning" ? "mono small" : undefined}>
                        {it.message}
                      </span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}
          {phase.kind === "failed" && (
            <p className="setting-error" role="alert">
              <StatusIcon status="failed" size={12} label="" />
              {phase.message}
            </p>
          )}
        </section>
      </div>
      <footer className="wiz-footer">
        {(phase.kind === "ask" || phase.kind === "summary") && (
          <>
            <button className="button button-ghost" onClick={closeWizard}>
              Cancel
            </button>
            <span className="wiz-spacer" />
            <button
              className="button"
              disabled={phase.kind === "ask" && phase.step === 0}
              onClick={() =>
                setPhase(
                  phase.kind === "summary"
                    ? { kind: "ask", step: total - 1 }
                    : { kind: "ask", step: Math.max(0, phase.step - 1) },
                )
              }
            >
              Back
            </button>
            {phase.kind === "ask" && (
              <button className="button" onClick={next}>
                Next <Kbd shortcut="Enter" />
              </button>
            )}
            {phase.kind === "ask" ? (
              <button className="button button-primary" onClick={finish}>
                Finish <Kbd shortcut="mod+Enter" />
              </button>
            ) : (
              <button
                className="button button-primary"
                disabled={!check?.intake}
                onClick={() => void create()}
              >
                Create project <Kbd shortcut="mod+Enter" />
              </button>
            )}
          </>
        )}
        {phase.kind === "checking" && (
          <>
            <span className="wiz-spacer" />
            <button className="button" onClick={() => ipc.initCheckCancel().catch(() => {})}>
              Stop the check
            </button>
          </>
        )}
        {phase.kind === "done" && (
          <>
            <span className={`small${phase.g12.passed ? " muted" : " tone-critical"}`}>
              {phase.g12.passed
                ? "The skeleton builds. Start with the vision interview."
                : "The project was created, but its checks fail. Fix them or adjust [checks] in qboot.toml."}
            </span>
            <span className="wiz-spacer" />
            {!phase.g12.passed && (
              <button className="button" onClick={() => void rerun(phase.report)}>
                Run the check again
              </button>
            )}
            <button
              className="button button-primary"
              onClick={() => {
                ipc.openProject(start.path).catch((e) => pushToast("critical", errorMessage(e)));
                closeWizard();
              }}
            >
              Open project <Kbd shortcut="Enter" />
            </button>
          </>
        )}
        {phase.kind === "failed" && (
          <>
            <span className="wiz-spacer" />
            <button className="button" onClick={closeWizard}>
              Close
            </button>
            <button className="button button-primary" onClick={() => setPhase({ kind: "summary" })}>
              Back to summary
            </button>
          </>
        )}
      </footer>
    </div>
  );
}
