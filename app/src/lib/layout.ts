// Responsive breakpoints (spec/09 §3.3).

import { LAYOUT } from "../theme/tokens";

export type LayoutMode = "wide" | "rail" | "narrow";

export function layoutMode(width: number): LayoutMode {
  if (width >= LAYOUT.breakpoints.wide) return "wide";
  if (width >= LAYOUT.breakpoints.rail) return "rail";
  return "narrow";
}

export const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
