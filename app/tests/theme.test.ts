import { describe, expect, it } from "vitest";

import { resolveTheme, themeVariables } from "../src/theme/theme";
import { COLOR_TOKENS, PALETTES, THEME_NAMES, contrast, type ThemeName } from "../src/theme/tokens";

const SURFACES = ["bg", "surface", "surface_raised"] as const;

function check(
  theme: ThemeName,
  fg: keyof (typeof PALETTES)[ThemeName],
  bg: keyof (typeof PALETTES)[ThemeName],
  min: number,
) {
  const ratio = contrast(PALETTES[theme][fg], PALETTES[theme][bg]);
  const key = `${theme}:${fg}/${bg}`;
  expect(ratio, `${key} = ${ratio.toFixed(2)}`).toBeGreaterThanOrEqual(min);
}

describe("contrast (spec/09 §10)", () => {
  for (const theme of THEME_NAMES) {
    it(`${theme}: body text ≥ 4.5:1`, () => {
      for (const bg of SURFACES)
        for (const fg of ["text", "text_muted"] as const) check(theme, fg, bg, 4.5);
    });
    it(`${theme}: hints, icons and status ≥ 3:1`, () => {
      for (const bg of SURFACES)
        for (const fg of ["text_faint", "accent", "info", "good", "warning", "critical"] as const)
          check(theme, fg, bg, 3);
      check(theme, "accent", "accent_soft", 3);
    });
  }
});

describe("tokens", () => {
  it("every theme defines every colour token, border_focus = accent", () => {
    for (const theme of THEME_NAMES) {
      for (const token of COLOR_TOKENS) expect(PALETTES[theme][token]).toMatch(/^#[0-9A-F]{6}$/);
      expect(PALETTES[theme].border_focus).toBe(PALETTES[theme].accent);
    }
  });

  it("emits CSS variables for colours, soft variants, type and spacing", () => {
    const vars = themeVariables("tensorbee-dark");
    expect(vars["--bg"]).toBe("#0A0A0A");
    expect(vars["--warning-soft"]).toMatch(/^#[0-9a-f]{6}$/);
    expect(vars["--text-md"]).toBe("13px");
    expect(vars["--space-5"]).toBe("16px");
  });

  it("system follows the OS appearance", () => {
    expect(resolveTheme("system")).toBe("tensorbee-dark"); // setup.ts reports dark
    expect(resolveTheme("high-contrast")).toBe("high-contrast");
  });
});
