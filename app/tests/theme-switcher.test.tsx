import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { ThemeSwitcher } from "../src/components/ThemeSwitcher";
import { ipc } from "../src/ipc/client";
import { defaultSettings } from "../src/ipc/fixtures.gen";
import { useUi } from "../src/store/ui";

const initial = useUi.getState();
beforeEach(() => useUi.setState(initial, true));
afterEach(() => vi.restoreAllMocks());

it("saves through IPC and prevents overlapping theme writes", async () => {
  let finish: (value: typeof defaultSettings) => void = () => {};
  const save = vi.spyOn(ipc, "settingsSet").mockImplementation(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  render(<ThemeSwitcher />);
  const select = screen.getByRole("combobox", { name: "Theme" });
  fireEvent.change(select, { target: { value: "tensorbee-light" } });
  expect(useUi.getState().theme).toBe("tensorbee-light");
  expect(select).toHaveProperty("disabled", true);
  useUi.getState().toggleTheme();
  expect(save).toHaveBeenCalledTimes(1);
  expect(save).toHaveBeenCalledWith("ui.theme", "tensorbee-light");
  finish({ ...defaultSettings, ui: { ...defaultSettings.ui, theme: "tensorbee-light" } });
  await waitFor(() => expect(select).toHaveProperty("disabled", false));
});

it("restores the previous theme and reports a failed save", async () => {
  vi.spyOn(ipc, "settingsSet").mockRejectedValue({ message: "Config is read-only" });
  render(<ThemeSwitcher />);
  fireEvent.change(screen.getByRole("combobox", { name: "Theme" }), {
    target: { value: "high-contrast" },
  });
  await waitFor(() => expect(useUi.getState().themeSaving).toBe(false));
  expect(useUi.getState().themeSetting).toBe("tensorbee-dark");
  expect(useUi.getState().toasts.at(-1)?.text).toBe("Could not save theme: Config is read-only");
});
