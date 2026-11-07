import { useEffect } from "react";

import { TooltipProvider } from "./components/Tooltip";
import { Toasts } from "./components/Toasts";
import { ThemeSwitcher } from "./components/ThemeSwitcher";
import {
  inTauri,
  ipc,
  onAppError,
  onCopyText,
  onEngine,
  onSourceServiceChanged,
  onInitStart,
  onModelStatus,
  onOffer,
  onSettingsChanged,
  onSnapshot,
  onNotificationScreen,
} from "./ipc/client";
import type { Event as EngineEvent } from "./ipc/bindings.gen";
import { LAYER_NAMES } from "./layout/project";
import { Frame, useLayoutMode } from "./layout/Frame";
import { useShortcuts } from "./layout/shortcuts";
import { LaunchScreen } from "./screens/LaunchScreen";
import { DoctorSheet } from "./screens/Doctor";
import { ApprovalDialog } from "./screens/Approve";
import { GatesSheet } from "./screens/Gates";
import { CommandPalette, ConfirmDialogs, HelpSheet } from "./screens/Overlays";
import { SettingsSheet } from "./screens/Settings";
import { InitWizard } from "./screens/InitWizard";
import { OfferDialog, Welcome } from "./screens/Welcome";
import { useUi } from "./store/ui";
import { watchSystemTheme } from "./theme/theme";

function WelcomeWindow() {
  const mode = useLayoutMode();
  useShortcuts(mode, false);
  const inset = useUi((s) => s.boot?.platform === "macos");
  const init = useUi((s) => s.init);
  return (
    <div className="welcome-window">
      <div className={`welcome-drag${inset ? " header-inset" : ""}`} data-tauri-drag-region>
        <ThemeSwitcher />
      </div>
      {init ? (
        <main className="wiz-main-region" data-region="main" tabIndex={-1} aria-label="New project">
          <InitWizard key={init.path} start={init} />
        </main>
      ) : (
        <main className="welcome-main" data-region="main" tabIndex={-1} aria-label="Welcome">
          <Welcome />
        </main>
      )}
      <OfferDialog />
    </div>
  );
}

/** Transient UI for engine events: toasts and viewer reloads. */
function onEngineEvent(e: EngineEvent) {
  const ui = useUi.getState();
  switch (e.type) {
    case "documents_changed":
      ui.bumpSources();
      break;
    case "file_changed":
      if (e.path.startsWith("docs/") || e.path === ".qboot/state.toml") ui.bumpSources();
      ui.bumpFile(e.path);
      // A file on screen changed outside qboot: it reloads (no local edits to keep).
      if (e.origin === "external" && ui.openFile?.path === e.path)
        ui.pushToast("info", `${e.path} changed on disk; reloaded`);
      break;
    case "state_changed":
      if (e.to === "review" && e.from === "approved")
        ui.pushToast("warning", `${LAYER_NAMES[e.layer]} changed after approval; back in review`);
      else if (e.to === "stale")
        ui.pushToast("warning", `${LAYER_NAMES[e.layer]} is stale: an upstream layer changed`);
      break;
    case "notice":
      ui.pushToast(e.level, e.text);
      break;
    case "gate_result":
      break;
    case "model":
      ui.onModel(e.activity);
      break;
    case "review":
      ui.onReview(e.progress);
      break;
  }
}

export function App() {
  const boot = useUi((s) => s.boot);
  const setBoot = useUi((s) => s.setBoot);
  const refreshTheme = useUi((s) => s.refreshTheme);
  const mode = useLayoutMode();

  useEffect(() => {
    let cancelled = false;
    ipc
      .boot()
      .then((b) => !cancelled && setBoot(b))
      .catch((e) => console.error("boot failed", e));
    return () => {
      cancelled = true;
    };
  }, [setBoot]);

  useEffect(() => watchSystemTheme(refreshTheme), [refreshTheme]);

  // Rust pushes model status (15 s poll), settings edits, project snapshots and
  // engine events (spec/01 §3.2).
  useEffect(() => {
    const ui = useUi.getState;
    const unlisteners = [
      onModelStatus(ui().setModel),
      onSettingsChanged(ui().setSettings),
      onSnapshot(ui().setProject),
      onNotificationScreen((screen) => {
        if (screen !== "init") {
          ui().select(screen);
          ui().setFocus("main");
        }
      }),
      onEngine(onEngineEvent),
      onSourceServiceChanged(() => useUi.getState().bumpSources()),
      onCopyText((text) => {
        navigator.clipboard
          .writeText(text)
          .then(() => ui().pushToast("info", "Path copied"))
          .catch(() => ui().pushToast("warning", "Copying is not available here"));
      }),
      onAppError((e) => ui().pushToast("critical", e.message)),
      onInitStart(ui().openInit),
    ];
    const offers = onOffer((kind, path) => ui().setOffer({ kind, path }));
    return () => {
      unlisteners.forEach((u) => u.then((f) => f()).catch(() => {}));
      offers.then((fs) => fs.forEach((f) => f())).catch(() => {});
    };
  }, []);

  // Tell Rust the first real frame is committed: it shows the window then (no
  // empty-window flash) and logs the cold-start time. Not requestAnimationFrame:
  // WebKit does not run frames for a hidden window.
  useEffect(() => {
    if (boot && inTauri()) ipc.frontendReady().catch(() => {});
  }, [boot]);

  if (!boot) return <LaunchScreen />;
  const project = boot.project;
  return (
    <TooltipProvider>
      {boot.window === "welcome" ? <WelcomeWindow /> : <Frame boot={boot} />}
      <CommandPalette mode={mode} hasProject={project !== null} />
      <HelpSheet view={project} readOnly={boot.demo} />
      <DoctorSheet />
      <GatesSheet />
      <ApprovalDialog />
      <SettingsSheet />
      <ConfirmDialogs />
      <Toasts />
    </TooltipProvider>
  );
}
