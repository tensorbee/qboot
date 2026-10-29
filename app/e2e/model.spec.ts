import { expect, test, type Page } from "@playwright/test";

import { SIZES, expectAccessible, openDemo, openWelcome } from "./helpers";

// M2: Doctor, Settings and the live model pill (spec/12 M2, spec/09 §3.4, §5.3, §5.4).

const doctor = (page: Page) => page.getByRole("dialog", { name: "Doctor" });
const settings = (page: Page) => page.getByRole("dialog", { name: "Settings" });
const check = (page: Page, title: string) =>
  doctor(page).getByRole("listitem").filter({ hasText: title });

for (const [name, size] of Object.entries(SIZES)) {
  test.describe(`${name} ${size.width}×${size.height}`, () => {
    test.use({ viewport: size });

    test("doctor running", async ({ page }) => {
      await openDemo(page, "&doctor=hang");
      await page.keyboard.press("ControlOrMeta+d");
      await expect(
        check(page, "Model responds").getByRole("img", { name: "running" }),
      ).toBeVisible();
      await expect(doctor(page).getByRole("status")).toHaveText("Running check 3 of 7…");
      await expect(page).toHaveScreenshot(`doctor-running-${name}.png`);
      await expectAccessible(page);
    });

    test("doctor all pass", async ({ page }) => {
      await openDemo(page);
      await page.keyboard.press("ControlOrMeta+d");
      await expect(doctor(page).getByRole("status")).toContainText("Ready, with 1 warning.");
      await expect(page).toHaveScreenshot(`doctor-pass-${name}.png`);
    });

    test("doctor failure expanded", async ({ page }) => {
      await openDemo(page, "&doctor=fail");
      await page.keyboard.press("ControlOrMeta+d");
      await expect(doctor(page).getByRole("status")).toHaveText(
        "1 check failed. Apply a fix, then re-run.",
      );
      await expect(doctor(page).getByRole("button", { name: "Use 32,768" })).toBeVisible();
      await expect(page).toHaveScreenshot(`doctor-fail-${name}.png`);
      await expectAccessible(page);
    });

    test("settings with a validation error", async ({ page }) => {
      await openDemo(page);
      await page.keyboard.press("ControlOrMeta+,");
      const context = settings(page).getByRole("textbox", { name: "Context" });
      await context.fill("100");
      await context.press("Enter");
      await expect(settings(page).getByRole("alert")).toHaveText(
        "100 is not valid: expected a whole number from 2048 to 1048576",
      );
      await expect(context).toHaveAttribute("aria-invalid", "true");
      await expect(page).toHaveScreenshot(`settings-error-${name}.png`);
      await expectAccessible(page);
    });
  });
}

test.describe("behaviour", () => {
  test.use({ viewport: SIZES.large });

  test("pill shows the live model and opens Doctor", async ({ page }) => {
    await openDemo(page);
    const pill = page.getByRole("button", { name: /^Model online: qwen3\.8:27b 32K 12 T\/S/ });
    await expect(pill).toBeVisible();
    await pill.click();
    await expect(doctor(page)).toBeVisible();
  });

  test("pill turns critical when Rust reports the server offline", async ({ page }) => {
    await openDemo(page);
    await page.evaluate(() =>
      window.__qbootMock?.emit("model_status", {
        health: "offline",
        name: "qwen3.8:27b",
        baseUrl: "http://127.0.0.1:11434/v1",
        contextTokens: 32768,
        tokensPerSecond: null,
        detail: "no server at http://127.0.0.1:11434/v1 — run Doctor",
      }),
    );
    const pill = page.getByRole("button", { name: /^Model offline/ });
    await expect(pill).toHaveClass(/model-offline/);
    await expect(pill.locator(".status-icon")).toHaveClass(/tone-critical/);
  });

  test("a one-click fix saves the setting and re-runs Doctor", async ({ page }) => {
    await openDemo(page, "&doctor=fail");
    await page.keyboard.press("ControlOrMeta+d");
    await doctor(page).getByRole("button", { name: "Use 32,768" }).click();
    await expect(page.getByRole("status").filter({ hasText: "Saved · 32,768" })).toBeVisible();
    const calls = await page.evaluate(() => window.__qbootMock?.calls.map((c) => c.cmd));
    expect(calls?.filter((c) => c === "doctor_run").length).toBeGreaterThanOrEqual(2);
    expect(calls).toContain("settings_set");
  });

  test("⌘R re-runs; closing cancels", async ({ page }) => {
    await openDemo(page, "&doctor=hang");
    await page.keyboard.press("ControlOrMeta+d");
    await expect(doctor(page).getByRole("status")).toHaveText("Running check 3 of 7…");
    await page.keyboard.press("ControlOrMeta+r");
    await page.keyboard.press("Escape");
    await expect(doctor(page)).toHaveCount(0);
    const calls = await page.evaluate(() => window.__qbootMock?.calls.map((c) => c.cmd));
    expect(calls?.filter((c) => c === "doctor_run").length).toBe(2);
    expect(calls).toContain("doctor_cancel");
  });

  test("valid edits are saved and show their source", async ({ page }) => {
    await openDemo(page);
    await page.keyboard.press("ControlOrMeta+,");
    const model = settings(page).getByRole("textbox", { name: "Model", exact: true });
    await model.fill("qwen3.8:27b");
    await model.press("Enter");
    const row = settings(page)
      .locator(".setting")
      .filter({ hasText: "The model name the server lists" });
    await expect(row.getByText("User")).toBeVisible();
    await settings(page).getByRole("tab", { name: "Appearance" }).click();
    await settings(page).getByRole("radio", { name: "Light" }).click();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "tensorbee-light");
    const calls = await page.evaluate(() =>
      window.__qbootMock?.calls.filter((c) => c.cmd === "settings_set").map((c) => c.args),
    );
    expect(calls).toEqual([
      { key: "model.name", value: "qwen3.8:27b" },
      { key: "ui.theme", value: "tensorbee-light" },
    ]);
  });

  test("Welcome offers the model check and the menu opens Doctor and Settings", async ({
    page,
  }) => {
    await openWelcome(page);
    await page.getByRole("button", { name: /Check model connection/ }).click();
    await expect(doctor(page)).toBeVisible();
    await page.keyboard.press("Escape");
    await page.evaluate(() => window.__qbootMock?.menu("settings"));
    await expect(settings(page)).toBeVisible();
  });
});
