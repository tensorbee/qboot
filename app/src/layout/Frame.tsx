import { useEffect, useRef, useState } from "react";

import { Divider } from "../components/Divider";
import { ErrorBoundary } from "../components/ErrorBoundary";
import type { Boot } from "../ipc/bindings.gen";
import { layoutMode, type LayoutMode } from "../lib/layout";
import { useUi, type Region } from "../store/ui";
import { Calls } from "../screens/Calls";
import { Sprint0 } from "../screens/Sprint0";
import { LAYOUT } from "../theme/tokens";
import { FileViewer } from "../screens/FileViewer";
import { Sources } from "../screens/Sources";
import { Backlog } from "../screens/Backlog";
import { Home } from "../screens/Home";
import { Interview } from "../screens/Interview";
import { Document } from "../screens/Document";
import { Playback } from "../screens/Playback";
import { ModelPanel } from "../screens/ModelPanel";
import { StatusIcon, TitleMeta } from "../components/primitives";
import { LAYER_CODES, LAYER_NAMES, LAYERS } from "./project";
import { Composer } from "./Composer";
import { Header } from "./Header";
import { Inspector } from "./Inspector";
import { Rail, Sidebar } from "./Sidebar";
import { StatusBar } from "./StatusBar";
import { useShortcuts } from "./shortcuts";

export function useLayoutMode(): LayoutMode {
  const [width, setWidth] = useState(() => window.innerWidth);
  useEffect(() => {
    const onResize = () => setWidth(window.innerWidth);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);
  return layoutMode(width);
}

/** Keep DOM focus and the store's focused region in step (spec/09 §7.3). */
function useRegionFocus(root: React.RefObject<HTMLElement | null>) {
  const focus = useUi((s) => s.focus);
  useEffect(() => {
    const el = root.current?.querySelector<HTMLElement>(`[data-region="${focus}"]`);
    if (!el || el.contains(document.activeElement)) return;
    const target = focus === "composer" ? el.querySelector<HTMLElement>("textarea") : el;
    target?.focus({ preventScroll: true });
  }, [focus, root]);
  useEffect(() => {
    const onFocusIn = (e: FocusEvent) => {
      const region = (e.target as HTMLElement | null)?.closest<HTMLElement>("[data-region]")
        ?.dataset.region;
      if (region && region !== useUi.getState().focus) useUi.getState().setFocus(region as Region);
    };
    document.addEventListener("focusin", onFocusIn);
    return () => document.removeEventListener("focusin", onFocusIn);
  }, []);
}

/** Project window frame (spec/09 §3.2). */
export function Frame({ boot }: { boot: Boot }) {
  const view = boot.project;
  const mode = useLayoutMode();
  const root = useRef<HTMLDivElement>(null);
  const { sidebarHidden, inspectorHidden, inspectorOverlay, panes, focus, selected } = useUi();
  const setPanes = useUi((s) => s.setPanes);
  const openFile = useUi((s) => s.openFile);
  useShortcuts(mode, view !== null);
  useRegionFocus(root);
  if (!view) return null;

  const layer = LAYERS.find((l) => l === selected);
  const layerState = layer && view.project.layers.find((l) => l.layer === layer)?.state;
  // A layer being interviewed, or one that can start, opens the interview screen.
  const interviewLayer =
    layer && (layerState === "interviewing" || layerState === "not_started") ? layer : null;
  const playbackLayer = layer && layerState === "playback" ? layer : null;
  const documentLayer =
    layer &&
    (layerState === "drafting" || layerState === "review") &&
    view.project.drafting?.layer === layer
      ? layer
      : null;
  const showSidebar = !sidebarHidden;
  const inspectorDocked = mode !== "narrow" && !inspectorHidden;
  const inspectorShown = inspectorDocked || (mode === "narrow" && inspectorOverlay);

  return (
    <div className={`frame frame-${mode}`} ref={root}>
      <Header view={view} mode={mode} demo={boot.demo} />
      <div className="body">
        {showSidebar && mode === "wide" && (
          <div className="side side-left">
            <Sidebar view={view} width={panes.sidebar} />
            <Divider
              label="Resize sidebar"
              side="left"
              width={panes.sidebar}
              onResize={(w) => setPanes({ ...panes, sidebar: w }, false)}
              onCommit={() => setPanes(useUi.getState().panes, true)}
              onReset={() => setPanes({ ...panes, sidebar: LAYOUT.sidebar.default }, true)}
            />
          </div>
        )}
        {showSidebar && mode !== "wide" && <Rail view={view} width={panes.sidebar} />}
        <div className="main-column">
          <main
            className={`main pane${focus === "main" ? " pane-focused" : ""}`}
            data-region="main"
            tabIndex={-1}
            aria-label={
              openFile
                ? "File"
                : selected === "sources"
                  ? "Sources"
                  : selected === "calls"
                    ? "Calls"
                    : selected === "sprint0"
                      ? "Sprint 0"
                      : selected === "backlog" && view.project.backlog
                        ? "Backlog"
                        : interviewLayer
                          ? "Interview"
                          : playbackLayer
                            ? "Playback"
                            : documentLayer
                              ? "Document review"
                              : "Home"
            }
          >
            {boot.readOnly && !boot.demo && (
              <div className="banner banner-readonly" role="status">
                <StatusIcon status="open" size={12} label="" />
                Open in another qboot window. This window is read-only: it shows changes but cannot
                save.
              </div>
            )}
            {openFile ? (
              <ErrorBoundary screen="File">
                {view.project.documentTrackingEnabled &&
                openFile.path.startsWith("docs/") &&
                (openFile.binary ||
                  view.project.files.some(
                    (file) => file.path === openFile.path && file.kind === "binary",
                  )) ? (
                  <Sources key={openFile.path} initialPath={openFile.path} />
                ) : (
                  <FileViewer key={openFile.path} path={openFile.path} line={openFile.line} />
                )}
              </ErrorBoundary>
            ) : selected === "sources" && view.project.documentTrackingEnabled ? (
              <ErrorBoundary screen="Sources">
                <Sources />
              </ErrorBoundary>
            ) : selected === "sprint0" ? (
              <ErrorBoundary screen="Sprint 0">
                <Sprint0 view={view} readOnly={boot.readOnly} />
              </ErrorBoundary>
            ) : selected === "calls" ? (
              <ErrorBoundary screen="Calls">
                <Calls />
              </ErrorBoundary>
            ) : selected === "backlog" &&
              view.project.backlog &&
              ["drafting", "review", "approved", "stale"].includes(layerState ?? "") ? (
              <ErrorBoundary screen="Backlog">
                <Backlog view={view} readOnly={boot.readOnly} />
              </ErrorBoundary>
            ) : documentLayer ? (
              <ErrorBoundary screen={`${LAYER_NAMES[documentLayer]} document review`}>
                <Document view={view} layer={documentLayer} readOnly={boot.readOnly} />
              </ErrorBoundary>
            ) : playbackLayer ? (
              <ErrorBoundary screen={`${LAYER_NAMES[playbackLayer]} playback`}>
                <Playback view={view} layer={playbackLayer} readOnly={boot.readOnly} />
              </ErrorBoundary>
            ) : interviewLayer ? (
              <ErrorBoundary screen={`${LAYER_NAMES[interviewLayer]} interview`}>
                <Interview view={view} layer={interviewLayer} readOnly={boot.readOnly} />
              </ErrorBoundary>
            ) : (
              <>
                <div className="pane-title">
                  <h1>Home</h1>
                  <TitleMeta
                    cells={[
                      view.currentLayer ? `phase ${LAYER_CODES[view.currentLayer]}` : "sprint 0",
                      `${view.project.openQuestions.length} open ?Q`,
                    ]}
                  />
                </div>
                <div
                  className="pane-body main-body"
                  role="region"
                  tabIndex={0}
                  aria-label="Home content"
                >
                  <ErrorBoundary screen="Home">
                    <Home view={view} readOnly={boot.readOnly} demo={boot.demo} />
                  </ErrorBoundary>
                </div>
              </>
            )}
          </main>
          {!inspectorShown && <ModelPanel sheet />}
          <Composer mode={mode} hasProject />
        </div>
        {inspectorShown && (
          <div className={`side side-right${inspectorDocked ? "" : " side-overlay"}`}>
            {inspectorDocked && (
              <Divider
                label="Resize inspector"
                side="right"
                width={panes.inspector}
                onResize={(w) => setPanes({ ...panes, inspector: w }, false)}
                onCommit={() => setPanes(useUi.getState().panes, true)}
                onReset={() => setPanes({ ...panes, inspector: LAYOUT.inspector.default }, true)}
              />
            )}
            <Inspector view={view} width={panes.inspector} overlay={!inspectorDocked} />
          </div>
        )}
      </div>
      <StatusBar view={view} />
    </div>
  );
}
