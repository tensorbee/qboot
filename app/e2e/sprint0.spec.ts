import { expect, test } from "@playwright/test";
import { SIZES, expectAccessible, expectNoOverflow, openDemo } from "./helpers";

for (const [name, size] of Object.entries(SIZES)) {
  test.describe(`${name} Sprint 0`, () => {
    test.use({ viewport: size });
    test("review the plan and accepted code task", async ({ page }) => {
      await page.goto("/?window=demo&project=sprint-ready");
      await page.getByRole("option", { name: /Sprint 0/ }).click();
      await expect(page.getByText("Sprint 0 is ready.", { exact: false })).toBeVisible();
      await page.evaluate(() => document.fonts.ready);
      await expect(page).toHaveScreenshot(`sprint0-ready-${name}.png`);
      await expectAccessible(page);
      await page.getByRole("button", { name: /TASK-001 Connect the arithmetic path/ }).click();
      await expect(page.getByRole("region", { name: "Frozen tests" })).toContainText(
        "Every named test compiled and failed",
      );
      await expect(
        page.getByRole("button", { name: "Implementation accepted", exact: true }),
      ).toBeDisabled();
      if (name === "small") await page.keyboard.press("ControlOrMeta+i");
      await expect(page.getByRole("region", { name: /Review of.*tests/ })).toBeVisible();
      await expect(page).toHaveScreenshot(`sprint0-task-${name}.png`);
      await expectAccessible(page);
      await expectNoOverflow(page);
    });
  });
}

test("planning stays blocked until the design is approved", async ({ page }) => {
  await openDemo(page);
  await page.getByRole("option", { name: /Sprint 0/ }).click();
  await expect(page.getByRole("button", { name: "Plan Sprint 0", exact: true })).toBeDisabled();
  await expect(page.getByRole("region", { name: "Sprint 0 content" })).toContainText(
    "Approve all four design layers",
  );
  await expectAccessible(page);
});

test("continue sends a Sprint 0 command and renders the returned state", async ({ page }) => {
  await page.goto("/?window=demo&project=sprint-planned");
  await page.getByRole("option", { name: /Sprint 0/ }).click();
  await page.getByRole("button", { name: "Continue Sprint 0 and verify", exact: true }).click();
  await expect(page.getByText("Sprint 0 is ready.", { exact: false })).toBeVisible();
  const calls = await page.evaluate(() => window.__qbootMock?.calls);
  expect(calls).toContainEqual({ cmd: "project_run", args: { command: { type: "plan_sprint0" } } });
});

for (const [name, size] of Object.entries(SIZES)) {
  test.describe(`${name} plan approval`, () => {
    test.use({ viewport: size });
    test("preview then explicitly approve without running tasks", async ({ page }) => {
      await page.goto("/?window=demo&project=sprint-proposed");
      await page.getByRole("option", { name: /Sprint 0/ }).click();
      const preview = page.getByRole("region", { name: "Plan proposal" });
      await expect(
        preview.getByRole("button", { name: "Approve plan", exact: true }),
      ).toBeEnabled();
      await expect(preview).toContainText("Preview SHA-256");
      await preview.getByText("sprints/sprint-0/tasks/TASK-001.md", { exact: true }).click();
      await expect(preview).toContainText("Expose the approved addition function");
      await page.evaluate(() => document.fonts.ready);
      await page.getByRole("region", { name: "Sprint 0 content" }).evaluate((node) => {
        node.scrollTop = 0;
      });
      await expect(page).toHaveScreenshot(`sprint0-proposal-${name}.png`);
      await expectAccessible(page);
      await expectNoOverflow(page);
      await preview.getByRole("button", { name: "Approve plan", exact: true }).click();
      await expect(preview).toHaveCount(0);
      await expect(
        page.getByRole("button", { name: "Continue Sprint 0 and verify" }),
      ).toBeEnabled();
      await expect(
        page.getByRole("button", { name: /TASK-001 Connect the arithmetic path/ }),
      ).toContainText("not started");
      const calls = await page.evaluate(() => window.__qbootMock?.calls);
      const commands = calls?.filter((call) => call.cmd === "project_run");
      expect(commands).toHaveLength(1);
      expect(commands?.[0]?.args).toMatchObject({
        command: { type: "approve_sprint0", hash: expect.any(String), runId: expect.any(String) },
      });
    });
  });
}

test("plan approval is available offline while generation and execution wait", async ({ page }) => {
  await page.goto("/?window=demo&project=sprint-proposed&model=offline");
  await page.getByRole("option", { name: /Sprint 0/ }).click();
  await expect(page.getByRole("button", { name: "Generate another proposal" })).toBeDisabled();
  await page.getByRole("button", { name: "Approve plan", exact: true }).click();
  await expect(page.getByRole("button", { name: "Continue Sprint 0 and verify" })).toBeDisabled();
});

test("stale preview explains why approval is blocked and can be regenerated", async ({ page }) => {
  await page.goto("/?window=demo&project=sprint-stale-proposal");
  await page.getByRole("option", { name: /Sprint 0/ }).click();
  const preview = page.getByRole("region", { name: "Plan proposal" });
  await expect(preview).toContainText("preview inputs changed");
  await expect(preview.getByRole("button", { name: "Approve plan", exact: true })).toBeDisabled();
  await page.getByRole("button", { name: "Generate another proposal" }).click();
  await expect(preview.getByRole("button", { name: "Approve plan", exact: true })).toBeEnabled();
  const calls = await page.evaluate(() => window.__qbootMock?.calls);
  expect(calls).toContainEqual({
    cmd: "project_run",
    args: { command: { type: "propose_sprint0" } },
  });
});

test("a proposed plan link opens its unpublished task preview", async ({ page }) => {
  await page.goto("/?window=demo&project=sprint-proposed");
  await page.getByRole("option", { name: /Sprint 0/ }).click();
  const preview = page.getByRole("region", { name: "Plan proposal" });
  await preview.getByRole("button", { name: "TASK-001", exact: true }).click();
  await expect(
    preview.getByText("sprints/sprint-0/tasks/TASK-001.md", { exact: true }),
  ).toBeFocused();
  await expect(
    preview.getByRole("heading", { name: "TASK-001 Connect the arithmetic path", exact: true }),
  ).toBeVisible();
  const calls = await page.evaluate(() => window.__qbootMock?.calls);
  expect(calls?.some((call) => call.cmd === "project_view")).toBe(false);
});
