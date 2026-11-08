// Typed IPC to the Rust side (spec/01 §3.2). The front end reaches files,
// network and the model only through these calls.

import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

import type {
  Boot,
  SourceCursor,
  SourceSelection,
  SourceServiceView,
  DocumentSource,
  CallList,
  CallDetail,
  DiagramExport,
  StoryView,
  Command,
  ContextTarget,
  DiagramView,
  DocumentView,
  Layer,
  DoctorCheck,
  GateReport,
  InitOutput,
  InitReport,
  InitStart,
  IntakeAnswers,
  IntakeCheck,
  IntakeDefaults,
  DoctorReport,
  LogLevel,
  MenuAction,
  Event as EngineEvent,
  FileView,
  IpcError,
  ModelStatus,
  Outcome,
  PaneWidths,
  ProjectPeek,
  ProjectView,
  SettingValue,
  SettingsView,
  RestorationSelection,
} from "./bindings.gen";

export const inTauri = (): boolean => isTauri();

export const ipc = {
  boot: () => invoke<Boot>("boot"),
  frontendReady: () => invoke<null>("frontend_ready"),
  openDemo: () => invoke<null>("open_demo"),
  setPaneWidths: (panes: PaneWidths) => invoke<null>("set_pane_widths", { panes }),
  setZoom: (factor: number) => invoke<null>("set_zoom", { factor }),
  closeWindow: () => invoke<null>("close_window"),
  quitApp: () => invoke<null>("quit_app"),
  openLogFolder: () => invoke<null>("open_log_folder"),
  log: (level: LogLevel, message: string) => invoke<null>("log_frontend", { level, message }),
  modelStatus: () => invoke<ModelStatus>("model_status"),
  settingsGet: () => invoke<SettingsView>("settings_get"),
  settingsSet: (key: string, value: SettingValue) =>
    invoke<SettingsView>("settings_set", { key, value }),
  doctorRun: () => invoke<DoctorReport>("doctor_run"),
  doctorCancel: () => invoke<null>("doctor_cancel"),
  // Project windows (spec/01 §3.2): the engine runs commands; files come back as views.
  run: (command: Command) => invoke<Outcome>("project_run", { command }),
  viewFile: (path: string) => invoke<FileView>("project_view", { path }),
  sources: (cursor: SourceCursor | null = null) =>
    invoke<SourceServiceView>("project_sources", { cursor }),
  source: (selection: SourceSelection, before: number | null = null) =>
    invoke<DocumentSource>("project_source", { selection, before }),
  sourcePath: (path: string) => invoke<DocumentSource>("project_source_path", { path }),
  refreshSources: () => invoke<null>("project_refresh_sources"),
  extractSource: (selection: SourceSelection) =>
    invoke<null>("project_extract_source", { selection }),
  cancelSourceExtraction: () => invoke<null>("project_cancel_source_extraction"),
  diagram: (layer: Layer, name: string) => invoke<DiagramView>("project_diagram", { layer, name }),
  story: (id: string) => invoke<StoryView>("project_story", { id }),
  calls: () => invoke<CallList>("project_calls"),
  call: (file: string) => invoke<CallDetail>("project_call", { file }),
  exportCall: (file: string) => invoke<string | null>("project_export_call", { file }),
  exportDiagrams: () => invoke<DiagramExport | null>("project_export_diagrams"),
  document: (path: string) => invoke<DocumentView>("project_document", { path }),
  openInEditor: (path: string, line?: number) =>
    invoke<null>("project_open_in_editor", { path, line: line ?? null }),
  reveal: (path?: string) => invoke<null>("project_reveal", { path: path ?? null }),
  openProject: (path: string) => invoke<null>("open_project_path", { path }),
  openFolder: () => invoke<null>("open_folder"),
  chooseRestoration: () => invoke<RestorationSelection | null>("choose_restoration"),
  restorationSupported: () => invoke<boolean>("restoration_supported"),
  refreshRestoration: (path: string) =>
    invoke<RestorationSelection>("refresh_restoration", { path }),
  applyRestoration: (path: string, previewId: string) =>
    invoke<null>("apply_restoration", { path, previewId }),
  recentProjects: () => invoke<ProjectPeek[]>("recent_projects"),
  removeRecent: (path: string) => invoke<ProjectPeek[]>("remove_recent", { path }),
  contextMenu: (target: ContextTarget, path: string) =>
    invoke<null>("show_context_menu", { target, path }),
  // Init (spec/12 M4).
  newProject: () => invoke<null>("new_project"),
  initStart: (path: string) => invoke<InitStart>("init_start", { path }),
  intakeValidate: (answers: IntakeAnswers, defaults: IntakeDefaults) =>
    invoke<IntakeCheck>("intake_validate", { answers, defaults }),
  initProject: (path: string, answers: IntakeAnswers, defaults: IntakeDefaults, gitInit: boolean) =>
    invoke<InitReport>("init_project", { path, answers, defaults, gitInit }),
  initCheck: (path: string) => invoke<GateReport>("init_check", { path }),
  initCheckCancel: () => invoke<null>("init_check_cancel"),
};

/** Error shape of every command (spec/01 §4). */
export function errorMessage(e: unknown): string {
  if (typeof e === "object" && e !== null && "message" in e) return String(e.message);
  return String(e);
}

export function onMenu(handler: (action: MenuAction) => void): Promise<UnlistenFn> {
  return listen<MenuAction>("menu", (e) => handler(e.payload));
}

export function onNotificationScreen(
  handler: (screen: import("./bindings.gen").NotificationScreen) => void,
): Promise<UnlistenFn> {
  return listen<import("./bindings.gen").NotificationScreen>("notification_screen", (e) =>
    handler(e.payload),
  );
}

export function onModelStatus(handler: (status: ModelStatus) => void): Promise<UnlistenFn> {
  return listen<ModelStatus>("model_status", (e) => handler(e.payload));
}

export function onSettingsChanged(handler: (view: SettingsView) => void): Promise<UnlistenFn> {
  return listen<SettingsView>("settings_changed", (e) => handler(e.payload));
}

export function onDoctorCheck(handler: (check: DoctorCheck) => void): Promise<UnlistenFn> {
  return listen<DoctorCheck>("doctor_check", (e) => handler(e.payload));
}

export function onEngine(handler: (event: EngineEvent) => void): Promise<UnlistenFn> {
  return listen<EngineEvent>("engine", (e) => handler(e.payload));
}

export function onSourceServiceChanged(handler: () => void): Promise<UnlistenFn> {
  return listen<null>("source_service_changed", handler);
}

export function onSnapshot(handler: (view: ProjectView) => void): Promise<UnlistenFn> {
  return listen<ProjectView>("snapshot", (e) => handler(e.payload));
}

export function onCopyText(handler: (text: string) => void): Promise<UnlistenFn> {
  return listen<string>("copy_text", (e) => handler(e.payload));
}

export function onAppError(handler: (error: IpcError) => void): Promise<UnlistenFn> {
  return listen<IpcError>("app_error", (e) => handler(e.payload));
}

export function onRecentChanged(handler: (recent: ProjectPeek[]) => void): Promise<UnlistenFn> {
  return listen<ProjectPeek[]>("recent_changed", (e) => handler(e.payload));
}

export function onInitStart(handler: (start: InitStart) => void): Promise<UnlistenFn> {
  return listen<InitStart>("init_start", (e) => handler(e.payload));
}

export function onInitOutput(handler: (line: InitOutput) => void): Promise<UnlistenFn> {
  return listen<InitOutput>("init_output", (e) => handler(e.payload));
}

/** Rust offers to create a project in a folder that is not one, or to open one that is. */
export function onOffer(
  handler: (kind: "init" | "open", path: string) => void,
): Promise<UnlistenFn[]> {
  return Promise.all([
    listen<string>("offer_init", (e) => handler("init", e.payload)),
    listen<string>("offer_open", (e) => handler("open", e.payload)),
  ]);
}

/** Confirm before the window closes (red button); `confirm` decides. */
export async function onCloseRequested(shouldBlock: () => boolean, block: () => void) {
  if (!inTauri()) return () => {};
  return getCurrentWindow().onCloseRequested((event) => {
    if (shouldBlock()) {
      event.preventDefault();
      block();
    }
  });
}

/** Forward front-end errors to the Rust log (spec/01 §4). */
export function forwardErrors(): void {
  const send = (level: LogLevel, message: string) => {
    ipc.log(level, message).catch(() => {});
  };
  window.addEventListener("error", (e) =>
    send("error", `${e.message} at ${e.filename}:${e.lineno}`),
  );
  window.addEventListener("unhandledrejection", (e) =>
    send("error", `unhandled rejection: ${String(e.reason)}`),
  );
  const original = console.error.bind(console);
  console.error = (...args: unknown[]) => {
    original(...args);
    send("error", args.map(String).join(" "));
  };
}
