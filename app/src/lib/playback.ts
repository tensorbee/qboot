// Playback actions (spec/03 §5, spec/09 §5.7): each sends one engine command;
// diagrams and the snapshot come back from Rust.

import type { Layer } from "../ipc/bindings.gen";
import { errorMessage, ipc } from "../ipc/client";
import { LAYER_NAMES } from "../layout/project";
import { useUi } from "../store/ui";

async function send<T>(busy: boolean, f: () => Promise<T>): Promise<T | null> {
  const ui = useUi.getState();
  if (busy) ui.setBusy("draw");
  try {
    return await f();
  } catch (e) {
    ui.pushToast("critical", errorMessage(e));
    return null;
  } finally {
    if (busy) ui.setBusy(null);
  }
}

export const draw = (layer: Layer, redraw: boolean) =>
  send(true, () => ipc.run(redraw ? { type: "redraw", layer } : { type: "playback", layer })).then(
    (o) => {
      if (o?.type === "drawn") {
        const ui = useUi.getState();
        const n = o.questions.length;
        ui.pushToast(
          n > 0 ? "warning" : "good",
          `${LAYER_NAMES[layer]} diagrams ${redraw ? "redrawn" : "drawn"}${n > 0 ? ` with ${n} new open question${n === 1 ? "" : "s"}` : ""}`,
        );
        ui.setDiagramChoice(o.diagrams[0] ?? null);
      }
      return o;
    },
  );

export const mark = (layer: Layer, diagram: string, element: string, note: string) =>
  send(false, () => ipc.run({ type: "mark_diagram", layer, diagram, element, note })).then((o) => {
    if (o) useUi.getState().pushToast("good", `Note added to ${element}`);
    return o !== null;
  });

export const reopen = (layer: Layer) =>
  send(false, () => ipc.run({ type: "reopen", layer })).then((o) => {
    if (o) useUi.getState().pushToast("info", `${LAYER_NAMES[layer]} is interviewing again`);
    return o;
  });

/** `node:system` → `node`, `system`. */
export function elementParts(element: string): { kind: string; id: string } {
  const i = element.indexOf(":");
  return i < 0
    ? { kind: "", id: element }
    : { kind: element.slice(0, i), id: element.slice(i + 1) };
}
