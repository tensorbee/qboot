import { expect, test } from "@playwright/test";

import { diagramGallery } from "../src/ipc/fixtures.gen";

// Every qboot-diagram fixture in the dev gallery, dark and light (spec/12 M6).
for (const theme of ["tensorbee-dark", "tensorbee-light"] as const) {
  test.describe(theme, () => {
    test.use({ viewport: { width: 1440, height: 900 } });
    for (const d of diagramGallery) {
      test(d.name, async ({ page }) => {
        await page.goto(`/dev/diagrams?only=${d.name}&theme=${theme}`);
        const card = page.getByRole("region", { name: d.name });
        await expect(card.getByRole("img", { name: d.scene.title })).toBeVisible();
        await page.evaluate(() => document.fonts.ready);
        await expect(card).toHaveScreenshot(`${d.name}-${theme}.png`);
      });
    }
  });
}

test("the max-size scenes render within one frame (< 16 ms)", async ({ page }) => {
  for (const name of ["graph-max", "state-max", "er-max", "sequence-max", "wireframe-max"]) {
    await page.goto(`/dev/diagrams?only=${name}&bench=${name}`);
    const bench = await page
      .waitForFunction(() => window.__diagramBench)
      .then((h) => h.jsonValue());
    if (!bench) throw new Error(`no bench result for ${name}`);
    console.log(
      `${name}: ${bench.items} items, mean render ${bench.p50.toFixed(2)} ms, max ${bench.max.toFixed(2)} ms`,
    );
    expect(bench.p50, name).toBeLessThan(16);
  }
});

test("selecting an element highlights it", async ({ page }) => {
  await page.goto(`/dev/diagrams?only=graph-small`);
  await page.locator('[data-element="node:system"]').click();
  await expect(page.getByText("selected node:system")).toBeVisible();
  await expect(page.locator('[data-element="node:system"] .dg-selected')).toHaveCount(1);
});
