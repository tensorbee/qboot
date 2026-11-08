// Mocked IPC for running the front end in a plain browser: `pnpm -C app dev`
// and the Playwright tests (spec/01 §3.3, spec/13 §2). Never included in the
// production bundle (imported only when MODE !== "production").
//
// Query parameters:
// - `window=welcome|demo`, `bootDelay=ms`
// - `model=online|offline|unknown` (default online): the header pill
// - `doctor=pass|fail|hang` (default pass): Doctor's run; `hang` stops on check 3
// - `init=1` (welcome): opens the init wizard; `g12=fail|hang` (default pass)
// - `project=broken|stale|locked`: the demo with a parse error, after an upstream
//   change, or open read-only in another qboot (fixtures from Rust)
// - `project=started|interview|answered|analysed|escalated`: a pilot project in the
//   vision interview (fixtures from real engine runs on the mock model)
// - `project=playback-empty|playback|redrawn`: vision playback before drawing,
//   after the first drawing, and after a correction and a redraw
// - `project=drafting|approved`: the vision document in review (findings, an
//   untraced hand edit), and vision approved; `approval=pass` makes the
//   approval gates pass (default: G5 fails on the hand edit)
// - `call=hang|retry` (default: completes): what a mocked model call does

import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { sourceMock } from "./sourceMock";

import type {
  Boot,
  CheckId,
  DiagramView,
  DoctorCheck,
  DoctorReport,
  MenuAction,
  ModelStatus,
  FileView,
  GateReport,
  Intake,
  IntakeAnswers,
  IntakeCheck,
  Outcome,
  ProjectView,
  QuestionCard,
  SettingValue,
  SettingsView,
} from "./bindings.gen";
import {
  sourcesBoot,
  sourceProjects,
  callList,
  callDetails,
  sprintPlannedBoot,
  sprintProposedBoot,
  sprintStaleProposalBoot,
  sprintReadyBoot,
  backlogBoot,
  backlogStories,
  approvalFail,
  approvalPass,
  approvedBoot,
  brokenBoot,
  brokenFile,
  defaultSettings,
  demoBoot,
  demoCheck,
  demoFiles,
  doctorChecks,
  draftDocument,
  draftReviewBoot,
  initReport,
  initStart,
  interviewAnalysedBoot,
  interviewAnsweredBoot,
  interviewBoot,
  interviewStartBoot,
  escalatedBoot,
  lockedBoot,
  playbackBoot,
  playbackDiagram,
  playbackEmptyBoot,
  playbackFirstDiagram,
  playbackRedrawnBoot,
  roundSummary,
  diagramGallery,
  recentProjects,
  staleArchitecture,
  staleBoot,
  staleCheck,
  welcomeBoot,
} from "./fixtures.gen";

export interface MockLog {
  calls: { cmd: string; args: unknown }[];
}

declare global {
  interface Window {
    __qbootMock?: MockLog & {
      menu: (action: MenuAction) => Promise<void>;
      emit: (event: string, payload: unknown) => Promise<void>;
      /** Open a file as a sidebar click would. */
      open: (path: string) => Promise<void>;
      /** Start the init wizard with the fixture folder. */
      init: () => Promise<void>;
      /** Apply a real-core source observation and emit its refetch event. */
      sources: (stage: string) => Promise<void>;
      /** A settings file changed outside qboot: the field's saved value changes. */
      externalSetting: (key: string, value: SettingValue) => Promise<void>;
    };
  }
}

const MODEL = "qwen3.8:27b";

function status(kind: string | null): ModelStatus {
  const base = {
    name: MODEL,
    baseUrl: "http://127.0.0.1:11434/v1",
    contextTokens: 32768,
    tokensPerSecond: 12,
  };
  switch (kind) {
    case "offline":
      return {
        ...base,
        health: "offline",
        detail: "no server at http://127.0.0.1:11434/v1 — run Doctor",
      };
    case "unknown":
      return { ...base, health: "unknown", tokensPerSecond: null, detail: "checking…" };
    default:
      return { ...base, health: "online", detail: `${MODEL} at http://127.0.0.1:11434/v1` };
  }
}

const PASS: Record<CheckId, [string, number]> = {
  reachable: ["Ollama 0.40.11 at 127.0.0.1:11434", 14],
  model: [MODEL, 2],
  response: ["first token 1.7 s · 12 tok/s", 2310],
  structured_output: ["native (JSON schema enforced by the server)", 1840],
  reasoning: ["separate field (kept out of the output)", 0],
  context: ["32,768 served by Ollama ≥ 32,768 configured", 6],
  tokenize: ["estimated (Ollama has no /tokenize)", 3],
};

function doctorCheck(id: CheckId, outcome: string | null): DoctorCheck {
  const title = doctorChecks.find((c) => c.id === id)?.title ?? id;
  const [detail, elapsedMs] = PASS[id];
  const check: DoctorCheck = {
    id,
    title,
    status: "pass",
    detail,
    fix: null,
    elapsedMs,
    apply: null,
  };
  if (id === "tokenize") return { ...check, status: "warn" };
  if (outcome !== "fail") return check;
  if (id === "context")
    return {
      ...check,
      status: "fail",
      detail: "Ollama serves 32,768 tokens; 65,536 are configured",
      fix: "Set Context to 32768 in Settings › Model, or restart Ollama with OLLAMA_CONTEXT_LENGTH=65536.",
      apply: { key: "model.context_tokens", value: 32768, label: "Use 32,768" },
    };
  return check;
}

/** Minimal validation mirroring the Rust rules, for the inline-error snapshot. */
function validate(view: SettingsView, key: string, value: SettingValue): string | null {
  const field = view.fields.find((f) => f.key === key);
  if (!field) return `unknown setting \`${key}\``;
  const k = field.kind;
  if ((k.type === "integer" || k.type === "float") && typeof value === "number") {
    const whole = k.type === "integer" && !Number.isInteger(value);
    if (whole || value < k.min || value > k.max)
      return `${value} is not valid: expected ${k.type === "integer" ? "a whole number" : "a number"} from ${k.min} to ${k.max}`;
  }
  if (k.type === "choice" && !k.options.some((o) => o.value === String(value)))
    return `"${String(value)}" is not valid: expected one of ${k.options.map((o) => `"${o.value}"`).join(", ")}`;
  return null;
}

/** Mock of the Rust intake check: required answers and defaults only (spec/11 §3). */
function intakeCheck(a: IntakeAnswers): IntakeCheck {
  const d = initStart.defaults;
  const langs = a.languages.length ? a.languages : d.languages;
  const template = langs.includes("rust")
    ? "rust"
    : langs.some((l) => ["typescript", "react"].includes(l))
      ? "typescript"
      : langs.includes("python")
        ? "python"
        : "generic";
  const errors = [
    !a.purpose?.trim() && { id: "I2", message: "A one-sentence purpose is required." },
    !a.users.some((u) => u.trim()) && { id: "I3", message: "Name at least one role." },
    !a.projectType && { id: "I4", message: "Choose a project type." },
  ].filter((e): e is { id: string; message: string } => !!e);
  const defaulted: string[] = [];
  const pick = <T>(id: string, v: T | null, fallback: T): T => {
    if (v === null || v === "") {
      defaulted.push(id);
      return fallback;
    }
    return v;
  };
  const checks = d.checks.find(([t]) => t === template)?.[1] ?? {
    build: "",
    test: "",
    lint: "",
    fmt: "",
  };
  const intake: Intake = {
    name: a.name ?? d.name,
    purpose: a.purpose ?? "",
    users: a.users.filter((u) => u.trim()),
    projectType: a.projectType ?? "",
    languages: langs,
    runsOn: pick("I6", a.runsOn, d.runsOn),
    dataStores: pick("I7", a.dataStores, d.dataStores),
    sensitiveData: pick("I8", a.sensitiveData, d.sensitiveData),
    externalSystems: pick("I9", a.externalSystems, []),
    constraints: pick("I10", a.constraints, ""),
    checks: pick("I11", a.checks, checks),
    baseUrl: pick("I12", a.baseUrl, d.baseUrl),
    model: a.model ?? d.model,
    contextTokens: pick("I13", a.contextTokens, d.contextTokens),
    maxTaskLines: pick("I14", a.maxTaskLines, d.maxTaskLines),
    sprintTasks: pick("I15", a.sprintTasks, d.sprintTasks),
    batchSize: pick("I16", a.batchSize, d.batchSize),
    template,
    defaulted,
  };
  return { errors, template, intake: errors.length ? null : intake };
}

const G12_LINES: [string, string][] = [
  ["stdout", "== build =="],
  ["stderr", "   Compiling pilot-app-core v0.1.0 (crates/pilot-app-core)"],
  ["stderr", "   Compiling pilot-app v0.1.0 (crates/pilot-app)"],
  ["stderr", "    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.41s"],
  ["stdout", "== test =="],
  ["stdout", "running 1 test"],
  ["stdout", "test tests::greets_the_project ... ok"],
  ["stdout", "test result: ok. 1 passed; 0 failed"],
  ["stdout", "== lint =="],
  ["stderr", "    Checking pilot-app-core v0.1.0"],
  ["stderr", "    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.88s"],
  ["stdout", "== fmt =="],
];

const G12_PASS: GateReport = {
  gate: "G12",
  title: "Skeleton builds",
  passed: true,
  summary: "scripts/check.sh passed in 6.2 s",
  items: [],
};

const G12_FAIL: GateReport = {
  gate: "G12",
  title: "Skeleton builds",
  passed: false,
  summary: "`fmt` failed",
  items: [
    { severity: "error", message: "`fmt` failed (exit 1) after 6.4 s", location: null },
    { severity: "warning", message: "Diff in crates/pilot-app/src/main.rs:3:", location: null },
    { severity: "warning", message: '-    println!("{}",greeting());', location: null },
    { severity: "warning", message: '+    println!("{}", greeting());', location: null },
  ],
};

const INTERVIEW_BOOTS: Record<string, Boot> = {
  started: interviewStartBoot,
  interview: interviewBoot,
  answered: interviewAnsweredBoot,
  analysed: interviewAnalysedBoot,
  escalated: escalatedBoot,
  "playback-empty": playbackEmptyBoot,
  playback: playbackBoot,
  redrawn: playbackRedrawnBoot,
  drafting: draftReviewBoot,
  approved: approvedBoot,
  backlog: backlogBoot,
};

/** What the interviewer streams in a mocked call (the start of a batch). */
const STREAM = `{
  "questions": [
    {
      "key": "tmp:1",
      "category": "actors",
      "question": "Who sends invitations to pilot users?",
      "why": "Decides who needs an account and what they can do.",
      "proposed_default": "Only the pilot coordinator.",
      "options": ["Only the pilot coordinator.", "Coordinators and team managers."],
      "blocks": [],
      "priority": 1
    },
    {
      "key": "tmp:2",
      "category": "goals",
      "question": "What must the coordinator see at a glance?",`;

const kindOf = (answer: string): QuestionCard["answerKind"] => {
  const a = answer.trim().toLowerCase();
  if (!a) return "unanswered";
  if (a === "default") return "default";
  if (a === "skip") return "skip";
  return a.startsWith("option:") ? "option" : "free";
};

export function installMockIpc(): void {
  const params = new URLSearchParams(location.search);
  const model = status(params.get("model"));
  const variant = params.get("project");
  const sourceService = sourceMock(params);
  const g12Mode = params.get("g12");
  const callMode = params.get("call");
  let restoreRevision = 1;
  let restoreApplied = false;
  const restorePreview = (): import("./bindings.gen").RestorationSelection => ({
    path: "/projects/copied-onboarding",
    preview: {
      id: String(restoreRevision).repeat(64),
      resuming: !restoreApplied && params.get("restore") === "resume",
      actions:
        params.get("restore") === "clean" || restoreApplied
          ? []
          : [
              {
                path: ".qboot/knowledge/objects/" + "a".repeat(64),
                directory: false,
                fromMode: 0o644,
                toMode: 0o600,
                reason: "Keep the verified saved question record private",
              },
              {
                path: ".qboot/knowledge/receipts",
                directory: true,
                fromMode: null,
                toMode: 0o700,
                reason: "Saved history confirms this required folder has no missing records",
              },
            ],
    },
  });
  const base =
    variant === "sources"
      ? sourcesBoot
      : params.get("window") === "welcome"
        ? welcomeBoot
        : variant && INTERVIEW_BOOTS[variant]
          ? INTERVIEW_BOOTS[variant]
          : variant === "broken"
            ? brokenBoot
            : variant === "sprint-stale-proposal"
              ? sprintStaleProposalBoot
              : variant === "sprint-proposed"
                ? sprintProposedBoot
                : variant === "sprint-planned"
                  ? sprintPlannedBoot
                  : variant === "sprint-ready"
                    ? sprintReadyBoot
                    : variant === "stale"
                      ? staleBoot
                      : variant === "locked"
                        ? lockedBoot
                        : demoBoot;
  const boot: Boot = structuredClone({ ...base, model });
  const sourceProject = sourceProjects[params.get("sourceState") ?? "before"];
  if (variant === "sources" && sourceProject) boot.project = structuredClone(sourceProject);
  if (variant === "sources" && params.get("sourceState") === "retained") boot.readOnly = true;
  const check: Outcome = variant === "stale" || variant === "locked" ? staleCheck : demoCheck;
  let recent = structuredClone(recentProjects);

  function view(path: string): FileView | Promise<never> {
    if (variant === "sources") return sourceService.viewFile(path);
    if (variant === "broken" && path === brokenFile.path) return brokenFile;
    if ((variant === "stale" || variant === "locked") && path === staleArchitecture.path)
      return staleArchitecture;
    const v = demoFiles[path];
    if (v) return v;
    return Promise.reject({ code: "store.io", message: `${path}: not in the mock fixtures` });
  }

  /** Recheck in the mock: the stale layer moves to review in a new snapshot. */
  async function recheck(layer: string) {
    const project = boot.project;
    if (!project) return;
    const next: ProjectView = {
      ...project,
      project: {
        ...project.project,
        version: project.project.version + 1,
        layers: project.project.layers.map((l) =>
          l.layer === layer ? { ...l, state: "review", impact: [] } : l,
        ),
      },
    };
    boot.project = next;
    await emit("engine", { type: "state_changed", layer, from: "stale", to: "review" });
    await emit("snapshot", next);
  }
  /** Replace the project with a newer snapshot, as Rust pushes one. */
  async function push(next: ProjectView) {
    const version = (boot.project?.project.version ?? 0) + 1;
    boot.project = { ...next, project: { ...next.project, version } };
    await emit("snapshot", boot.project);
  }

  async function setAnswer(qid: string, answer: string): Promise<Outcome> {
    const project = boot.project;
    const interview = project?.project.interview;
    if (!project || !interview) return { type: "done" };
    const questions = interview.questions.map((q) =>
      q.id === qid ? { ...q, answer, answerKind: kindOf(answer), answerProblem: null } : q,
    );
    await push({
      ...project,
      project: {
        ...project.project,
        interview: {
          ...interview,
          questions,
          allAnswered: questions.every((q) => q.answerKind !== "unanswered"),
        },
      },
    });
    return { type: "done" };
  }

  /** A model call: started, streamed tokens, then finished (or a retry, or a hang). */
  async function modelCall(role: string, artifact: string): Promise<boolean> {
    const callId = "01JBQ7Z00000000000000MOCK01";
    const progress = { runId: "mock", artifact, attempt: 1, maxAttempts: 4, failing: 0 };
    await emit("engine", { type: "review", progress: { ...progress, state: "author" } });
    await emit("engine", {
      type: "model",
      activity: { type: "started", callId, role, estPromptTokens: 6120, budget: 16588 },
    });
    const tokens = async (text: string) => {
      for (let i = 0; i < text.length; i += 48)
        await emit("engine", {
          type: "model",
          activity: { type: "token", callId, text: text.slice(i, i + 48), inReasoning: false },
        });
    };
    await tokens(STREAM);
    if (callMode === "retry") {
      await emit("engine", {
        type: "model",
        activity: {
          type: "retry",
          callId,
          attempt: 2,
          reason: "model.schema_invalid: /questions/2/options: has more than 6 items",
        },
      });
      await tokens(STREAM.slice(0, 120));
    }
    if (callMode === "hang" || callMode === "retry") return new Promise(() => {});
    await emit("engine", {
      type: "model",
      activity: {
        type: "finished",
        callId,
        promptTokens: 6120,
        completionTokens: 812,
        estimated: false,
        elapsedMs: 41200,
      },
    });
    await emit("engine", { type: "review", progress: { ...progress, state: "accept" } });
    return true;
  }

  async function runRound(): Promise<Outcome> {
    await modelCall("interviewer", "docs/interview/vision/round-01.md");
    // A fresh round: the fixture's questions, none answered yet.
    const view = interviewBoot.project;
    const interview = view?.project.interview;
    if (view && interview)
      await push({
        ...view,
        project: {
          ...view.project,
          interview: {
            ...interview,
            allAnswered: false,
            questions: interview.questions.map((q) => ({
              ...q,
              answer: "",
              answerKind: "unanswered" as const,
              answerProblem: null,
            })),
          },
        },
      });
    const questions = interviewBoot.project?.project.interview?.questions.map((q) => q.id) ?? [];
    return { type: "round", round: 1, questions };
  }

  // `kinds=1`: the playback screen shows the gallery's small fixtures, one per kind.
  const kinds = params.get("kinds") === "1";
  if (kinds && boot.project?.project.playback) {
    const pb = boot.project.project.playback;
    boot.project.project.playback = {
      ...pb,
      diagrams: diagramGallery
        .filter((d) => d.name.endsWith("-small"))
        .map((d) => ({
          name: d.name,
          kind: d.kind,
          title: d.scene.title,
          version: 1,
          openQuestions: [],
          openNotes: 0,
        })),
    };
  }
  const galleryView = (name: string): DiagramView | undefined => {
    const d = diagramGallery.find((x) => x.name === name);
    if (!d) return undefined;
    const elements = [
      ...new Set(d.scene.items.map((i) => i.element).filter((e): e is string => !!e)),
    ];
    return {
      name: d.name,
      version: 1,
      scene: d.scene,
      text: d.text,
      notes: [],
      changes: [],
      diffScene: null,
      previousVersion: null,
      tagText: {},
      elements: elements.map((element) => ({
        element,
        what: element.split(":")[0] ?? "",
        label: element,
        tags: [],
      })),
    };
  };

  /** The diagram view that goes with the current boot (v1, or v2 after a redraw). */
  let diagramView = variant === "redrawn" ? playbackDiagram : playbackFirstDiagram;

  async function drawDiagrams(redraw: boolean): Promise<Outcome> {
    await modelCall("playback", "docs/diagrams/vision");
    const next = redraw ? playbackRedrawnBoot : playbackBoot;
    diagramView = redraw ? playbackDiagram : playbackFirstDiagram;
    if (next.project) await push(next.project);
    return { type: "drawn", diagrams: ["context"], questions: redraw ? [] : ["Q-VIS-007"] };
  }

  const approvalMode = params.get("approval");

  async function draftDocs(): Promise<Outcome> {
    await modelCall("spec-writer", "docs/vision.md");
    if (draftReviewBoot.project) await push(draftReviewBoot.project);
    return { type: "drafted", documents: ["docs/vision.md"], questions: [] };
  }

  async function approveLayer(dryRun: boolean): Promise<Outcome> {
    const check = approvalMode === "pass" ? approvalPass : approvalFail;
    if (check.type !== "approval_check") return check;
    if (dryRun || !check.reports.every((r) => r.passed)) return { ...check, approved: false };
    if (approvedBoot.project) await push(approvedBoot.project);
    return { ...check, approved: true };
  }

  async function ingest(): Promise<Outcome> {
    await modelCall("answer-analyst", "docs/interview/vision/round-01.md#analysis");
    if (interviewAnalysedBoot.project) await push(interviewAnalysedBoot.project);
    return roundSummary;
  }

  const outcome = params.get("doctor");
  let settings: SettingsView = structuredClone(defaultSettings);
  // The demo uses browser storage in place of Rust's saved user config. Keep
  // this out of the production bundle, just like the rest of mocked IPC.
  const themeKey = "qboot.demo.theme";
  let savedTheme: string | null = null;
  try {
    savedTheme = localStorage.getItem(themeKey);
  } catch {
    // A sandboxed browser may deny storage. Reading defaults is still useful;
    // an attempted save below reports its failure through the normal IPC path.
  }
  if (
    savedTheme &&
    ["tensorbee-dark", "tensorbee-light", "high-contrast", "system"].includes(savedTheme)
  ) {
    settings.ui.theme = savedTheme;
    settings.fields = settings.fields.map((f) =>
      f.key === "ui.theme" ? { ...f, value: savedTheme, source: "user" } : f,
    );
    boot.ui.theme = savedTheme;
  }
  const log: MockLog = { calls: [] };
  const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

  // Like Rust: the pill is busy while Doctor runs.
  async function doctor(): Promise<DoctorReport> {
    await emit("model_status", { ...model, health: "busy", detail: "Doctor is running" });
    const checks: DoctorCheck[] = [];
    for (const [i, { id }] of doctorChecks.entries()) {
      const check = doctorCheck(id, outcome);
      await emit("doctor_check", { ...check, status: "running", detail: "", elapsedMs: 0 });
      if (outcome === "hang" && i === 2) return new Promise(() => {});
      await wait(20);
      await emit("doctor_check", check);
      checks.push(check);
    }
    await emit("model_status", model);
    return {
      checks,
      passed: !checks.some((c) => c.status === "fail"),
      server: "Ollama",
      serverVersion: "0.40.11",
      models: [MODEL],
      capabilitiesPath: "~/.config/qboot/capabilities/127.0.0.1-11434-qwen3.8_27b.toml",
    };
  }

  mockWindows(boot.window === "project" ? "project-demo" : "main");
  mockIPC(
    (cmd, args) => {
      log.calls.push({ cmd, args });
      switch (cmd) {
        case "boot": {
          // ?bootDelay=ms keeps the launch screen up for its visual test.
          const delay = Number(params.get("bootDelay") ?? 0);
          return delay > 0 ? wait(delay).then(() => boot) : boot;
        }
        case "model_status":
          return model;
        case "settings_get":
          return settings;
        case "settings_set": {
          const { key, value } = args as { key: string; value: SettingValue };
          const error = validate(settings, key, value);
          if (error) return Promise.reject({ code: "config.invalid", message: error });
          const ui = { ...settings.ui };
          if (key === "ui.theme") {
            localStorage.setItem(themeKey, String(value));
            ui.theme = String(value);
            boot.ui.theme = String(value);
          }
          if (key === "ui.font_scale") ui.fontScale = Number(value);
          if (key === "ui.reduced_motion")
            ui.reducedMotion = value === "true" ? "on" : value === "false" ? "off" : "system";
          if (key === "ui.show_reasoning") ui.showReasoning = value === true;
          if (key === "ui.editor") ui.editor = String(value);
          settings = {
            ...settings,
            ui,
            fields: settings.fields.map((f) =>
              f.key === key ? { ...f, value, source: "user" } : f,
            ),
          };
          return settings;
        }
        case "doctor_run":
          return doctor();
        case "project_view":
          return view((args as { path: string }).path);
        case "project_sources":
          return sourceService.sources(
            (args as { cursor: import("./bindings.gen").SourceCursor | null }).cursor,
          );
        case "project_source":
          return sourceService.source(
            (args as { selection: import("./bindings.gen").SourceSelection }).selection,
          );
        case "project_source_path":
          return sourceService.sourcePath((args as { path: string }).path);
        case "project_refresh_sources":
          return sourceService.refresh();
        case "project_extract_source":
          return sourceService.extract(
            (args as { selection: import("./bindings.gen").SourceSelection }).selection,
          );
        case "project_cancel_source_extraction":
          return sourceService.cancel();
        case "project_calls":
          return params.get("calls") === "empty"
            ? { calls: [], problems: [] }
            : params.get("calls") === "many"
              ? {
                  calls: Array.from({ length: 1000 }, (_, i) => ({
                    ...callList.calls[0],
                    id: `call-${i}`,
                    path: `call-${i}.json`,
                  })),
                  problems: [],
                }
              : callList;
        case "project_call":
          return callDetails[(args as { file: string }).file] ?? Object.values(callDetails)[0];
        case "project_export_call":
          return "/tmp/qboot-exported-scenario";
        case "project_export_diagrams":
          return { directory: "/tmp/qboot-diagrams", files: 3, unavailable: [] };
        case "project_diagram":
          return kinds ? galleryView((args as { name: string }).name) : diagramView;
        case "project_story":
          return backlogStories[(args as { id: string }).id];
        case "project_document":
          return draftDocument;
        case "project_run": {
          const command = (
            args as { command: { type: string; layer?: string; qid?: string; answer?: string } }
          ).command;
          if (command.type === "check") return check;
          if (
            command.type === "propose_sprint0" ||
            (command.type === "plan_sprint0" && !boot.project?.project.sprint0?.planned)
          ) {
            if (!sprintProposedBoot.project) throw new Error("Missing proposal fixture");
            return push(sprintProposedBoot.project).then(() => ({ type: "done" }));
          }
          if (command.type === "approve_sprint0") {
            if (!sprintPlannedBoot.project) throw new Error("Missing approved plan fixture");
            return push(sprintPlannedBoot.project).then(() => ({ type: "done" }));
          }
          if (command.type === "plan_sprint0" || command.type === "run_code_task") {
            const next = sprintReadyBoot.project;
            if (!next) throw new Error("Missing Sprint 0 fixture");
            return push(next).then(() => ({ type: "done" }));
          }
          if (command.type === "recheck" && command.layer)
            return recheck(command.layer).then(() => ({ type: "done" }));
          if (command.type === "set_answer" && command.qid)
            return setAnswer(command.qid, command.answer ?? "");
          if (command.type === "run_round") return runRound();
          if (command.type === "ingest_answers") return ingest();
          if (command.type === "playback") return drawDiagrams(false);
          if (command.type === "redraw") return drawDiagrams(true);
          if (command.type === "draft" || command.type === "redraft") return draftDocs();
          if (command.type === "approval_gates") return approveLayer(true);
          if (command.type === "approve") return approveLayer(false);
          if (command.type === "mark_diagram") {
            const c = command as unknown as { element: string; note: string };
            diagramView = {
              ...diagramView,
              notes: [
                ...diagramView.notes,
                {
                  element: c.element,
                  text: c.note,
                  created: "2026-10-27T09:30:00Z",
                  resolvedInVersion: 0,
                },
              ],
            };
            if (boot.project) return push(boot.project).then(() => ({ type: "done" }));
            return { type: "done" };
          }
          if (command.type === "start_layer" && interviewStartBoot.project)
            return push(interviewStartBoot.project).then(() => ({ type: "done" }));
          return { type: "done" };
        }
        case "restoration_supported":
          return params.get("restore") !== "unsupported";
        case "choose_restoration":
          if (params.get("restore") === "cancel") return null;
          if (params.get("restore") === "invalid")
            throw {
              message:
                "A retained project original is missing or changed. This copy cannot be restored.",
            };
          return restorePreview();
        case "refresh_restoration":
          restoreRevision++;
          return restorePreview();
        case "apply_restoration": {
          const { path, previewId } = args as { path: string; previewId: string };
          if (
            path !== "/projects/copied-onboarding" ||
            previewId !== String(restoreRevision).repeat(64)
          )
            throw { message: "This restoration preview is out of date." };
          if (params.get("restore") === "stale" && restoreRevision === 1)
            throw { message: "The project changed after this preview." };
          restoreApplied = true;
          return null;
        }
        case "recent_projects":
          return recent;
        case "init_start":
          return initStart;
        case "intake_validate":
          return intakeCheck((args as { answers: IntakeAnswers }).answers);
        case "init_project":
          return wait(30).then(() => initReport);
        case "init_check":
          return (async () => {
            const lines =
              g12Mode === "fail"
                ? [...G12_LINES, ["stdout", "Diff in crates/pilot-app/src/main.rs:3:"]]
                : G12_LINES;
            for (const [i, [stream, line]] of lines.entries()) {
              await emit("init_output", { stream, line });
              if (g12Mode === "hang" && i === 6) return new Promise(() => {});
            }
            return g12Mode === "fail" ? G12_FAIL : G12_PASS;
          })();
        case "remove_recent": {
          const { path } = args as { path: string };
          recent = recent.filter((r) => r.path !== path);
          return recent;
        }
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
  window.__qbootMock = {
    ...log,
    menu: (action) => emit("menu", action),
    emit: (event, payload) => emit(event, payload),
    open: (path) => import("../store/ui").then((m) => m.useUi.getState().showFile(path)),
    init: () => import("../store/ui").then((m) => m.useUi.getState().openInit(initStart)),
    sources: async (stage) => {
      await sourceService.change(stage);
      if (sourceProjects[stage]) await push(sourceProjects[stage]);
    },
    externalSetting: async (key, value) => {
      settings = {
        ...settings,
        fields: settings.fields.map((f) => (f.key === key ? { ...f, value, source: "user" } : f)),
      };
      await emit("settings_changed", settings);
    },
  };
}
