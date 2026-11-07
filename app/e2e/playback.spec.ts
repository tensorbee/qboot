import { expect, test, type Page } from "@playwright/test";

import { diagramGallery, playbackFirstDiagram } from "../src/ipc/fixtures.gen";
import { readingOrder } from "../src/diagram/order";
import { SIZES, expectAccessible } from "./helpers";

/** The pilot project with vision in playback (fixtures from real engine runs). */
async function openPlayback(page: Page, variant: string, query = "") {
  await page.goto(`/?window=demo&project=${variant}${query}`);
  await expect(page.getByRole("button", { name: /Vision · playback/ })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  await page.keyboard.press("ControlOrMeta+1");
  await expect(page.getByRole("main", { name: "Playback" })).toBeVisible();
  // Narrow windows show the sidebar over the content after ⌘1; close it.
  await page.keyboard.press("Escape");
}

const calls = (page: Page) =>
  page.evaluate(() =>
    (window.__qbootMock?.calls ?? [])
      .filter((c) => c.cmd === "project_run")
      .map((c) => (c.args as { command: unknown }).command),
  );

const canvas = (page: Page) => page.locator(".pb-canvas");

/** Click the first drawn shape of an element (what a pointer would hit). Boxes
 * are clicked on their border: fields and text drawn inside are elements too. */
async function clickElement(page: Page, element: string) {
  const target = page
    .locator(`.pb-canvas [data-element="${element}"]`)
    .locator("rect, polyline, circle, text")
    .first();
  const tag = await target.evaluate((n) => n.tagName.toLowerCase());
  await target.click({ force: true, position: tag === "rect" ? { x: 2, y: 2 } : undefined });
}

const selected = (page: Page) => page.locator(".pb-canvas .dg-selected").first();

for (const [name, size] of Object.entries(SIZES)) {
  test.describe(`${name} ${size.width}×${size.height}`, () => {
    test.use({ viewport: size });

    test("playback with an open question in the legend", async ({ page }) => {
      await openPlayback(page, "playback");
      await expect(page.getByRole("img", { name: "pilot-app in context" })).toBeVisible();
      await expect(page.getByRole("region", { name: "Open questions" })).toBeVisible();
      await page.evaluate(() => document.getAnimations().forEach((a) => a.finish()));
      await expect(page).toHaveScreenshot(`playback-${name}.png`);
      await expectAccessible(page);
    });

    test("selection shows traces and notes in the inspector", async ({ page }) => {
      await openPlayback(page, "playback");
      await clickElement(page, "node:relay");
      const inspector = page.getByRole("complementary", { name: "Inspector" });
      if (!(await inspector.isVisible())) await page.keyboard.press("ControlOrMeta+i");
      await expect(inspector.getByText("node:relay · external node")).toBeVisible();
      await expect(
        inspector.getByText("Does the mail relay need credentials?", { exact: true }),
      ).toBeVisible();
      await page.evaluate(() => document.getAnimations().forEach((a) => a.finish()));
      await expect(page).toHaveScreenshot(`playback-selection-${name}.png`);
      await expectAccessible(page);
    });

    test("diff view after a redraw", async ({ page }) => {
      await openPlayback(page, "redrawn");
      await canvas(page).click({ position: { x: 5, y: 5 } });
      await page.keyboard.press("v");
      const changes = page.getByRole("complementary", { name: /Changes since v1/ });
      await expect(changes).toBeVisible();
      await expect(changes.getByText("node:user")).toBeVisible();
      await expect(page).toHaveScreenshot(`playback-diff-${name}.png`);
      await expectAccessible(page);
    });

    test("view as text", async ({ page }) => {
      await openPlayback(page, "playback");
      await page.getByRole("button", { name: "View as text" }).click();
      await expect(page.getByLabel("context.txt")).toContainText("pilot-app in context");
      await expect(page).toHaveScreenshot(`playback-text-${name}.png`);
    });

    test("before the first drawing", async ({ page }) => {
      await openPlayback(page, "playback-empty");
      await expect(page.getByRole("button", { name: "Draw the Vision diagrams" })).toBeVisible();
      await expect(page).toHaveScreenshot(`playback-empty-${name}.png`);
    });
  });
}

test.describe("every diagram kind in the viewer", () => {
  test.use({ viewport: SIZES.large });
  for (const d of diagramGallery.filter((x) => x.name.endsWith("-small"))) {
    test(d.kind, async ({ page }) => {
      await openPlayback(page, "playback", "&kinds=1");
      await page.getByRole("tab", { name: d.name }).click();
      await expect(page.getByRole("img", { name: d.scene.title })).toBeVisible();
      await page.evaluate(() => document.getAnimations().forEach((a) => a.finish()));
      await expect(page).toHaveScreenshot(`viewer-${d.kind}.png`);
      // Clicking selects the element under the pointer.
      const element = d.scene.items.find((i) => i.type === "box" || i.type === "edge")?.element;
      if (!element) throw new Error(`no element in ${d.name}`);
      await clickElement(page, element);
      await expect(
        page.locator(`.pb-canvas [data-element="${element}"] .dg-selected`).first(),
      ).toBeVisible();
    });
  }
});

test.describe("interaction", () => {
  test.use({ viewport: SIZES.large });

  test("Tab moves the selection in reading order", async ({ page }) => {
    await openPlayback(page, "playback");
    await canvas(page).click({ position: { x: 5, y: 5 } });
    const order: string[] = [];
    for (let i = 0; i < readingOrder(playbackFirstDiagram.scene).length; i++) {
      await page.keyboard.press("Tab");
      const el = await selected(page).evaluate((n) =>
        n.closest("[data-element]")?.getAttribute("data-element"),
      );
      order.push(el ?? "");
    }
    // Reading order: top to bottom, then left to right, each element once.
    expect(new Set(order).size).toBe(order.length);
    expect(order).toEqual(readingOrder(playbackFirstDiagram.scene));
  });

  test("M writes a note on the selected element; A answers its open question", async ({ page }) => {
    await openPlayback(page, "playback");
    await clickElement(page, "edge:mail");
    await page.keyboard.press("m");
    const composer = page.getByLabel("Composer");
    await expect(composer).toHaveAttribute("placeholder", "Note on edge:mail…");
    await composer.fill("The app sends mail through the relay.");
    await page.keyboard.press("Enter");
    await clickElement(page, "node:relay");
    await page.keyboard.press("a");
    await expect(composer).toHaveAttribute("placeholder", "Answer Q-VIS-007…");
    await composer.fill("No credentials; intranet only.");
    await page.keyboard.press("Enter");
    expect(await calls(page)).toEqual([
      {
        type: "mark_diagram",
        layer: "vision",
        diagram: "context",
        element: "edge:mail",
        note: "The app sends mail through the relay.",
      },
      {
        type: "set_answer",
        scope: "vision",
        qid: "Q-VIS-007",
        answer: "No credentials; intranet only.",
      },
    ]);
  });

  test("drawing runs the playback command and shows the result", async ({ page }) => {
    await openPlayback(page, "playback-empty");
    await page.getByRole("button", { name: "Draw the Vision diagrams" }).click();
    await expect(page.getByRole("img", { name: "pilot-app in context" })).toBeVisible();
    expect(await calls(page)).toEqual([{ type: "playback", layer: "vision" }]);
  });
});
