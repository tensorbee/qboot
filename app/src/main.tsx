import "@fontsource-variable/archivo/standard.css";
import "@fontsource/jetbrains-mono/400.css";
import "@fontsource/jetbrains-mono/500.css";
import "./theme/global.css";
import "./styles/app.css";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "./App";
import { forwardErrors, inTauri } from "./ipc/client";
import { isThemeSetting, useUi } from "./store/ui";

async function start() {
  // Plain-browser runs (dev server, Playwright) use mocked IPC; never in a
  // production bundle (spec/01 §3.3).
  if (import.meta.env.MODE !== "production" && !inTauri()) {
    const { installMockIpc } = await import("./ipc/mock");
    installMockIpc();
  } else {
    forwardErrors();
  }
  // Test hooks in non-production builds: ?theme=…&motion=reduce (spec/13 §2).
  const params = new URLSearchParams(location.search);
  const theme = import.meta.env.MODE !== "production" ? params.get("theme") : null;
  useUi.getState().setTheme(isThemeSetting(theme) ? theme : "tensorbee-dark");
  useUi.setState({ themePinned: isThemeSetting(theme) });
  // Test hook: ?init=1 opens the init wizard in the Welcome window.
  if (import.meta.env.MODE !== "production" && !inTauri() && params.get("init") === "1")
    await window.__qbootMock?.init();
  const root = document.getElementById("root");
  // Development-only diagram gallery (spec/12 M6).
  if (root && import.meta.env.MODE !== "production" && location.pathname === "/dev/diagrams") {
    const { DiagramGallery } = await import("./dev/DiagramGallery");
    createRoot(root).render(
      <StrictMode>
        <DiagramGallery />
      </StrictMode>,
    );
    return;
  }
  if (root) {
    createRoot(root).render(
      <StrictMode>
        <App />
      </StrictMode>,
    );
  }
}

void start();
