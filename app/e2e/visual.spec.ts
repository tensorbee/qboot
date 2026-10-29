import { expect, test } from "@playwright/test";

import { SIZES, expectAccessible, openDemo, openWelcome } from "./helpers";

// Every screen at 1440×900 and 1024×700, dark (spec/09 §5, spec/13 §2).
for (const [name, size] of Object.entries(SIZES)) {
  test.describe(`${name} ${size.width}×${size.height}`, () => {
    test.use({ viewport: size });

    test("launch screen", async ({ page }) => {
      await page.goto("/?window=demo&bootDelay=5000");
      await expect(page.locator(".launch-visible")).toBeVisible();
      await expect(page).toHaveScreenshot(`launch-${name}.png`);
    });

    test("welcome", async ({ page }) => {
      await openWelcome(page);
      await expect(page).toHaveScreenshot(`welcome-${name}.png`);
      await expectAccessible(page);
    });

    test("demo home", async ({ page }) => {
      await openDemo(page);
      await expect(page).toHaveScreenshot(`home-${name}.png`);
      await expectAccessible(page);
    });

    test("help", async ({ page }) => {
      await openDemo(page);
      await page.keyboard.press("Shift+?");
      await expect(page.getByRole("dialog", { name: "Help" })).toBeVisible();
      await expect(page).toHaveScreenshot(`help-${name}.png`);
      await expectAccessible(page);
    });

    test("command palette", async ({ page }) => {
      await openDemo(page);
      await page.keyboard.press("ControlOrMeta+k");
      await expect(page.getByPlaceholder("Search commands")).toBeFocused();
      await expect(page).toHaveScreenshot(`palette-${name}.png`);
      await page.keyboard.type("th");
      await expect(page).toHaveScreenshot(`palette-filtered-${name}.png`);
      await expectAccessible(page);
    });

    test("toast", async ({ page }) => {
      await openDemo(page);
      await page.keyboard.press("ControlOrMeta+Shift+t");
      await expect(
        page.getByRole("status").filter({ hasText: "Theme · tensorbee-light" }),
      ).toBeVisible();
      await expect(page).toHaveScreenshot(`toast-${name}.png`);
    });

    test("confirm dialog", async ({ page }) => {
      await openDemo(page);
      await page.getByLabel("Composer").fill("draft answer");
      await page.keyboard.press("ControlOrMeta+q");
      await expect(page.getByRole("dialog", { name: "Quit qboot?" })).toBeVisible();
      await expect(page.getByRole("button", { name: /Quit/ })).toBeFocused();
      await expect(page).toHaveScreenshot(`dialog-${name}.png`);
      await expectAccessible(page);
    });

    test("inspector on a layer", async ({ page }) => {
      await openDemo(page);
      await page.keyboard.press("ControlOrMeta+2");
      if (size.width < 1100) await page.keyboard.press("ControlOrMeta+i");
      // An interviewing layer: the coverage table (spec/09 §5.6).
      await expect(page.getByRole("complementary", { name: "Inspector" })).toContainText(
        "Coverage",
      );
      await expect(page).toHaveScreenshot(`inspector-architecture-${name}.png`);
    });

    test("composer completion", async ({ page }) => {
      await openDemo(page);
      await page.getByLabel("Composer").fill("/");
      await expect(page.getByRole("listbox", { name: "Commands" })).toBeVisible();
      await expect(page).toHaveScreenshot(`composer-completion-${name}.png`);
    });

    test("error boundary", async ({ page }) => {
      await page.goto("/?window=demo&test=render-error");
      await expect(page.getByRole("alert")).toContainText("The Home screen hit an error");
      await expect(page).toHaveScreenshot(`error-${name}.png`);
    });
  });
}

// Light and high-contrast for the main screens (spec/13 §1).
for (const theme of ["tensorbee-light", "high-contrast"] as const) {
  test(`${theme} home and welcome`, async ({ page }) => {
    await page.setViewportSize(SIZES.large);
    await openDemo(page, `&theme=${theme}`);
    await expect(page).toHaveScreenshot(`home-${theme}.png`);
    await expectAccessible(page);
    await openWelcome(page, `&theme=${theme}`);
    await expect(page).toHaveScreenshot(`welcome-${theme}.png`);
  });
}
