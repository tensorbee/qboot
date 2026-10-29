import { expect, test } from "@playwright/test";

import { expectAccessible, expectNoOverflow, openDemo } from "./helpers";

// Breakpoints (spec/09 §3.3) from the minimum window to 2560×1440.
const CASES = [
  { width: 960, height: 600, mode: "narrow" },
  { width: 1100, height: 700, mode: "rail" },
  { width: 1360, height: 800, mode: "wide" },
  { width: 1920, height: 1080, mode: "wide" },
  { width: 2560, height: 1440, mode: "wide" },
] as const;

for (const c of CASES) {
  test(`${c.width}×${c.height} is ${c.mode} with nothing clipped`, async ({ page }) => {
    await page.setViewportSize({ width: c.width, height: c.height });
    await openDemo(page);
    await expect(page.locator(`.frame-${c.mode}`)).toBeVisible();
    await expectNoOverflow(page);
    if (c.mode === "wide") {
      await expect(page.getByRole("complementary", { name: "Inspector" })).toBeVisible();
      await expect(page.locator(".rail")).toHaveCount(0);
    }
    if (c.mode === "rail") await expect(page.locator(".rail")).toBeVisible();
    if (c.mode === "narrow")
      await expect(page.getByRole("complementary", { name: "Inspector" })).toHaveCount(0);
    await expect(page).toHaveScreenshot(`breakpoint-${c.width}.png`);
    await expectAccessible(page);
  });
}

test("live resize sweep keeps the layout intact", async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 600 });
  await openDemo(page);
  for (let w = 960; w <= 2560; w += 80) {
    await page.setViewportSize({ width: w, height: Math.round(w * 0.6) });
    await expectNoOverflow(page);
  }
});

test("rail expands on focus and hover", async ({ page }) => {
  await page.setViewportSize({ width: 1200, height: 800 });
  await openDemo(page);
  await page.keyboard.press("F6"); // main → composer
  await page.keyboard.press("Shift+F6");
  await page.keyboard.press("Shift+F6"); // → sidebar
  await expect(page.locator(".rail-expanded")).toBeVisible();
  await expect(page).toHaveScreenshot("rail-expanded.png");
});

test("narrow inspector is a slide-over", async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 700 });
  await openDemo(page);
  await page.keyboard.press("ControlOrMeta+i");
  await expect(page.locator(".side-overlay")).toBeVisible();
  await expect(page).toHaveScreenshot("narrow-inspector.png");
  await page.keyboard.press("Escape");
  await expect(page.locator(".side-overlay")).toHaveCount(0);
});
