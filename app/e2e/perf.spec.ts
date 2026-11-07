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

test("a thousand call rows scroll at 60 fps with bounded DOM size", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await openDemo(page, "&calls=many");
  await page.getByRole("option", { name: "Calls", exact: true }).click();
  await expect(page.getByRole("table", { name: "Model calls" })).toHaveAttribute(
    "aria-rowcount",
    "1001",
  );
  const result = await page.evaluate(async () => {
    const viewport = document.querySelector<HTMLElement>(".calls-viewport");
    if (!viewport) throw new Error("No call viewport");
    for (let i = 0; i < 10; i++) await new Promise(requestAnimationFrame);
    const frames: number[] = [];
    let maxRows = 0;
    for (let i = 0; i < 121; i++) {
      frames.push(await new Promise<number>(requestAnimationFrame));
      viewport.scrollTop = ((viewport.scrollHeight - viewport.clientHeight) * i) / 120;
      maxRows = Math.max(maxRows, viewport.querySelectorAll("tbody tr").length);
    }
    const elapsed = (frames.at(-1) ?? Infinity) - (frames[0] ?? 0);
    return {
      fps: (120 * 1000) / elapsed,
      maxRows,
      reachedEnd: viewport.scrollTop + viewport.clientHeight >= viewport.scrollHeight - 1,
    };
  });
  console.log(`1000-row scroll ${result.fps.toFixed(2)} fps; at most ${result.maxRows} DOM rows`);
  // One frame per second is allowed for timestamp quantisation, not dropped work.
  expect(result.fps).toBeGreaterThanOrEqual(59);
  expect(result.maxRows).toBeLessThan(100);
  expect(result.reachedEnd).toBe(true);
});
