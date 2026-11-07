import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";

import { TooltipProvider } from "../src/components/Tooltip";
import { demoBoot } from "../src/ipc/fixtures.gen";
import { Composer, completions } from "../src/layout/Composer";
import { Sidebar } from "../src/layout/Sidebar";
import { useUi } from "../src/store/ui";

const initial = useUi.getState();
beforeEach(() => useUi.setState(initial, true));

describe("Composer", () => {
  it("completes commands after /", () => {
    expect(completions("/th", true).map((m) => m.command.id)[0]).toBe("toggle-theme");
    expect(completions("hello", true)).toEqual([]);
    expect(completions("/the me", true)).toEqual([]);
  });

  it("runs a typed command and records history", () => {
    render(<Composer mode="wide" hasProject />);
    const box = screen.getByLabelText("Composer");
    fireEvent.focus(box);
    fireEvent.change(box, { target: { value: "help" } });
    fireEvent.keyDown(box, { key: "Enter" });
    expect(useUi.getState().overlay).toBe("help");
    expect(useUi.getState().composer.history).toEqual(["help"]);
  });

  it("warns about unknown commands and keeps the text", () => {
    render(<Composer mode="wide" hasProject />);
    const box = screen.getByLabelText("Composer");
    fireEvent.change(box, { target: { value: "deploy" } });
    fireEvent.keyDown(box, { key: "Enter" });
    expect(useUi.getState().toasts.at(-1)?.level).toBe("warning");
    expect(useUi.getState().composer.text).toBe("deploy");
  });

  it("shift+Enter does not submit", () => {
    render(<Composer mode="wide" hasProject />);
    const box = screen.getByLabelText("Composer");
    fireEvent.change(box, { target: { value: "help" } });
    fireEvent.keyDown(box, { key: "Enter", shiftKey: true });
    expect(useUi.getState().overlay).toBeNull();
  });
});

describe("Sidebar", () => {
  it("moves the selection with arrows and j/k", () => {
    const view = demoBoot.project;
    if (!view) throw new Error("demo fixture has a project");
    render(
      <TooltipProvider>
        <Sidebar view={view} width={240} />
      </TooltipProvider>,
    );
    const list = screen.getByRole("listbox", { name: "Project" });
    act(() => {
      fireEvent.keyDown(list, { key: "ArrowDown" });
      fireEvent.keyDown(list, { key: "j" });
    });
    expect(useUi.getState().selected).toBe("architecture");
    act(() => {
      fireEvent.keyDown(list, { key: "End" });
    });
    expect(useUi.getState().selected).toBe("calls");
    expect(screen.getByRole("option", { name: /Calls/ }).getAttribute("aria-selected")).toBe(
      "true",
    );
    act(() => fireEvent.keyDown(list, { key: "ArrowUp" }));
    expect(useUi.getState().selected).toBe("sprint0");
  });
});
