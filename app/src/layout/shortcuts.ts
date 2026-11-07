// Global shortcuts and menu events (spec/09 §7.1, spec/10 §2).

import { useEffect } from "react";

import type { MenuAction } from "../ipc/bindings.gen";
import { onCloseRequested, onMenu, ipc, errorMessage } from "../ipc/client";
import { primaryAction, runCommand, staleLayer } from "../lib/commands";
import { draw } from "../lib/playback";
import { cancelCall, interviewActions, modelBlocked, resolveEscalation } from "../lib/interview";
import { isTyping, keyName } from "../lib/keys";
import type { LayoutMode } from "../lib/layout";
import { visibleNavItems, useUi, type Region } from "../store/ui";

const ZOOM_STEP = 0.1;

type Action =
  | MenuAction
  | "primary_action"
  | "help"
  | "open-folder"
  | "new-project"
  | "focus-next"
  | "focus-prev"
  | `select-${number}`
  | "escape";

type Source = "key" | "menu";

// A menu accelerator and the keydown can both fire for one press on some
// platforms; drop the second only when it comes from the other source.
let last: { action: string; source: Source; at: number } | null = null;

function perform(
  action: Action,
  mode: LayoutMode,
  hasProject: boolean,
  source: Source = "key",
): void {
  const now = performance.now();
  if (last && last.action === action && last.source !== source && now - last.at < 80) return;
  last = { action, source, at: now };
  const ui = useUi.getState();
  switch (action) {
    case "command_palette":
      return ui.open(ui.overlay === "palette" ? null : "palette");
    case "open_in_editor": {
      if (!hasProject) return;
      // ⌘E on an escalation is "Fix it myself" (spec/09 §5.13).
      const escalation = ui.boot?.project?.project.escalations.find((e) => e.scope === ui.selected);
      if (!ui.openFile && escalation && !ui.boot?.readOnly)
        return void resolveEscalation(escalation.runId, { type: "fix_myself" });
      return runCommand("open-in-editor", mode);
    }
    case "reveal_in_finder":
      return hasProject ? runCommand("reveal", mode) : undefined;
    case "reload_files":
      return hasProject ? runCommand("reload-files", mode) : undefined;
    case "check_gates":
      return hasProject ? runCommand("check-gates", mode) : undefined;
    case "primary_action":
      return hasProject ? primaryAction(mode) : undefined;
    case "playback":
    case "redraw": {
      if (!hasProject) return;
      const pb = ui.boot?.project?.project.playback;
      if (!pb) return ui.pushToast("info", "No layer is in playback.");
      const redraw = action === "redraw";
      if (redraw && pb.diagrams.length === 0) return ui.pushToast("info", "Nothing to redraw yet.");
      if (!redraw && pb.diagrams.length > 0)
        return ui.pushToast("info", "The diagrams are drawn; use Redraw to draw them again.");
      const blocked = ui.boot?.readOnly ? "This project is open read-only." : modelBlocked();
      if (blocked) return ui.pushToast("info", blocked);
      ui.select(pb.layer);
      return void draw(pb.layer, redraw);
    }
    case "draft":
      if (!hasProject) return;
      return runCommand("draft-documents", mode);
    case "approve":
      if (!hasProject) return;
      if (!ui.boot?.project?.project.layers.some((l) => l.state === "review"))
        return ui.pushToast("info", "No layer is in review.");
      return runCommand("approve-layer", mode);
    case "start_layer":
    case "run_round":
    case "analyse_answers":
    case "close_interview":
      return hasProject ? interviewActions(action) : undefined;
    case "cancel_call":
      return ui.busy ? void cancelCall() : ui.pushToast("info", "No model call is running.");
    case "recheck":
      if (!hasProject) return;
      if (ui.boot?.readOnly) return ui.pushToast("info", "This project is open read-only.");
      return staleLayer()
        ? runCommand("recheck", mode)
        : ui.pushToast("info", "No layer is stale; nothing to recheck.");
    case "open-folder":
      return runCommand("open-folder", mode);
    case "new-project":
      return runCommand("new-project", mode);
    case "doctor":
      return ui.open("doctor");
    case "calls":
      if (hasProject) {
        ui.select("calls");
        ui.setFocus("main");
      }
      return;
    case "export_diagrams":
      if (hasProject)
        void ipc
          .exportDiagrams()
          .then((result) => {
            if (result)
              ui.pushToast(
                "good",
                `${result.files} diagram files exported to ${result.directory}${result.unavailable.length ? ` (${result.unavailable.length} formats not applicable)` : ""}`,
              );
          })
          .catch((e) => ui.pushToast("critical", errorMessage(e)));
      return;
    case "settings":
      return ui.open("settings");
    case "keyboard_shortcuts":
    case "help":
      return ui.open("help");
    case "toggle_theme":
      return runCommand("toggle-theme", mode);
    case "toggle_sidebar":
      return hasProject ? runCommand("toggle-sidebar", mode) : undefined;
    case "toggle_inspector":
      return hasProject ? runCommand("toggle-inspector", mode) : undefined;
    case "zoom_in":
      return ui.zoomBy(ZOOM_STEP);
    case "zoom_out":
      return ui.zoomBy(-ZOOM_STEP);
    case "zoom_reset":
      return ui.resetZoom();
    case "quit":
      return ui.requestQuit();
    case "close_window":
      return ui.requestClose();
    case "focus-next":
    case "focus-prev":
      return hasProject ? cycleFocus(action === "focus-next" ? 1 : -1, mode) : undefined;
    case "escape":
      // A running call is cancelled first (spec/09 §7.1).
      if (ui.busy && ui.activity && !ui.activity.finished) {
        void cancelCall();
      } else if (ui.openFile && ui.focus === "main") {
        ui.closeFile();
      } else if (ui.inspectorOverlay) {
        ui.closeInspectorOverlay();
        ui.setFocus("main");
      } else if (ui.focus === "sidebar" && mode !== "wide") ui.setFocus("main");
      return;
    default: {
      const n = Number(action.replace("select-", ""));
      const item = visibleNavItems(ui.boot?.project)[n];
      if (hasProject && item) {
        ui.select(item);
        ui.setFocus("sidebar");
      }
    }
  }
}

/** F6 order: sidebar → main → composer → inspector, skipping hidden regions. */
function cycleFocus(step: 1 | -1, mode: LayoutMode) {
  const ui = useUi.getState();
  const order: Region[] = [];
  if (!ui.sidebarHidden) order.push("sidebar");
  order.push("main", "composer");
  if (mode !== "narrow" ? !ui.inspectorHidden : ui.inspectorOverlay) order.push("inspector");
  const i = order.indexOf(ui.focus);
  ui.setFocus(order[(i + step + order.length) % order.length] ?? "main");
}

/** Pane resize from the keyboard: ⌘⌥←/→ while the sidebar or inspector has focus. */
function resizeFocused(direction: -1 | 1): boolean {
  const ui = useUi.getState();
  const step = 8 * direction;
  if (ui.focus === "sidebar") ui.setPanes({ ...ui.panes, sidebar: ui.panes.sidebar + step }, true);
  else if (ui.focus === "inspector")
    ui.setPanes({ ...ui.panes, inspector: ui.panes.inspector - step }, true);
  else return false;
  return true;
}

const KEYS: Record<string, Action> = {
  "mod+k": "command_palette",
  "mod+d": "doctor",
  "mod+o": "open-folder",
  "mod+n": "new-project",
  "mod+e": "open_in_editor",
  "mod+shift+e": "reveal_in_finder",
  "mod+shift+r": "reload_files",
  "mod+,": "settings",
  "mod+\\": "toggle_sidebar",
  "mod+i": "toggle_inspector",
  "mod+shift+t": "toggle_theme",
  "mod+=": "zoom_in",
  "mod++": "zoom_in",
  "mod+-": "zoom_out",
  "mod+0": "zoom_reset",
  "mod+q": "quit",
  "mod+w": "close_window",
  "mod+.": "cancel_call",
  "mod+Enter": "primary_action",
  F6: "focus-next",
  "shift+F6": "focus-prev",
  "mod+1": "select-1",
  "mod+2": "select-2",
  "mod+3": "select-3",
  "mod+4": "select-4",
  "mod+5": "select-5",
};

export function useShortcuts(mode: LayoutMode, hasProject: boolean): void {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const ui = useUi.getState();
      const name = keyName(e);
      // Dialogs trap focus and handle their own keys (Radix); only the palette
      // toggle passes through.
      if (ui.overlay && name !== "mod+k") return;
      if (name === "mod+alt+ArrowLeft" || name === "mod+alt+ArrowRight") {
        if (resizeFocused(name.endsWith("Left") ? -1 : 1)) e.preventDefault();
        return;
      }
      const action =
        KEYS[name] ??
        (name === "?" && !isTyping(e.target) ? "help" : name === "Escape" ? "escape" : undefined);
      if (!action) return;
      e.preventDefault();
      perform(action, mode, hasProject);
    };
    window.addEventListener("keydown", onKey);
    const unlisten = onMenu((action) => perform(action, mode, hasProject, "menu"));
    const unclose = onCloseRequested(
      () => useUi.getState().composer.text.trim() !== "",
      () => useUi.getState().open("confirm-close"),
    );
    return () => {
      window.removeEventListener("keydown", onKey);
      unlisten.then((f) => f()).catch(() => {});
      unclose.then((f) => f()).catch(() => {});
    };
  }, [mode, hasProject]);
}

export const _test = { perform };
