import { expect, test } from "@playwright/test";

import { expectAccessible, expectNoOverflow, openWelcome, SIZES } from "./helpers";

test("copied project restoration starts with an explicit preview action", async ({ page }) => {
  await openWelcome(page);
  await expect(page.getByRole("button", { name: /^Restore copied project/ })).toBeVisible();
  await expectAccessible(page);
});

test("unsupported platforms do not offer an unavailable restore action", async ({ page }) => {
  await openWelcome(page, "&restore=unsupported");
  await expect(page.getByRole("button", { name: /^Restore copied project/ })).toBeHidden();
});

test("preview and cancellation never apply repairs", async ({ page }) => {
  await openWelcome(page);
  await page.getByRole("button", { name: /^Restore copied project/ }).click();
  const dialog = page.getByRole("dialog", { name: "Restore copied project" });
  await expect(dialog.getByText("2 verified changes are ready for your review.")).toBeVisible();
  await expect(dialog.getByText("Create an empty private folder")).toBeVisible();
  await expectAccessible(page);
  await expectNoOverflow(page);
  await dialog.getByRole("button", { name: "Cancel", exact: true }).click();
  await expect(dialog).toBeHidden();
  expect(
    await page.evaluate(() =>
      window.__qbootMock?.calls.filter((c) => c.cmd === "apply_restoration"),
    ),
  ).toEqual([]);
});

test("apply uses the displayed preview; opening is a separate action", async ({ page }) => {
  await openWelcome(page);
  await page.getByRole("button", { name: /^Restore copied project/ }).click();
  const dialog = page.getByRole("dialog", { name: "Restore copied project" });
  await dialog.getByRole("button", { name: "Apply verified changes" }).click();
  await expect(dialog.getByRole("status")).toHaveText(
    "Restoration complete. You can now open the project.",
  );
  expect(
    await page.evaluate(() =>
      window.__qbootMock?.calls.filter((c) => c.cmd === "apply_restoration"),
    ),
  ).toEqual([
    {
      cmd: "apply_restoration",
      args: { path: "/projects/copied-onboarding", previewId: "1".repeat(64) },
    },
  ]);
  expect(
    await page.evaluate(() =>
      window.__qbootMock?.calls.filter((c) => c.cmd === "open_project_path"),
    ),
  ).toEqual([]);
  await dialog.getByRole("button", { name: "Open project", exact: true }).click();
  await expect(dialog).toBeHidden();
  expect(
    await page.evaluate(() =>
      window.__qbootMock?.calls.filter((c) => c.cmd === "open_project_path"),
    ),
  ).toEqual([{ cmd: "open_project_path", args: { path: "/projects/copied-onboarding" } }]);
});

test("stale evidence requires a new preview before retry", async ({ page }) => {
  await openWelcome(page, "&restore=stale");
  await page.getByRole("button", { name: /^Restore copied project/ }).click();
  const dialog = page.getByRole("dialog", { name: "Restore copied project" });
  await dialog.getByRole("button", { name: "Apply verified changes" }).click();
  await expect(dialog.getByRole("alert")).toContainText("The project changed after this preview.");
  await expect(dialog.getByRole("button", { name: "Apply verified changes" })).toBeDisabled();
  await dialog.getByRole("button", { name: "Preview again" }).click();
  await expect(dialog.getByRole("alert")).toBeHidden();
  await dialog.getByRole("button", { name: "Apply verified changes" }).click();
  await expect(dialog.getByRole("status")).toContainText("Restoration complete.");
  expect(
    await page.evaluate(() =>
      window.__qbootMock?.calls.filter((c) => c.cmd === "apply_restoration").map((c) => c.args),
    ),
  ).toEqual([
    { path: "/projects/copied-onboarding", previewId: "1".repeat(64) },
    { path: "/projects/copied-onboarding", previewId: "2".repeat(64) },
  ]);
});

test("incomplete restoration is named explicitly", async ({ page }) => {
  await openWelcome(page, "&restore=resume");
  await page.getByRole("button", { name: /^Restore copied project/ }).click();
  const dialog = page.getByRole("dialog", { name: "Restore copied project" });
  await expect(dialog.getByText("Continue the recorded restoration.")).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Continue restoration" })).toBeEnabled();
});

test("unchanged archive needs no repair", async ({ page }) => {
  await openWelcome(page, "&restore=clean");
  await page.getByRole("button", { name: /^Restore copied project/ }).click();
  const dialog = page.getByRole("dialog", { name: "Restore copied project" });
  await expect(dialog.getByText("This copy needs no repairs.")).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Apply verified changes" })).toBeHidden();
  await expect(dialog.getByRole("button", { name: "Open project", exact: true })).toBeEnabled();
});

test("cancelled folder selection and invalid evidence cannot apply", async ({ page }) => {
  await openWelcome(page, "&restore=cancel");
  await page.getByRole("button", { name: /^Restore copied project/ }).click();
  await expect(page.getByRole("dialog")).toBeHidden();
  await openWelcome(page, "&restore=invalid");
  await page.getByRole("button", { name: /^Restore copied project/ }).click();
  await expect(
    page.getByText(
      "A retained project original is missing or changed. This copy cannot be restored.",
    ),
  ).toBeVisible();
  await expect(page.getByRole("dialog")).toBeHidden();
  expect(
    await page.evaluate(() =>
      window.__qbootMock?.calls.filter((c) => c.cmd === "apply_restoration"),
    ),
  ).toEqual([]);
});

for (const [name, size] of Object.entries(SIZES)) {
  test(`restoration preview ${name}`, async ({ page }) => {
    await page.setViewportSize(size);
    await openWelcome(page);
    await page.getByRole("button", { name: /^Restore copied project/ }).click();
    await expect(page.getByRole("dialog", { name: "Restore copied project" })).toBeVisible();
    await expectNoOverflow(page);
    await expectAccessible(page);
    await expect(page).toHaveScreenshot(`restoration-preview-${name}.png`);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toBeHidden();
  });
}
