// UI state (spec/01 §3.3). Project state is only the snapshot from Rust (`boot`);
// everything here is presentation: focus, layout, overlays, toasts, drafts.

import { create } from "zustand";

import type {
  Boot,
  DiagramView,
  DocumentView,
  InitStart,
  Layer,
  ModelActivity,
  ModelStatus,
  Outcome,
  PaneWidths,
  Progress,
  ProjectView,
  RoundSummary,
  SettingsView,
  UiSettings,
} from "../ipc/bindings.gen";
import { inTauri, ipc } from "../ipc/client";
import type { LayoutMode } from "../lib/layout";
import { clamp } from "../lib/layout";
import { applyTheme, resolveTheme } from "../theme/theme";
import { LAYOUT, THEME_NAMES, type ThemeName, type ThemeSetting } from "../theme/tokens";

export type NavItem = "home" | Layer | "sprint0";
export type Region = "sidebar" | "main" | "composer" | "inspector";
export type Overlay =
  | null
  | "palette"
  | "help"
  | "doctor"
  | "settings"
  | "gates"
  | "approve"
  | "confirm-quit"
  | "confirm-close";
export type ToastLevel = "info" | "good" | "warning" | "critical";

export interface Toast {
  id: number;
  level: ToastLevel;
  text: string;
}

/** Output kept for the activity panel's tail (spec/09 §6.3). */
const TAIL_CHARS = 4000;

/** The running (or last) model call, for the activity panel (spec/09 §6.3). */
export interface Activity {
  callId: string;
  role: string;
  estPromptTokens: number;
  budget: number;
  /** `Date.now()` when the call started. */
  startedAt: number;
  output: string;
  reasoning: string;
  /** Characters streamed, for the token estimate while no usage is known. */
  outputChars: number;
  reasoningChars: number;
  retry: { attempt: number; reason: string } | null;
  finished: { promptTokens: number; completionTokens: number; elapsedMs: number } | null;
}

/** What a long-running interview command is doing (buttons disable while set). */
export type Busy =
  | null
  | "start"
  | "round"
  | "ingest"
  | "resolve"
  | "close"
  | "category"
  | "draw"
  | "draft"
  | "approve";

export const NAV_ITEMS: NavItem[] = [
  "home",
  "vision",
  "architecture",
  "contracts",
  "backlog",
  "sprint0",
];

export const TOAST_MAX = 3;

export const isThemeSetting = (v: string | null | undefined): v is ThemeSetting =>
  v === "system" || THEME_NAMES.some((t) => t === v);
export const ZOOM_RANGE = [0.85, 1.4] as const;

interface UiState {
  boot: Boot | null;
  /** Live model status from Rust (header pill, spec/09 §3.4). */
  model: ModelStatus | null;
  /** Last settings read from Rust; null until the Settings sheet loads them. */
  settings: SettingsView | null;
  /** The file shown in the main region, and the line to bring into view. */
  openFile: { path: string; line: number | null } | null;
  /** The init wizard, when the Welcome window shows it. */
  init: InitStart | null;
  /** A folder Rust offered to initialise (not a project) or open (already one). */
  offer: { kind: "init" | "open"; path: string } | null;
  /** Bumped when a file changes on disk, so an open viewer re-reads it. */
  fileRevisions: Record<string, number>;
  /** The last Check Gates result (gate report sheet). */
  gates: Outcome | null;
  /** Set by the `?theme=` test hook: settings do not change the theme. */
  themePinned: boolean;
  themeSetting: ThemeSetting;
  theme: ThemeName;
  zoom: number;
  focus: Region;
  sidebarHidden: boolean;
  inspectorHidden: boolean;
  /** Narrow layout: inspector slide-over open. */
  inspectorOverlay: boolean;
  panes: PaneWidths;
  selected: NavItem;
  overlay: Overlay;
  toasts: Toast[];
  composer: { text: string; history: string[]; recall: number | null };
  activity: Activity | null;
  /** The review loop around the running call (spec/15 §3). */
  review: Progress | null;
  busy: Busy;
  /** The last round summary, shown until the next round starts. */
  summary: RoundSummary | null;
  /** Coverage inspector filter: only this category's questions. */
  coverageFilter: string | null;
  /** The question the composer answers (spec/09 §5.6 `⏎`). */
  answerTarget: string | null;
  selectedQuestion: string | null;
  /** Playback (spec/09 §5.7): the diagram shown, its selected element, the views. */
  diagramChoice: string | null;
  diagramSelected: string | null;
  diffView: boolean;
  textView: boolean;
  /** The diagram the playback screen shows (the inspector reads it). */
  diagramView: DiagramView | null;
  /** The element the composer writes a correction for (`M`). */
  noteTarget: { diagram: string; element: string } | null;
  /** Document review (spec/09 §5.8): the document shown and what is selected in it. */
  docChoice: string | null;
  docView: DocumentView | null;
  /** Index into the review panel's findings. */
  docFinding: number | null;
  /** The trace chip selected with `T` or a click: its ID. */
  docTag: string | null;
  /** The composer writes a note for `Redraft` of this layer. */
  redraftTarget: Layer | null;
  /** The layer the approval dialog is for (spec/09 §5.9). */
  approveLayer: Layer | null;
  /** A layer approved a moment ago: its stepper step animates once. */
  justApproved: Layer | null;

  setBoot: (boot: Boot) => void;
  /** A newer snapshot from Rust; older versions are dropped (spec/01 §3.2). */
  setProject: (view: ProjectView) => void;
  showFile: (path: string, line?: number | null) => void;
  closeFile: () => void;
  bumpFile: (path: string) => void;
  openInit: (start: InitStart) => void;
  closeInit: () => void;
  setOffer: (offer: { kind: "init" | "open"; path: string } | null) => void;
  setGates: (outcome: Outcome) => void;
  setModel: (model: ModelStatus) => void;
  setSettings: (settings: SettingsView) => void;
  applyUiSettings: (ui: UiSettings) => void;
  setTheme: (setting: ThemeSetting) => void;
  toggleTheme: () => void;
  refreshTheme: () => void;
  zoomBy: (step: number) => void;
  resetZoom: () => void;
  setFocus: (focus: Region) => void;
  toggleSidebar: (mode: LayoutMode) => void;
  toggleInspector: (mode: LayoutMode) => void;
  closeInspectorOverlay: () => void;
  setPanes: (panes: PaneWidths, persist: boolean) => void;
  select: (item: NavItem) => void;
  open: (overlay: Overlay) => void;
  close: () => void;
  pushToast: (level: ToastLevel, text: string) => void;
  dismissToast: (id: number) => void;
  setComposer: (text: string) => void;
  submitComposer: (text: string) => void;
  recall: (direction: -1 | 1) => void;
  requestQuit: () => void;
  requestClose: () => void;
  onModel: (activity: ModelActivity) => void;
  onReview: (progress: Progress) => void;
  setBusy: (busy: Busy) => void;
  setSummary: (summary: RoundSummary | null) => void;
  setCoverageFilter: (category: string | null) => void;
  setAnswerTarget: (qid: string | null) => void;
  selectQuestion: (qid: string | null) => void;
  setDiagramChoice: (name: string | null) => void;
  setDiagramSelected: (element: string | null) => void;
  toggleDiffView: () => void;
  toggleTextView: () => void;
  setNoteTarget: (target: { diagram: string; element: string } | null) => void;
  setDocChoice: (path: string | null) => void;
  setDocView: (view: DocumentView | null) => void;
  setDocFinding: (index: number | null) => void;
  setDocTag: (id: string | null) => void;
  setRedraftTarget: (layer: Layer | null) => void;
  openApproval: (layer: Layer) => void;
  flashApproved: (layer: Layer) => void;
  setDiagramView: (view: DiagramView | null) => void;
}

let nextToast = 1;

const persist = (panes: PaneWidths) => {
  if (inTauri()) ipc.setPaneWidths(panes).catch(() => {});
};

export const useUi = create<UiState>()((set, get) => ({
  boot: null,
  model: null,
  settings: null,
  openFile: null,
  fileRevisions: {},
  init: null,
  offer: null,
  gates: null,
  themePinned: false,
  themeSetting: "tensorbee-dark",
  theme: "tensorbee-dark",
  zoom: 1,
  focus: "main",
  sidebarHidden: false,
  inspectorHidden: false,
  inspectorOverlay: false,
  panes: { sidebar: LAYOUT.sidebar.default, inspector: LAYOUT.inspector.default },
  selected: "home",
  overlay: null,
  toasts: [],
  composer: { text: "", history: [], recall: null },
  activity: null,
  review: null,
  busy: null,
  summary: null,
  coverageFilter: null,
  answerTarget: null,
  selectedQuestion: null,
  diagramChoice: null,
  diagramSelected: null,
  diffView: false,
  textView: false,
  noteTarget: null,
  diagramView: null,
  docChoice: null,
  docView: null,
  docFinding: null,
  docTag: null,
  redraftTarget: null,
  approveLayer: null,
  justApproved: null,

  setBoot: (boot) => {
    set({ boot, panes: boot.panes, model: boot.model });
    get().applyUiSettings(boot.ui);
  },
  setProject: (view) => {
    const boot = get().boot;
    if (!boot?.project || view.project.version < boot.project.project.version) return;
    set({ boot: { ...boot, project: view } });
  },
  showFile: (path, line = null) => set({ openFile: { path, line }, focus: "main" }),
  closeFile: () => set({ openFile: null }),
  bumpFile: (path) =>
    set((s) => ({
      fileRevisions: { ...s.fileRevisions, [path]: (s.fileRevisions[path] ?? 0) + 1 },
    })),
  setGates: (gates) => set({ gates, overlay: "gates" }),
  openInit: (init) => set({ init, offer: null, overlay: null }),
  closeInit: () => set({ init: null }),
  setOffer: (offer) => set({ offer }),
  setModel: (model) => set({ model }),
  setSettings: (settings) => {
    set({ settings });
    get().applyUiSettings(settings.ui);
  },
  // [ui] settings (spec/11): theme, text size (window zoom), reduced motion.
  applyUiSettings: (ui) => {
    if (!get().themePinned && isThemeSetting(ui.theme) && ui.theme !== get().themeSetting)
      get().setTheme(ui.theme);
    const root = document.documentElement;
    if (ui.reducedMotion === "system") delete root.dataset.reducedMotion;
    else root.dataset.reducedMotion = ui.reducedMotion === "on" ? "true" : "false";
    if (ui.fontScale !== get().zoom) {
      const zoom = clamp(ui.fontScale, ...ZOOM_RANGE);
      set({ zoom });
      if (inTauri()) ipc.setZoom(zoom).catch(() => {});
    }
  },

  setTheme: (themeSetting) => {
    const theme = resolveTheme(themeSetting);
    applyTheme(theme);
    set({ themeSetting, theme });
  },
  toggleTheme: () => {
    const next = get().theme === "tensorbee-light" ? "tensorbee-dark" : "tensorbee-light";
    get().setTheme(next);
    get().pushToast("info", `Theme · ${next}`);
    if (inTauri())
      ipc
        .settingsSet("ui.theme", next)
        .then((v) => set({ settings: v }))
        .catch(() => {});
  },
  refreshTheme: () => get().setTheme(get().themeSetting),

  zoomBy: (step) => {
    const zoom = Math.round(clamp(get().zoom + step, ...ZOOM_RANGE) * 100) / 100;
    set({ zoom });
    if (inTauri()) ipc.setZoom(zoom).catch(() => {});
  },
  resetZoom: () => {
    set({ zoom: 1 });
    if (inTauri()) ipc.setZoom(1).catch(() => {});
  },

  setFocus: (focus) => set({ focus }),
  toggleSidebar: () => set((s) => ({ sidebarHidden: !s.sidebarHidden })),
  toggleInspector: (mode) =>
    set((s) =>
      mode === "narrow"
        ? {
            inspectorOverlay: !s.inspectorOverlay,
            focus: s.inspectorOverlay ? "main" : "inspector",
          }
        : {
            inspectorHidden: !s.inspectorHidden,
            focus: s.focus === "inspector" ? "main" : s.focus,
          },
    ),
  closeInspectorOverlay: () => set({ inspectorOverlay: false }),
  setPanes: (panes, save) => {
    const clamped = {
      sidebar: clamp(panes.sidebar, LAYOUT.sidebar.min, LAYOUT.sidebar.max),
      inspector: clamp(panes.inspector, LAYOUT.inspector.min, LAYOUT.inspector.max),
    };
    set({ panes: clamped });
    if (save) persist(clamped);
  },
  select: (selected) => set({ selected, openFile: null }),

  open: (overlay) => set({ overlay }),
  close: () => set({ overlay: null }),

  pushToast: (level, text) =>
    set((s) => ({ toasts: [...s.toasts, { id: nextToast++, level, text }].slice(-TOAST_MAX) })),
  dismissToast: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),

  setComposer: (text) => set((s) => ({ composer: { ...s.composer, text, recall: null } })),
  submitComposer: (text) =>
    set((s) => ({ composer: { text: "", history: [...s.composer.history, text], recall: null } })),
  recall: (direction) =>
    set((s) => {
      const { history, recall } = s.composer;
      if (history.length === 0) return s;
      const i = recall === null ? (direction < 0 ? history.length - 1 : null) : recall + direction;
      if (i === null || i >= history.length)
        return { composer: { ...s.composer, text: "", recall: null } };
      const at = clamp(i, 0, history.length - 1);
      return { composer: { ...s.composer, text: history[at] ?? "", recall: at } };
    }),

  // Unsent composer text is confirmed before it is lost (spec/09 §7.1).
  requestQuit: () => {
    if (get().composer.text.trim()) set({ overlay: "confirm-quit" });
    else if (inTauri()) ipc.quitApp().catch(() => {});
  },
  requestClose: () => {
    if (get().composer.text.trim()) set({ overlay: "confirm-close" });
    else if (inTauri()) ipc.closeWindow().catch(() => {});
  },

  onModel: (e) =>
    set((s) => {
      if (e.type === "started")
        return {
          activity: {
            callId: e.callId,
            role: e.role,
            estPromptTokens: e.estPromptTokens,
            budget: e.budget,
            startedAt: Date.now(),
            output: "",
            reasoning: "",
            outputChars: 0,
            reasoningChars: 0,
            retry: null,
            finished: null,
          },
        };
      const a = s.activity;
      if (!a || a.callId !== e.callId) return s;
      switch (e.type) {
        case "token":
          return {
            activity: e.inReasoning
              ? {
                  ...a,
                  reasoning: (a.reasoning + e.text).slice(-TAIL_CHARS),
                  reasoningChars: a.reasoningChars + e.text.length,
                }
              : {
                  ...a,
                  output: (a.output + e.text).slice(-TAIL_CHARS),
                  outputChars: a.outputChars + e.text.length,
                },
          };
        case "retry":
          // A retry is a new request: its output replaces the last one's.
          return {
            activity: { ...a, retry: { attempt: e.attempt, reason: e.reason }, output: "" },
          };
        case "finished":
          return {
            activity: {
              ...a,
              finished: {
                promptTokens: e.promptTokens,
                completionTokens: e.completionTokens,
                elapsedMs: e.elapsedMs,
              },
            },
          };
      }
    }),
  onReview: (review) => set({ review }),
  setBusy: (busy) => set(busy ? { busy } : { busy, review: null }),
  setSummary: (summary) => set({ summary }),
  setCoverageFilter: (coverageFilter) => set({ coverageFilter }),
  setAnswerTarget: (answerTarget) => set({ answerTarget, noteTarget: null }),
  selectQuestion: (selectedQuestion) => set({ selectedQuestion }),
  setDiagramChoice: (diagramChoice) =>
    set({ diagramChoice, diagramSelected: null, diffView: false }),
  setDiagramSelected: (diagramSelected) => set({ diagramSelected }),
  toggleDiffView: () => set((s) => ({ diffView: !s.diffView, textView: false })),
  toggleTextView: () => set((s) => ({ textView: !s.textView, diffView: false })),
  setNoteTarget: (noteTarget) => set({ noteTarget, answerTarget: null }),
  setDiagramView: (diagramView) => set({ diagramView }),
  setDocChoice: (docChoice) => set({ docChoice, docFinding: null, docTag: null }),
  setDocView: (docView) => set({ docView }),
  setDocFinding: (docFinding) => set({ docFinding, docTag: null }),
  setDocTag: (docTag) => set({ docTag }),
  setRedraftTarget: (redraftTarget) => set({ redraftTarget }),
  openApproval: (approveLayer) => set({ approveLayer, overlay: "approve" }),
  flashApproved: (justApproved) => {
    set({ justApproved });
    window.setTimeout(() => {
      if (get().justApproved === justApproved) set({ justApproved: null });
    }, 900);
  },
}));
