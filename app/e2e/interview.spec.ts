import { expect, test, type Page } from "@playwright/test";

import { SIZES, expectAccessible, expectNoOverflow } from "./helpers";

/** A pilot project in the vision interview (fixtures from real engine runs). */
async function openInterview(page: Page, variant: string, query = "") {
  await page.goto(`/?window=demo&project=${variant}${query}`);
  await expect(page.getByRole("button", { name: /Vision · interviewing/ })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  await page.keyboard.press("ControlOrMeta+1");
  await expect(page.getByRole("main", { name: "Interview" })).toBeVisible();
  // Inspect the interview itself rather than the narrow-window sidebar overlay.
  await page.keyboard.press("Escape");
}

const calls = (page: Page) =>
  page.evaluate(() =>
    (window.__qbootMock?.calls ?? [])
      .filter((c) => c.cmd === "project_run")
      .map((c) => (c.args as { command: unknown }).command),
  );

// Visual states (spec/12 M5): mixed answers, all answered, round summary,
// coverage inspector, streaming panel, retry, escalation, not yet started.
for (const [name, size] of Object.entries(SIZES)) {
  test.describe(`${name} ${size.width}×${size.height}`, () => {
    test.use({ viewport: size });

    test("interview with mixed answers", async ({ page }) => {
      await openInterview(page, "interview");
      await expect(page.getByText("4 of 6 answered")).toBeVisible();
      await expect(page).toHaveScreenshot(`interview-mixed-${name}.png`);
      await expectAccessible(page);
      await expectNoOverflow(page);
    });

    test("all answered bar", async ({ page }) => {
      await openInterview(page, "answered");
      await expect(page.getByRole("button", { name: /Analyse answers/ })).toBeVisible();
      await expect(page).toHaveScreenshot(`interview-answered-${name}.png`);
      await expectAccessible(page);
    });

    test("round summary", async ({ page }) => {
      await openInterview(page, "answered");
      await page.getByRole("button", { name: /Analyse answers/ }).click();
      await expect(page.getByRole("region", { name: "Round 1 summary" })).toBeVisible();
      await page.evaluate(() => document.getAnimations().forEach((a) => a.finish()));
      await expect(page).toHaveScreenshot(`round-summary-${name}.png`);
      await expectAccessible(page);
    });

    test("coverage inspector", async ({ page }) => {
      await openInterview(page, "analysed");
      const inspector = page.getByRole("list", { name: "Coverage by category" });
      // Narrow windows show the inspector as a slide-over (⌘I).
      if (!(await inspector.isVisible())) await page.keyboard.press("ControlOrMeta+i");
      await inspector.getByRole("button", { name: /actors/ }).click();
      await expect(page.getByText(/Showing Vision ·/)).toBeVisible();
      await expect(page).toHaveScreenshot(`coverage-inspector-${name}.png`);
      await expectAccessible(page);
    });

    test("streaming model panel", async ({ page }) => {
      await page.clock.install({ time: new Date("2026-10-27T09:30:00Z") });
      await page.clock.pauseAt(new Date("2026-10-27T09:30:00Z"));
      await openInterview(page, "answered", "&call=hang");
      await page.getByRole("button", { name: /Analyse answers/ }).click();
      const panel = page.getByRole("region", { name: "Model activity" });
      await expect(panel.getByText("generating")).toBeVisible();
      await expect(panel.getByText(/"category": "goals"/)).toBeVisible();
      // axe needs timers, which the paused clock stops; the panel's roles are
      // checked by the round summary test after the call.
      await expect(page).toHaveScreenshot(`model-streaming-${name}.png`);
    });

    test("retry state", async ({ page }) => {
      await page.clock.install({ time: new Date("2026-10-27T09:30:00Z") });
      await page.clock.pauseAt(new Date("2026-10-27T09:30:00Z"));
      await openInterview(page, "answered", "&call=retry");
      await page.getByRole("button", { name: /Analyse answers/ }).click();
      await expect(page.getByText(/↻ attempt 2 — model.schema_invalid/)).toBeVisible();
      await expect(page).toHaveScreenshot(`model-retry-${name}.png`);
    });

    test("escalation card", async ({ page }) => {
      await openInterview(page, "escalated");
      await expect(page.getByRole("region", { name: "Review needs you" })).toBeVisible();
      await expect(page).toHaveScreenshot(`escalation-${name}.png`);
      await expectAccessible(page);
    });

    test("interview not yet run", async ({ page }) => {
      await openInterview(page, "started");
      await expect(page.getByRole("button", { name: "Run round 1" })).toBeVisible();
      await expect(page).toHaveScreenshot(`interview-start-${name}.png`);
    });
  });
}

test.describe("answering", () => {
  test.use({ viewport: SIZES.large });

  test("keyboard: ⏎ answers in the composer, D defaults, all answered offers analysis", async ({
    page,
  }) => {
    await openInterview(page, "interview");
    await page.getByRole("button", { name: /^Q-VIS-002 ·/ }).click();
    await page.keyboard.press("Enter");
    const composer = page.getByLabel("Composer");
    await expect(composer).toBeFocused();
    await expect(composer).toHaveAttribute("placeholder", "Answer Q-VIS-002…");
    await composer.fill("Who finished and who is stuck.");
    await page.keyboard.press("Enter");
    // The composer moves on to the next unanswered question.
    await expect(composer).toHaveAttribute("placeholder", "Answer Q-VIS-006…");
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: /^Q-VIS-006 ·/ }).click();
    await page.keyboard.press("d");
    await expect(page.getByRole("button", { name: /Analyse answers/ })).toBeVisible();
    expect(await calls(page)).toEqual([
      {
        type: "set_answer",
        scope: "vision",
        qid: "Q-VIS-002",
        answer: "Who finished and who is stuck.",
      },
      { type: "set_answer", scope: "vision", qid: "Q-VIS-006", answer: "default" },
    ]);
  });

  test("options answer with their number; S skips", async ({ page }) => {
    await openInterview(page, "started");
    await page.getByRole("button", { name: "Run round 1" }).click();
    await expect(page.getByText("0 of 6 answered")).toBeVisible();
    await page.getByRole("button", { name: /^Q-VIS-005 ·/ }).click();
    await page.keyboard.press("1");
    await page.getByRole("button", { name: /^Q-VIS-004 ·/ }).click();
    await page.keyboard.press("s");
    const answers = (await calls(page)).filter(
      (c) => (c as { type: string }).type === "set_answer",
    );
    expect(answers).toEqual([
      { type: "set_answer", scope: "vision", qid: "Q-VIS-005", answer: "option: Email" },
      { type: "set_answer", scope: "vision", qid: "Q-VIS-004", answer: "skip" },
    ]);
  });

  test("escalation actions send ResolveEscalation; override is disabled", async ({ page }) => {
    await openInterview(page, "escalated");
    const card = page.getByRole("region", { name: "Review needs you" });
    await expect(card.getByRole("button", { name: "Accept with override" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    await card.getByRole("button", { name: "Retry with a note" }).click();
    await card.getByLabel("Note for the repair").fill("Use only the vision categories.");
    await card.getByRole("button", { name: "Retry with this note" }).click();
    await card.getByRole("button", { name: "Discard" }).click();
    const sent = (await calls(page)).filter(
      (c) => (c as { type: string }).type === "resolve_escalation",
    );
    expect(sent).toEqual([
      {
        type: "resolve_escalation",
        runId: "20261027093000-question_batch-0001",
        action: { type: "retry_with_note", note: "Use only the vision categories." },
      },
      {
        type: "resolve_escalation",
        runId: "20261027093000-question_batch-0001",
        action: { type: "discard" },
      },
    ]);
  });
});
