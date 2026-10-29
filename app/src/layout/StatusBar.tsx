import { Kbd, StatusIcon } from "../components/primitives";
import type { ProjectView } from "../ipc/bindings.gen";
import { useUi, type Region } from "../store/ui";
import { LAYER_NAMES, layerOf, stateLabel } from "./project";

const HINTS: Record<Region, [string, string][]> = {
  sidebar: [
    ["↑↓", "move"],
    ["Enter", "open"],
  ],
  main: [["↑↓", "scroll"]],
  composer: [
    ["Enter", "run"],
    ["/", "actions"],
    ["Escape", "leave"],
  ],
  inspector: [
    ["↑↓", "scroll"],
    ["mod+I", "hide"],
  ],
};

/** Status bar (spec/09 §3.5): state on the left, contextual shortcuts on the right. */
export function StatusBar({ view }: { view: ProjectView | null }) {
  const focus = useUi((s) => s.focus);
  const hints: [string, string][] = [
    ...HINTS[focus],
    ["F6", "focus"],
    ["mod+K", "commands"],
    ["?", "help"],
  ];
  const layer = view?.currentLayer ?? null;
  const open = view?.project.openQuestions.length ?? 0;
  return (
    <footer className="status-bar" aria-label="Status">
      <div className="status-left">
        {view && layer && (
          <span>
            {LAYER_NAMES[layer].toLowerCase()} ·{" "}
            {stateLabel(layerOf(view, layer)?.state ?? "not_started")}
          </span>
        )}
        {view && !layer && <span>sprint 0</span>}
        {open > 0 && (
          <span className="tone-warning status-open">
            <StatusIcon status="open" size={12} label="" />
            {open} open ?Q
          </span>
        )}
      </div>
      {/* Reversed: CSS lays hints out right-to-left so the leftmost drop first. */}
      <div className="status-right">
        {hints.toReversed().map(([key, label]) => (
          <span key={key} className="hint">
            <Kbd shortcut={key} />
            {label}
          </span>
        ))}
      </div>
    </footer>
  );
}
