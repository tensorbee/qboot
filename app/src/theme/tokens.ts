// Design tokens (spec/09 §2). The only place raw colours, sizes and font names
// appear; components use the CSS custom properties emitted by `applyTheme`.

export const COLOR_TOKENS = [
  "bg",
  "surface",
  "surface_raised",
  "border",
  "border_focus",
  "text",
  "text_muted",
  "text_faint",
  "accent",
  "accent_soft",
  "info",
  "good",
  "warning",
  "critical",
  "reasoning",
] as const;

export type ColorToken = (typeof COLOR_TOKENS)[number];
export type Palette = Record<ColorToken, string>;

export type ThemeName = "tensorbee-dark" | "tensorbee-light" | "high-contrast";
export type ThemeSetting = ThemeName | "system";

export const THEME_NAMES: ThemeName[] = ["tensorbee-dark", "tensorbee-light", "high-contrast"];

const palette = (p: Omit<Palette, "border_focus">): Palette => ({ ...p, border_focus: p.accent });

// Monochrome system (spec/09 §2, revised 2026-10-26): black, white and greys carry
// the interface; "accent" is the foreground itself, so emphasis is inversion
// (a solid block of text colour), not a hue. Status colours appear only as
// small square markers and short labels.
export const PALETTES: Record<ThemeName, Palette> = {
  "tensorbee-dark": palette({
    bg: "#0A0A0A",
    surface: "#0A0A0A",
    surface_raised: "#161616",
    border: "#2A2A2A",
    text: "#FAFAFA",
    text_muted: "#A3A3A3",
    text_faint: "#737373",
    accent: "#FAFAFA",
    accent_soft: "#262626",
    info: "#6EA8FE",
    good: "#57B98A",
    warning: "#E8833A",
    critical: "#E5534B",
    reasoning: "#8C7AE6",
  }),
  "tensorbee-light": palette({
    bg: "#FFFFFF",
    surface: "#FFFFFF",
    surface_raised: "#F4F4F4",
    border: "#E2E2E2",
    text: "#0A0A0A",
    text_muted: "#525252",
    text_faint: "#737373",
    accent: "#0A0A0A",
    accent_soft: "#E8E8E8",
    info: "#2C67C7",
    good: "#28794C",
    warning: "#AA5210",
    critical: "#C4352D",
    reasoning: "#6650C8",
  }),
  "high-contrast": palette({
    bg: "#000000",
    surface: "#000000",
    surface_raised: "#1A1A1A",
    border: "#FFFFFF",
    text: "#FFFFFF",
    text_muted: "#E0E0E0",
    text_faint: "#BDBDBD",
    accent: "#FFD400",
    accent_soft: "#403500",
    info: "#7FC8FF",
    good: "#4CFF8F",
    warning: "#FFB000",
    critical: "#FF5C5C",
    reasoning: "#C9B8FF",
  }),
};

/** Status colours that get a `*_soft` background variant (12% on surface). */
export const SOFT_TOKENS = ["info", "good", "warning", "critical"] as const;

export const FONTS = {
  /** Archivo at normal width for UI text; the same family expanded (font-stretch
   *  125%, weight 800, uppercase) is the display voice for titles and labels. */
  ui: '"Archivo Variable", Archivo, -apple-system, BlinkMacSystemFont, sans-serif',
  mono: '"JetBrains Mono", "SF Mono", Menlo, monospace',
};

/** size / line height / weight (spec/09 §2.3). */
export const TYPE_SCALE = {
  xs: [11, 16, 500],
  sm: [12, 18, 400],
  md: [13, 20, 400],
  lg: [15, 22, 600],
  xl: [20, 28, 600],
  "2xl": [28, 36, 650],
} as const;

export const SPACE = [2, 4, 8, 12, 16, 24, 32, 48] as const;
/** Square corners everywhere (spec/09 §2.5). Kept as tokens so the rule lives in one place. */
export const RADIUS = { chip: 0, control: 0, card: 0, modal: 0 } as const;

/** No soft shadows: overlays are framed in the text colour and cast a hard offset block. */
export const SHADOW = {
  dark: { popover: "6px 6px 0 0 #000000", modal: "10px 10px 0 0 #000000" },
  light: { popover: "6px 6px 0 0 #0A0A0A", modal: "10px 10px 0 0 #0A0A0A" },
};

/** Layout constants (spec/09 §3). */
export const LAYOUT = {
  headerHeight: 52,
  statusHeight: 28,
  railWidth: 56,
  sidebar: { default: 240, min: 200, max: 360 },
  inspector: { default: 320, min: 280, max: 440 },
  mainMin: 480,
  breakpoints: { wide: 1360, rail: 1100 },
  composerMaxLines: 6,
} as const;

// ── colour maths ──────────────────────────────────────────────────────────

export function hexToRgb(hex: string): [number, number, number] {
  const n = parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

export function mix(a: string, b: string, t: number): string {
  const [ar, ag, ab] = hexToRgb(a);
  const [br, bg, bb] = hexToRgb(b);
  const m = (x: number, y: number) => Math.round(x + (y - x) * t);
  return `#${[m(ar, br), m(ag, bg), m(ab, bb)].map((v) => v.toString(16).padStart(2, "0")).join("")}`;
}

function luminance(hex: string): number {
  const [r, g, b] = hexToRgb(hex).map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG 2 contrast ratio. */
export function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
}

export function isDark(name: ThemeName): boolean {
  return name !== "tensorbee-light";
}
