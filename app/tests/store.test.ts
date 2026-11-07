import { beforeEach, describe, expect, it } from "vitest";

import { defaultSettings, demoBoot, sourcesBoot } from "../src/ipc/fixtures.gen";
import { TOAST_MAX, useUi } from "../src/store/ui";

const initial = useUi.getState();
beforeEach(() => useUi.setState(initial, true));

describe("ui store", () => {
  it("keeps at most three toasts, newest last", () => {
    for (let i = 0; i < 5; i++) useUi.getState().pushToast("info", `t${i}`);
    expect(useUi.getState().toasts.map((t) => t.text)).toEqual(["t2", "t3", "t4"]);
    expect(TOAST_MAX).toBe(3);
  });

  it("clamps pane widths to the spec ranges", () => {
    useUi.getState().setPanes({ sidebar: 999, inspector: 10 }, false);
    expect(useUi.getState().panes).toEqual({ sidebar: 360, inspector: 280 });
  });

  it("toggles the inspector as a slide-over only in the narrow layout", () => {
    useUi.getState().toggleInspector("narrow");
    expect(useUi.getState().inspectorOverlay).toBe(true);
    expect(useUi.getState().focus).toBe("inspector");
    useUi.getState().toggleInspector("wide");
    expect(useUi.getState().inspectorHidden).toBe(true);
  });

  it("recalls composer history with ↑ and ↓", () => {
    const ui = useUi.getState();
    ui.submitComposer("/help");
    ui.submitComposer("/theme");
    useUi.getState().recall(-1);
    expect(useUi.getState().composer.text).toBe("/theme");
    useUi.getState().recall(-1);
    expect(useUi.getState().composer.text).toBe("/help");
    useUi.getState().recall(1);
    useUi.getState().recall(1);
    expect(useUi.getState().composer.text).toBe("");
  });

  it("asks before quitting with unsent composer text", () => {
    useUi.getState().setComposer("draft");
    useUi.getState().requestQuit();
    expect(useUi.getState().overlay).toBe("confirm-quit");
  });

  it("zoom stays within 0.85–1.4", () => {
    for (let i = 0; i < 10; i++) useUi.getState().zoomBy(0.1);
    expect(useUi.getState().zoom).toBe(1.4);
    for (let i = 0; i < 10; i++) useUi.getState().zoomBy(-0.1);
    expect(useUi.getState().zoom).toBe(0.85);
  });

  it("applies [ui] settings from Rust: theme, reduced motion, text size", () => {
    useUi.getState().setBoot(demoBoot);
    expect(useUi.getState().model).toEqual(demoBoot.model);
    useUi.getState().setSettings({
      ...defaultSettings,
      ui: { ...defaultSettings.ui, theme: "tensorbee-light", reducedMotion: "on", fontScale: 1.2 },
    });
    expect(useUi.getState().theme).toBe("tensorbee-light");
    expect(document.documentElement.dataset.reducedMotion).toBe("true");
    expect(useUi.getState().zoom).toBe(1.2);
    useUi.getState().applyUiSettings({ ...defaultSettings.ui, reducedMotion: "system" });
    expect(document.documentElement.dataset.reducedMotion).toBeUndefined();
  });

  it("keeps a pinned theme (?theme= test hook)", () => {
    useUi.setState({ themePinned: true });
    useUi.getState().applyUiSettings({ ...defaultSettings.ui, theme: "high-contrast" });
    expect(useUi.getState().theme).not.toBe("high-contrast");
  });

  it("drops snapshots older than the one on screen (spec/01 §3.2)", () => {
    useUi.getState().setBoot(demoBoot);
    const current = demoBoot.project;
    if (!current) throw new Error("demo has a project");
    const newer = {
      ...current,
      project: { ...current.project, version: current.project.version + 2, name: "newer" },
    };
    const older = {
      ...current,
      project: { ...current.project, version: current.project.version + 1, name: "older" },
    };
    useUi.getState().setProject(newer);
    useUi.getState().setProject(older);
    expect(useUi.getState().boot?.project?.project.name).toBe("newer");
  });

  it("opens and closes files; selecting a layer returns to Home", () => {
    useUi.getState().showFile("docs/vision.md", 12);
    expect(useUi.getState().openFile).toEqual({ path: "docs/vision.md", line: 12 });
    expect(useUi.getState().focus).toBe("main");
    useUi.getState().select("architecture");
    expect(useUi.getState().openFile).toBeNull();
    useUi.getState().bumpFile("docs/vision.md");
    useUi.getState().bumpFile("docs/vision.md");
    expect(useUi.getState().fileRevisions["docs/vision.md"]).toBe(2);
  });

  it("retains the chosen binary route when a later snapshot removes the live file", () => {
    useUi.getState().setBoot(sourcesBoot);
    const current = sourcesBoot.project;
    if (!current) throw new Error("source fixture has a project");
    const path = "docs/reference/reference.pdf";
    useUi.getState().showFile(path);
    useUi.getState().setProject({
      ...current,
      project: {
        ...current.project,
        version: current.project.version + 1,
        files: current.project.files.filter((file) => file.path !== path),
      },
    });
    expect(useUi.getState().openFile).toEqual({ path, line: null, binary: true });
    expect(useUi.getState().boot?.project?.project.files.some((file) => file.path === path)).toBe(
      false,
    );
    useUi.getState().showFile("docs/intake.md");
    expect(useUi.getState().openFile).toEqual({ path: "docs/intake.md", line: null });
  });
});
