import { expect, test, type Page } from "@playwright/test";
import { SIZES, expectAccessible, expectNoOverflow } from "./helpers";

async function openBacklog(page: Page) {
  await page.goto("/?window=demo&project=backlog");
  await page.getByRole("button", { name: /Backlog ·/ }).click();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("region", { name: "Backlog board" })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
}
const calls = (page: Page) =>
  page.evaluate(() =>
    (window.__qbootMock?.calls ?? [])
      .filter((c) => c.cmd === "project_run")
      .map((c) => (c.args as { command: unknown }).command),
  );

for (const [name, size] of Object.entries(SIZES)) {
  test.describe(`${name} ${size.width}×${size.height}`, () => {
    test.use({ viewport: size });
    test("backlog board and sortable list", async ({ page }) => {
      await openBacklog(page);
      await expect(page.locator(".story-card")).toHaveCount(5);
      await expect(page).toHaveScreenshot(`backlog-board-${name}.png`);
      await expectAccessible(page);
      await expectNoOverflow(page);
      await page.getByRole("button", { name: "List V" }).click();
      await page.getByRole("combobox", { name: "Sort stories" }).selectOption("title");
      await expect(page).toHaveScreenshot(`backlog-list-${name}.png`);
      await expectAccessible(page);
    });
    for (const tab of ["Story", "Questions", "Wireframes", "Tests", "Tasks"]) {
      test(`story refine ${tab}`, async ({ page }) => {
        await openBacklog(page);
        await page.getByRole("button", { name: /STORY-001.*Invite a pilot user/ }).click();
        await page.getByRole("tab", { name: tab, exact: false }).click();
        await expect(
          page.getByRole("heading", { name: "Invite a pilot user", exact: true }),
        ).toBeVisible();
        if (tab === "Wireframes")
          await expect(page.getByRole("img", { name: "story-001-invite" })).toBeVisible();
        if (tab === "Tasks") await page.locator(".refine-task summary").click();
        if (tab === "Tests") await page.locator(".refine-tests summary").first().click();
        await expect(page).toHaveScreenshot(`refine-${tab.toLowerCase()}-${name}.png`);
        await expectAccessible(page);
        await expectNoOverflow(page);
      });
    }
    test("drag in progress and forbidden column", async ({ page }) => {
      await openBacklog(page);
      const source = page.locator(".story-card").filter({ hasText: "STORY-005" });
      await source.dispatchEvent("dragstart");
      await expect(source).toHaveClass(/story-dragging/);
      await expect(page.getByRole("status").filter({ hasText: "Moving STORY-005" })).toBeVisible();
      await expect(page).toHaveScreenshot(`backlog-drag-${name}.png`);
      const ready = page.getByRole("region", { name: "Ready", exact: true });
      await ready.dispatchEvent("drop");
      expect(await calls(page)).not.toContainEqual(
        expect.objectContaining({ type: "reorder_story" }),
      );
      await expectAccessible(page);
    });
  });
}

test("keyboard reorder sends only story and destination", async ({ page }) => {
  await openBacklog(page);
  await page.getByRole("button", { name: /STORY-005.*Retry a failed invitation/ }).focus();
  await page.keyboard.press("Alt+ArrowUp");
  expect(await calls(page)).toContainEqual({
    type: "reorder_story",
    story: "STORY-005",
    before: "STORY-004",
  });
});
