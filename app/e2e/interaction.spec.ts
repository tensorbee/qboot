import { expect, test, type Page } from "@playwright/test";

import { openDemo } from "./helpers";

test.use({ viewport: { width: 1440, height: 900 } });

const focusedRegion = (page: Page) =>
  page.evaluate(
    () => document.activeElement?.closest<HTMLElement>("[data-region]")?.dataset.region ?? null,
  );

test("F6 cycles sidebar → main → composer → inspector", async ({ page }) => {
  await openDemo(page);
  const seen: (string | null)[] = [];
  for (let i = 0; i < 4; i++) {
    await page.keyboard.press("F6");
    seen.push(await focusedRegion(page));
  }
  expect(seen).toEqual(["composer", "inspector", "sidebar", "main"]);
  // Focus is visible on the focused pane.
  await expect(page.locator("main.pane-focused")).toBeVisible();
});

test("theme toggles live with no reload", async ({ page }) => {
  await openDemo(page);
  await page.keyboard.press("ControlOrMeta+Shift+t");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "tensorbee-light");
  await page.keyboard.press("ControlOrMeta+Shift+t");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "tensorbee-dark");
});

test("palette runs the selected command", async ({ page }) => {
  await openDemo(page);
  await page.keyboard.press("ControlOrMeta+k");
  await page.keyboard.type("insp");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("complementary", { name: "Inspector" })).toHaveCount(0);
  await page.keyboard.press("ControlOrMeta+k");
  await page.keyboard.type("zzz");
  await expect(page.getByText("No matching commands")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("stepper click selects the layer", async ({ page }) => {
  await openDemo(page);
  await page.getByRole("button", { name: /Contracts · not started/ }).click();
  await expect(page.getByRole("option", { name: /Contracts/ })).toHaveAttribute(
    "aria-selected",
    "true",
  );
  await expect(page.getByRole("complementary", { name: "Inspector" })).toContainText(
    "Starts after Architecture is approved.",
  );
});

test("dragging a divider resizes and saves the pane", async ({ page }) => {
  await openDemo(page);
  const divider = page.getByRole("separator", { name: "Resize sidebar" });
  const box = await divider.boundingBox();
  if (!box) throw new Error("divider not laid out");
  await page.mouse.move(box.x + box.width / 2, box.y + 200);
  await page.mouse.down();
  await page.mouse.move(box.x + 60, box.y + 200, { steps: 4 });
  await page.mouse.up();
  await expect(page.locator(".sidebar")).toHaveCSS("width", "300px");
  // Below the minimum clamps to 200.
  const box2 = await divider.boundingBox();
  if (!box2) throw new Error("divider not laid out");
  await page.mouse.move(box2.x - 1, box2.y + 200);
  await page.mouse.down();
  await page.mouse.move(box2.x - 400, box2.y + 200, { steps: 4 });
  await page.mouse.up();
  await expect(page.locator(".sidebar")).toHaveCSS("width", "200px");
});

test("composer: / completion, Enter runs, unknown command warns", async ({ page }) => {
  await openDemo(page);
  const box = page.getByLabel("Composer");
  await box.fill("/hel");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Help" })).toBeVisible();
  await page.keyboard.press("Escape");
  await box.fill("deploy");
  await box.press("Enter");
  await expect(page.getByRole("status").filter({ hasText: "No command “deploy”" })).toBeVisible();
});

test("toasts dismiss themselves after 4 s", async ({ page }) => {
  await openDemo(page);
  await page.keyboard.press("ControlOrMeta+Shift+t");
  const toast = page.getByRole("status").filter({ hasText: "Theme" });
  await expect(toast).toBeVisible();
  await expect(toast).toHaveCount(0, { timeout: 6000 });
});
