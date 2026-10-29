// Applies tokens as CSS custom properties on <html> (spec/09 §2).

import {
  COLOR_TOKENS,
  FONTS,
  LAYOUT,
  PALETTES,
  RADIUS,
  SHADOW,
  SOFT_TOKENS,
  SPACE,
  TYPE_SCALE,
  isDark,
  mix,
  type ThemeName,
  type ThemeSetting,
} from "./tokens";

const DARK_QUERY = "(prefers-color-scheme: dark)";

/** Resolve `system` to a concrete theme using the OS appearance. */
export function resolveTheme(setting: ThemeSetting): ThemeName {
  if (setting !== "system") return setting;
  const dark = typeof matchMedia === "function" ? matchMedia(DARK_QUERY).matches : true;
  return dark ? "tensorbee-dark" : "tensorbee-light";
}

/** All token values for a theme as CSS custom properties. */
export function themeVariables(name: ThemeName): Record<string, string> {
  const p = PALETTES[name];
  const vars: Record<string, string> = {};
  for (const token of COLOR_TOKENS) vars[`--${token.replace(/_/g, "-")}`] = p[token];
  for (const token of SOFT_TOKENS) vars[`--${token}-soft`] = mix(p.surface, p[token], 0.12);
  vars["--scrim"] = `${p.bg}99`; // bg at 60%
  vars["--hover"] = mix(p.surface, p.surface_raised, 0.5);
  const shadow = isDark(name) ? SHADOW.dark : SHADOW.light;
  vars["--shadow-popover"] = shadow.popover;
  vars["--shadow-modal"] = shadow.modal;
  vars["--font-ui"] = FONTS.ui;
  vars["--font-mono"] = FONTS.mono;
  for (const [key, [size, line, weight]] of Object.entries(TYPE_SCALE)) {
    vars[`--text-${key}`] = `${size}px`;
    vars[`--leading-${key}`] = `${line}px`;
    vars[`--weight-${key}`] = String(weight);
  }
  SPACE.forEach((v, i) => (vars[`--space-${i + 1}`] = `${v}px`));
  for (const [key, v] of Object.entries(RADIUS)) vars[`--radius-${key}`] = `${v}px`;
  vars["--header-height"] = `${LAYOUT.headerHeight}px`;
  vars["--status-height"] = `${LAYOUT.statusHeight}px`;
  vars["--rail-width"] = `${LAYOUT.railWidth}px`;
  vars["--border-width"] = "1px";
  return vars;
}

export function applyTheme(name: ThemeName, root: HTMLElement = document.documentElement): void {
  for (const [k, v] of Object.entries(themeVariables(name))) root.style.setProperty(k, v);
  root.dataset.theme = name;
  root.style.colorScheme = isDark(name) ? "dark" : "light";
}

/** Call `onChange` when the OS appearance changes (for the `system` setting). */
export function watchSystemTheme(onChange: () => void): () => void {
  if (typeof matchMedia !== "function") return () => {};
  const mq = matchMedia(DARK_QUERY);
  mq.addEventListener("change", onChange);
  return () => mq.removeEventListener("change", onChange);
}

export function prefersReducedMotion(): boolean {
  return typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
}
