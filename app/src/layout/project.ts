// Derived display data for layers. Workflow rules (current layer, next step)
// come from Rust in ProjectView; this only maps them to labels and icons.

import type { Layer, LayerSnapshot, ProjectView } from "../ipc/bindings.gen";
import type { Status } from "../components/primitives";
import { shortDate } from "../lib/format";
import type { NavItem } from "../store/ui";

export const LAYERS: Layer[] = ["vision", "architecture", "contracts", "backlog"];

export const LAYER_NAMES: Record<Layer, string> = {
  vision: "Vision",
  architecture: "Architecture",
  contracts: "Contracts",
  backlog: "Backlog",
};

export const LAYER_CODES: Record<Layer, string> = {
  vision: "VIS",
  architecture: "ARC",
  contracts: "CON",
  backlog: "BLG",
};

export const itemName = (item: NavItem) =>
  item === "sources"
    ? "Sources"
    : item === "home"
      ? "Home"
      : item === "sprint0"
        ? "Sprint 0"
        : item === "calls"
          ? "Calls"
          : LAYER_NAMES[item];

export const stateLabel = (s: LayerSnapshot["state"]) => (s === "not_started" ? "not started" : s);

export function layerOf(view: ProjectView, layer: Layer): LayerSnapshot | undefined {
  return view.project.layers.find((l) => l.layer === layer);
}

export function layerStatus(view: ProjectView, layer: Layer): Status {
  const snap = layerOf(view, layer);
  switch (snap?.state ?? "not_started") {
    case "approved":
      return "approved";
    case "stale":
      return "stale";
    case "not_started":
      return "not-started";
    default:
      return view.currentLayer === layer ? "current" : "progress";
  }
}

export function itemStatus(view: ProjectView, item: NavItem): Status | null {
  if (item === "home" || item === "calls" || item === "sources") return null;
  if (item === "sprint0") return view.project.sprint0Ready ? "approved" : "not-started";
  return layerStatus(view, item);
}

/** `approved Oct 24`, `interviewing · round 3`, `not started`. */
export function layerDetail(view: ProjectView, layer: Layer, compact = false): string {
  const snap = layerOf(view, layer);
  if (!snap) return "";
  if (snap.state === "approved")
    return snap.approvedAt ? `approved ${shortDate(snap.approvedAt)}` : "approved";
  if (snap.state === "not_started") return "not started";
  return compact
    ? `${stateLabel(snap.state)} · R${snap.rounds}`
    : `${stateLabel(snap.state)} · round ${snap.rounds}`;
}
