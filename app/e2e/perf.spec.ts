import { expect, test } from "@playwright/test";

import { openDemo } from "./helpers";

// Input to next paint < 16 ms p95 (spec/09 §11): the main-thread work for a key
// press (handler, React render, style and layout) must finish inside one
// 60 Hz frame, so the very next paint shows the result.
test("key press work fits in one frame (p95 < 16 ms)", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await openDemo(page);
  await page.keyboard.press("ControlOrMeta+1"); // focus the sidebar list
  const samples = await page.evaluate(async () => {
    const list = document.querySelector<HTMLElement>('[role="listbox"][aria-label="Project"]');
    if (!list) throw new Error("no sidebar list");
    const times: number[] = [];
    for (let i = 0; i < 60; i++) {
      const key = i % 12 < 6 ? "ArrowDown" : "ArrowUp";
      const t0 = performance.now();
      list.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
      await Promise.resolve(); // let React flush the discrete update
      document.body.getBoundingClientRect(); // force style and layout
      times.push(performance.now() - t0);
      await new Promise<void>((r) => requestAnimationFrame(() => r()));
    }
    return times.sort((a, b) => a - b);
  });
  const p95 = samples[Math.floor(samples.length * 0.95)] ?? Infinity;
  console.log(`key-to-frame work p50 ${samples[30]?.toFixed(2)} ms, p95 ${p95.toFixed(2)} ms`);
  expect(p95).toBeLessThan(16);
});

test("opening the palette and help causes no long tasks", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await openDemo(page);
  await page.evaluate(() => {
    (window as unknown as { longTasks: number[] }).longTasks = [];
    new PerformanceObserver((list) => {
      for (const e of list.getEntries())
        (window as unknown as { longTasks: number[] }).longTasks.push(e.duration);
    }).observe({ type: "longtask", buffered: false });
  });
  for (let i = 0; i < 5; i++) {
    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.press("Escape");
    await page.keyboard.press("Shift+?");
    await page.keyboard.press("Escape");
  }
  const longTasks = await page.evaluate(
    () => (window as unknown as { longTasks: number[] }).longTasks,
  );
  expect(longTasks).toEqual([]);
});
