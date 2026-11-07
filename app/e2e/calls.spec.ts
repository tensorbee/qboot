import { expect, test } from "@playwright/test";
import { SIZES, openDemo, expectAccessible, expectNoOverflow } from "./helpers";

for (const [name, size] of Object.entries(SIZES)) {
  test.describe(`${name} call history`, () => {
    test.use({ viewport: size });
    test("inspect retries, validation and scenario export", async ({ page }) => {
      await openDemo(page);
      await page.getByRole("option", { name: "Calls", exact: true }).click();
      await expect(page.getByRole("table", { name: "Model calls" })).toBeVisible();
      await expect(page).toHaveScreenshot(`calls-list-${name}.png`);
      await expectAccessible(page);
      await page.getByRole("button", { name: /interviewer: open call/ }).click();
      await expect(page.getByRole("tabpanel")).toContainText("Ask one design question");
      await page.getByRole("tab", { name: "Output", exact: true }).click();
      await expect(page.getByRole("tabpanel")).toContainText("not valid JSON");
      await page.getByLabel("Attempt", { exact: true }).selectOption({ label: "2" });
      await expect(page.getByRole("tabpanel")).toContainText('"questions"');
      await page.getByRole("tab", { name: "Validation", exact: true }).click();
      await expect(page.getByRole("tabpanel")).toContainText('"error": null');
      await expect(page).toHaveScreenshot(`calls-detail-${name}.png`);
      await expectAccessible(page);
      await expectNoOverflow(page);
      await page.getByRole("button", { name: "Export as test scenario…" }).click();
      await expect(page.getByRole("status").filter({ hasText: "Scenario exported" })).toBeVisible();
    });
  });
}

test("call history virtualizes large logs and filters", async ({ page }) => {
  await openDemo(page, "&calls=many");
  await page.getByRole("option", { name: "Calls", exact: true }).click();
  await expect(page.getByRole("table")).toHaveAttribute("aria-rowcount", "1001");
  expect(await page.getByRole("button", { name: /interviewer: open call/ }).count()).toBeLessThan(
    100,
  );
  await page.getByLabel("Filter calls").fill("repairer");
  await expect(page.getByText("No calls match this filter.")).toBeVisible();
  await expectAccessible(page);
});

test("empty calls explain how to populate history", async ({ page }) => {
  await openDemo(page, "&calls=empty");
  await page.getByRole("option", { name: "Calls", exact: true }).click();
  await expect(page.getByText(/No model calls recorded yet/)).toBeVisible();
  await expectAccessible(page);
});
