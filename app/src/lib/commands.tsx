// Commands shared by the palette, the composer and the menu bar. Only commands
// that work are listed (spec/09 §5.15; CLAUDE.md rule 4).

import {
  BadgeCheck,
  CircleHelp,
  FilePen,
  CircleStop,
  ListChecks,
  MessageSquarePlus,
  Play,
  SquareCheck,
  ClipboardCheck,
  FileCode,
  FolderOpen,
  FolderPlus,
  FolderSearch,
  Files,
  LogOut,
  RefreshCw,
  RotateCcw,
  PanelLeft,
  PanelRight,
  Settings,
  Stethoscope,
  SunMoon,
  type LucideIcon,
} from "lucide-react";

import type { Command as EngineCommand, Layer } from "../ipc/bindings.gen";
import { errorMessage, inTauri, ipc } from "../ipc/client";
import { LAYER_NAMES } from "../layout/project";
import { draft, redraft } from "./drafting";
import { cancelCall, interviewActions, modelBlocked } from "./interview";
import type { LayoutMode } from "./layout";
import { useUi } from "../store/ui";

export type CommandId =
  | "sources"
  | "new-project"
  | "open-folder"
  | "check-gates"
  | "recheck"
  | "start-layer"
  | "run-round"
  | "analyse-answers"
  | "close-interview"
  | "draft-documents"
  | "approve-layer"
  | "redraft"
  | "cancel-call"
  | "reload-files"
  | "open-in-editor"
  | "reveal"
  | "help"
  | "doctor"
  | "settings"
  | "toggle-theme"
  | "toggle-sidebar"
  | "toggle-inspector"
  | "quit";

export interface Command {
  id: CommandId;
  name: string;
  icon: LucideIcon;
  hint: string;
  shortcut: string;
  /** Words accepted after `/` in the composer. */
  aliases: string[];
  /** Only project windows have panes to toggle. */
  needsProject?: boolean;
  /** Shown only when this holds (CLAUDE.md rule 4: no dead entries). */
  when?: (ui: ReturnType<typeof useUi.getState>) => boolean;
}

/** The first layer in one of `states`, if any. */
function layerIn(...states: string[]): Layer | undefined {
  return useUi.getState().boot?.project?.project.layers.find((l) => states.includes(l.state))
    ?.layer;
}

/** The first stale layer of the open project, if any. */
export function staleLayer(): Layer | undefined {
  return useUi.getState().boot?.project?.project.layers.find((l) => l.state === "stale")?.layer;
}

const writable = (ui: ReturnType<typeof useUi.getState>) => !ui.boot?.readOnly;

export const COMMANDS: Command[] = [
  {
    id: "sources",
    name: "Document sources",
    icon: Files,
    hint: "Inspect retained document versions and local text extraction",
    shortcut: "",
    aliases: ["sources"],
    needsProject: true,
    when: (ui) => !!ui.boot?.project?.project.documentTrackingEnabled,
  },
  {
    id: "new-project",
    name: "New project…",
    icon: FolderPlus,
    hint: "Choose a folder and answer the intake questions",
    shortcut: "mod+N",
    aliases: ["new", "init"],
  },
  {
    id: "open-folder",
    name: "Open folder…",
    icon: FolderOpen,
    hint: "Open a qboot project",
    shortcut: "mod+O",
    aliases: ["open"],
  },
  {
    id: "check-gates",
    name: "Check gates",
    icon: ClipboardCheck,
    hint: "Run the gates that apply now",
    shortcut: "",
    aliases: ["check", "gates"],
    needsProject: true,
  },
  {
    id: "recheck",
    name: "Recheck stale layer",
    icon: RotateCcw,
    hint: "Mark the upstream change as reviewed",
    shortcut: "",
    aliases: ["recheck"],
    needsProject: true,
    when: (ui) => writable(ui) && staleLayer() !== undefined,
  },
  {
    id: "start-layer",
    name: "Start interview",
    icon: Play,
    hint: "Start the next layer's interview",
    shortcut: "",
    aliases: ["start"],
    needsProject: true,
    when: (ui) =>
      writable(ui) &&
      ui.boot?.project?.project.layers.find((l) => l.layer === ui.boot?.project?.currentLayer)
        ?.state === "not_started",
  },
  {
    id: "run-round",
    name: "Run next round",
    icon: MessageSquarePlus,
    hint: "Ask the next batch of interview questions",
    shortcut: "N",
    aliases: ["round", "next"],
    needsProject: true,
    when: (ui) => {
      const i = ui.boot?.project?.project.interview;
      return writable(ui) && !!i && (i.round === 0 || i.ingested) && !i.capReached;
    },
  },
  {
    id: "analyse-answers",
    name: "Analyse answers",
    icon: ListChecks,
    hint: "Turn this round's answers into requirements",
    shortcut: "mod+Enter",
    aliases: ["analyse", "analyze", "ingest"],
    needsProject: true,
    when: (ui) => {
      const i = ui.boot?.project?.project.interview;
      return writable(ui) && !!i && i.allAnswered && !i.ingested;
    },
  },
  {
    id: "close-interview",
    name: "Close interview",
    icon: SquareCheck,
    hint: "Coverage is complete: move on to playback",
    shortcut: "",
    aliases: ["close"],
    needsProject: true,
    when: (ui) => writable(ui) && !!ui.boot?.project?.project.interview?.stopRuleMet,
  },
  {
    id: "draft-documents",
    name: "Draft documents",
    icon: FilePen,
    hint: "Write the layer's documents from its settled diagrams",
    shortcut: "mod+Enter",
    aliases: ["draft"],
    needsProject: true,
    when: (ui) =>
      writable(ui) &&
      (layerIn("playback") !== undefined ||
        (layerIn("drafting") !== undefined &&
          (ui.boot?.project?.project.drafting?.documents.length ?? 0) === 0)),
  },
  {
    id: "approve-layer",
    name: "Approve layer…",
    icon: BadgeCheck,
    hint: "Run the approval gates and freeze the layer",
    shortcut: "mod+Enter",
    aliases: ["approve"],
    needsProject: true,
    when: (ui) => writable(ui) && layerIn("review") !== undefined,
  },
  {
    id: "redraft",
    name: "Redraft documents",
    icon: RotateCcw,
    hint: "Write the layer's documents again from scratch",
    shortcut: "",
    aliases: ["redraft"],
    needsProject: true,
    when: (ui) => writable(ui) && layerIn("review") !== undefined,
  },
  {
    id: "cancel-call",
    name: "Cancel model call",
    icon: CircleStop,
    hint: "Stop the running model call",
    shortcut: "mod+.",
    aliases: ["cancel", "stop"],
    needsProject: true,
    when: (ui) => ui.busy !== null,
  },
  {
    id: "reload-files",
    name: "Reload files",
    icon: RefreshCw,
    hint: "Read every project file again",
    shortcut: "mod+shift+R",
    aliases: ["reload"],
    needsProject: true,
  },
  {
    id: "open-in-editor",
    name: "Open in editor",
    icon: FileCode,
    hint: "Edit the open file in your editor",
    shortcut: "mod+E",
    aliases: ["edit"],
    needsProject: true,
    when: (ui) => ui.openFile !== null,
  },
  {
    id: "reveal",
    name: "Reveal in Finder",
    icon: FolderSearch,
    hint: "Show the open file, or the project folder",
    shortcut: "mod+shift+E",
    aliases: ["reveal", "finder"],
    needsProject: true,
  },
  {
    id: "help",
    name: "Show help",
    icon: CircleHelp,
    hint: "Shortcuts and the next step",
    shortcut: "?",
    aliases: ["help"],
  },
  {
    id: "doctor",
    name: "Run Doctor",
    icon: Stethoscope,
    hint: "Check the model connection",
    shortcut: "mod+D",
    aliases: ["doctor"],
  },
  {
    id: "settings",
    name: "Open settings",
    icon: Settings,
    hint: "Model, appearance and editor",
    shortcut: "mod+,",
    aliases: ["settings", "prefs"],
  },
  {
    id: "toggle-theme",
    name: "Toggle theme",
    icon: SunMoon,
    hint: "Switch between dark and light",
    shortcut: "mod+shift+T",
    aliases: ["theme"],
  },
  {
    id: "toggle-sidebar",
    name: "Toggle sidebar",
    icon: PanelLeft,
    hint: "Show or hide the sidebar",
    shortcut: "mod+\\",
    aliases: ["sidebar"],
    needsProject: true,
  },
  {
    id: "toggle-inspector",
    name: "Toggle inspector",
    icon: PanelRight,
    hint: "Show or hide the inspector",
    shortcut: "mod+I",
    aliases: ["inspector"],
    needsProject: true,
  },
  {
    id: "quit",
    name: "Quit qboot",
    icon: LogOut,
    hint: "Leave the app",
    shortcut: "mod+Q",
    aliases: ["quit", "exit"],
  },
];

export function availableCommands(hasProject: boolean): Command[] {
  const ui = useUi.getState();
  return COMMANDS.filter((c) => (hasProject || !c.needsProject) && (!c.when || c.when(ui))).map(
    (c) => {
      const layer = c.id === "recheck" ? staleLayer() : undefined;
      return layer ? { ...c, name: `Recheck ${LAYER_NAMES[layer]}` } : c;
    },
  );
}

/** `/theme`, `theme`, `Toggle theme` → command. */
/** Why drafting cannot start from playback yet (spec/06: G4, G7, G13 on diagrams). */
export function draftBlockedReason(layer: Layer): string | null {
  const pb = useUi.getState().boot?.project?.project.playback;
  if (!pb || pb.layer !== layer) return null;
  const failing = pb.gates.filter((g) => !g.passed).map((g) => g.gate);
  if (failing.length > 0)
    return `${failing.join(", ")} ${failing.length === 1 ? "does" : "do"} not pass yet`;
  const reviewed = pb.review?.status === "accepted" || pb.review?.status === "overridden";
  return reviewed ? null : "The diagrams have not passed their review";
}

/** `⌘⏎`: the primary action of the screen the layer is on (spec/09 §5.6–5.9). */
export function primaryAction(mode: LayoutMode): void {
  const ui = useUi.getState();
  const view = ui.boot?.project;
  if (!view) return;
  const selected = view.project.layers.find((l) => l.layer === ui.selected);
  switch (
    selected?.state ??
    view.project.layers.find((l) => l.layer === view.currentLayer)?.state
  ) {
    case "playback":
      return runCommand("draft-documents", mode);
    case "drafting":
      return (view.project.drafting?.documents.length ?? 0) === 0
        ? runCommand("draft-documents", mode)
        : undefined;
    case "review":
      return runCommand("approve-layer", mode);
    default:
      return interviewActions("analyse_answers");
  }
}

export function parseCommand(input: string, hasProject: boolean): Command | undefined {
  const word = input.trim().replace(/^\//, "").trim().toLowerCase();
  if (!word) return undefined;
  return availableCommands(hasProject).find(
    (c) => c.aliases.includes(word) || c.name.toLowerCase() === word,
  );
}

export function runCommand(id: CommandId, mode: LayoutMode): void {
  const ui = useUi.getState();
  switch (id) {
    case "sources":
      ui.select("sources");
      break;
    case "new-project":
      if (inTauri()) ipc.newProject().catch(() => {});
      break;
    case "open-folder":
      if (inTauri()) ipc.openFolder().catch(() => {});
      break;
    case "check-gates":
      checkGates();
      break;
    case "recheck":
      recheck();
      break;
    case "start-layer":
      interviewActions("start_layer");
      break;
    case "run-round":
      interviewActions("run_round");
      break;
    case "analyse-answers":
      interviewActions("analyse_answers");
      break;
    case "close-interview":
      interviewActions("close_interview");
      break;
    case "draft-documents": {
      const layer = layerIn("playback", "drafting");
      if (!layer) break;
      const blocked = modelBlocked() ?? draftBlockedReason(layer);
      if (blocked) {
        ui.pushToast("info", blocked);
        break;
      }
      ui.select(layer);
      void draft(layer);
      break;
    }
    case "approve-layer": {
      const layer = layerIn("review");
      if (!layer) break;
      ui.select(layer);
      ui.openApproval(layer);
      break;
    }
    case "redraft": {
      const layer = layerIn("review");
      const blocked = modelBlocked();
      if (!layer) break;
      if (blocked) ui.pushToast("info", blocked);
      else void redraft(layer, null, null);
      break;
    }
    case "cancel-call":
      void cancelCall();
      break;
    case "reload-files":
      run({ type: "reload" }, "Files reloaded");
      break;
    case "open-in-editor":
      if (ui.openFile) openInEditor(ui.openFile.path, ui.openFile.line ?? undefined);
      break;
    case "reveal":
      ipc.reveal(ui.openFile?.path).catch((e) => ui.pushToast("critical", errorMessage(e)));
      break;
    case "help":
      ui.open("help");
      break;
    case "doctor":
      ui.open("doctor");
      break;
    case "settings":
      ui.open("settings");
      break;
    case "toggle-theme":
      ui.toggleTheme();
      break;
    case "toggle-sidebar":
      ui.toggleSidebar(mode);
      break;
    case "toggle-inspector":
      ui.toggleInspector(mode);
      break;
    case "quit":
      ui.requestQuit();
      break;
  }
}

/** Run an engine command; errors become toasts. */
export function run(command: EngineCommand, done?: string) {
  const ui = useUi.getState();
  return ipc
    .run(command)
    .then((outcome) => {
      if (done) ui.pushToast("good", done);
      return outcome;
    })
    .catch((e) => {
      ui.pushToast("critical", errorMessage(e));
      return null;
    });
}

/** Layer › Check Gates: run, then show the gate report sheet. */
export function checkGates() {
  void run({ type: "check" }).then((outcome) => {
    if (outcome) useUi.getState().setGates(outcome);
  });
}

/** Stale banner "Mark reviewed" (spec/03 §2 Recheck). */
export function recheck(layer = staleLayer()) {
  if (!layer) return;
  void run({ type: "recheck", layer }, `${LAYER_NAMES[layer]} is back in review`);
}

export function openInEditor(path: string, line?: number) {
  ipc
    .openInEditor(path, line)
    .catch((e) => useUi.getState().pushToast("critical", errorMessage(e)));
}
