import AxeBuilder from "@axe-core/playwright";
import { expect, type Page } from "@playwright/test";

export const SIZES = {
  large: { width: 1440, height: 900 },
  small: { width: 1024, height: 700 },
} as const;

export async function openDemo(page: Page, query = "") {
  await page.goto(`/?window=demo${query}`);
  await expect(page.getByRole("button", { name: /Architecture · interviewing/ })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
}

export async function openWelcome(page: Page, query = "") {
  await page.goto(`/?window=welcome${query}`);
  await expect(page.getByText("Open demo project")).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
}

/** No serious or critical axe violations (spec/13 §1). */
export async function expectAccessible(page: Page) {
  const results = await new AxeBuilder({ page }).analyze();
  const bad = results.violations.filter((v) => v.impact === "serious" || v.impact === "critical");
  expect(
    bad.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`),
    JSON.stringify(
      bad.map((v) => ({
        id: v.id,
        nodes: v.nodes.map((n) => ({
          target: n.target,
          checks: n.any.map((c) => ({ id: c.id, data: c.data })),
        })),
      })),
    ),
  ).toEqual([]);
}

/** Nothing scrolls horizontally and nothing is cut off at the window edges. */
export async function expectNoOverflow(page: Page) {
  const overflow = await page.evaluate(() => {
    const doc = document.documentElement;
    const offenders = [
      ...document.querySelectorAll<HTMLElement>(".header > *, .status-bar > *, .card, .pane-title"),
    ]
      .filter((el) => el.getBoundingClientRect().right > window.innerWidth + 0.5)
      .map((el) => el.className);
    return { scroll: doc.scrollWidth - window.innerWidth, offenders };
  });
  expect(overflow).toEqual({ scroll: 0, offenders: [] });
}
