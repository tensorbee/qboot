import { expect, test, type Page } from "@playwright/test";

import { draftReviewBoot } from "../src/ipc/fixtures.gen";

import { SIZES, expectAccessible } from "./helpers";

/** The pilot project with the vision document in review (fixtures from real
 * engine runs on the mock model): a redraft, one verified finding, one dropped,
 * and a hand-added statement with no trace. */
async function openReview(page: Page, query = "") {
  await page.goto(`/?window=demo&project=drafting${query}`);
  await expect(page.getByRole("button", { name: /Vision · review/ })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  await page.keyboard.press("ControlOrMeta+1");
  await expect(page.getByRole("main", { name: "Document review" })).toBeVisible();
  // Narrow windows show the sidebar over the content after ⌘1; close it.
  await page.keyboard.press("Escape");
  await expect(page.getByRole("region", { name: "Contents of docs/vision.md" })).toContainText(
    "VISION — PILOT-APP",
    { ignoreCase: true },
  );
}

const calls = (page: Page) =>
  page.evaluate(() =>
    (window.__qbootMock?.calls ?? [])
      .filter((c) => c.cmd === "project_run")
      .map((c) => (c.args as { command: unknown }).command),
  );

const body = (page: Page) => page.getByRole("region", { name: "Contents of docs/vision.md" });

async function inspector(page: Page) {
  const panel = page.getByRole("complementary", { name: "Inspector" });
  if (!(await panel.isVisible())) await page.keyboard.press("ControlOrMeta+i");
  return panel;
}

/** Finish one-off animations (spinners repeat forever and cannot finish). */
const settle = (page: Page) =>
  page.evaluate(() =>
    document.getAnimations().forEach((a) => {
      if (a.effect?.getComputedTiming().iterations !== Infinity) a.finish();
    }),
  );

for (const [name, size] of Object.entries(SIZES)) {
  test.describe(`${name} ${size.width}×${size.height}`, () => {
    test.use({ viewport: size });

    test("document review with gutter marks and findings", async ({ page }) => {
      await openReview(page);
      const doc = body(page);
      await expect(doc.getByRole("img", { name: "untraced statement" })).toHaveCount(1);
      await expect(doc.getByRole("img", { name: "changed since the last draft" })).toHaveCount(2);
      await expect(doc.getByRole("button", { name: /major review finding/ })).toHaveCount(1);
      await expect(page).toHaveScreenshot(`document-review-${name}.png`);
      await expectAccessible(page);
    });

    test("selected finding and trace in the inspector", async ({ page }) => {
      await openReview(page);
      await body(page).click({ position: { x: 5, y: 5 } });
      await page.keyboard.press("j");
      await page.keyboard.press("Enter");
      await page.keyboard.press("t");
      const panel = await inspector(page);
      await expect(panel.getByText("R-VIS-002", { exact: true })).toBeVisible();
      await expect(panel.getByRole("button", { name: /Repair this/ })).toBeVisible();
      await expect(page.locator(".dr-row-on")).toContainText("Users who stall go unnoticed");
      await settle(page);
      await expect(page).toHaveScreenshot(`document-finding-${name}.png`);
      await expectAccessible(page);
    });

    test("approval dialog with a failing gate", async ({ page }) => {
      await openReview(page);
      await page.getByRole("button", { name: /Approve…/ }).click();
      const dialog = page.getByRole("dialog", { name: "Approve Vision" });
      await expect(dialog.getByText("docs/vision.md:21: untraced")).toBeVisible();
      await expect(dialog.getByRole("button", { name: /Fix first issue/ })).toBeVisible();
      await expect(dialog).toContainText(/Freezes 4 files · sha256:3b1f…a9/);
      await settle(page);
      await expect(page).toHaveScreenshot(`approve-fail-${name}.png`);
      await expectAccessible(page);
    });

    test("approval passes and the stepper turns approved", async ({ page }) => {
      await openReview(page, "&approval=pass");
      await body(page).click({ position: { x: 5, y: 5 } });
      await page.keyboard.press("ControlOrMeta+Enter");
      const dialog = page.getByRole("dialog", { name: "Approve Vision" });
      const approve = dialog.getByRole("button", { name: /^Approve/ });
      await expect(approve).toBeVisible();
      await expect(dialog.getByRole("img", { name: "failed" })).toHaveCount(0);
      await settle(page);
      await expect(page).toHaveScreenshot(`approve-pass-${name}.png`);
      await expectAccessible(page);
      await approve.click();
      await expect(dialog.getByRole("status")).toContainText("Vision approved");
      await expect(dialog).toBeHidden();
      await expect(page.getByRole("button", { name: /Vision · approved/ })).toBeVisible();
      await page.keyboard.press("ControlOrMeta+0");
      await settle(page);
      await expect(page).toHaveScreenshot(`approved-${name}.png`);
    });
  });
}

test.describe("document review actions", () => {
  test.use({ viewport: SIZES.large });

  test("F repairs with the selected finding, Q asks instead", async ({ page }) => {
    await openReview(page);
    await body(page).click({ position: { x: 5, y: 5 } });
    await page.keyboard.press("j");
    await page.keyboard.press("q");
    await page.keyboard.press("f");
    const panel = draftReviewBoot.project?.project.drafting?.review;
    if (!panel?.findings[0]) throw new Error("Fixture needs a displayed finding");
    await expect
      .poll(async () => (await calls(page)).filter((c) => (c as { type: string }).type !== "check"))
      .toEqual([
        {
          type: "ask_finding",
          layer: "vision",
          finding: 0,
          artifact: panel.artifact,
          expectedRunId: panel.runId,
          expectedFinding: panel.findings[0],
        },
        { type: "redraft", layer: "vision", note: null, finding: 0 },
      ]);
  });

  test("a redraft note goes through the composer", async ({ page }) => {
    await openReview(page);
    await page.getByRole("button", { name: "Redraft with a note" }).click();
    const composer = page.getByRole("textbox", { name: "Composer" });
    await expect(composer).toBeFocused();
    await expect(composer).toHaveAttribute("placeholder", "What the redraft should change…");
    await composer.fill("Name the coordinator's weekly check.");
    await page.keyboard.press("Enter");
    await expect
      .poll(() => calls(page))
      .toContainEqual({
        type: "redraft",
        layer: "vision",
        note: "Name the coordinator's weekly check.",
        finding: null,
      });
  });

  test("fix first issue opens the untraced line", async ({ page }) => {
    await openReview(page);
    await page.getByRole("button", { name: /Approve…/ }).click();
    await page.getByRole("button", { name: /Fix first issue/ }).click();
    // The viewer opens the file at the failing line (the mock serves the demo's file).
    await expect(page.getByRole("main", { name: "File" })).toBeVisible();
    await expect(page.locator(".viewer-path")).toHaveText("docs/vision.md");
    await expect(page.locator('[data-line="21"], .doc-target').first()).toBeVisible();
  });

  test("playback offers drafting only when its gates pass", async ({ page }) => {
    await page.goto("/?window=demo&project=playback");
    await expect(page.getByRole("button", { name: /Vision · playback/ })).toBeVisible();
    await page.keyboard.press("ControlOrMeta+1");
    await page.keyboard.press("Escape");
    const draftButton = page.getByRole("button", { name: /Draft documents/ });
    await expect(draftButton).toHaveAttribute("aria-disabled", "true");
    await draftButton.hover();
    await expect(page.getByRole("tooltip")).toContainText("G4");
  });
});
