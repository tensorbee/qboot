// Draft, review and approve (spec/03 §5, spec/09 §5.8–5.9): each sends one engine
// command; documents, gates and the snapshot come back from Rust.

import type { Layer, Outcome, ReviewPanel } from "../ipc/bindings.gen";
import { errorMessage, ipc } from "../ipc/client";
import { LAYER_NAMES } from "../layout/project";
import { useUi, type Busy } from "../store/ui";

async function send(busy: Busy, f: () => Promise<Outcome>): Promise<Outcome | null> {
  const ui = useUi.getState();
  if (busy) ui.setBusy(busy);
  try {
    return await f();
  } catch (e) {
    ui.pushToast("critical", errorMessage(e));
    return null;
  } finally {
    if (busy) ui.setBusy(null);
  }
}

/** Toast for a draft or redraft that ended. */
function drafted(layer: Layer, o: Outcome | null) {
  const ui = useUi.getState();
  if (o?.type === "drafted") {
    const n = o.questions.length;
    ui.pushToast(
      n > 0 ? "warning" : "good",
      `${LAYER_NAMES[layer]} documents drafted${n > 0 ? ` with ${n} new open question${n === 1 ? "" : "s"}` : ""}`,
    );
    ui.setDocFinding(null);
  } else if (o?.type === "escalated") {
    ui.pushToast("warning", `The ${LAYER_NAMES[layer]} documents need you: the review stopped`);
  }
  return o;
}

export const draft = (layer: Layer) =>
  send("draft", () => ipc.run({ type: "draft", layer })).then((o) => drafted(layer, o));

/** Redraft with a note or one finding (repairs the documents), or from scratch. */
export const redraft = (layer: Layer, note: string | null, finding: number | null) =>
  send("draft", () => ipc.run({ type: "redraft", layer, note, finding })).then((o) =>
    drafted(layer, o),
  );

/** Bind the exact displayed finding, so an updated panel cannot retarget the click. */
export async function askFinding(layer: Layer, finding: number, panel: ReviewPanel | null) {
  const expectedFinding = panel?.findings[finding];
  if (!panel || !expectedFinding) {
    useUi.getState().pushToast("warning", "Reload the review and select a finding first");
    return null;
  }
  const outcome = await send("ask", () =>
    ipc.run({
      type: "ask_finding",
      layer,
      finding,
      artifact: panel.artifact,
      expectedRunId: panel.runId,
      expectedFinding,
    }),
  );
  if (outcome?.type === "done")
    useUi.getState().pushToast("info", "Question recorded; open the interview to answer it");
  else if (outcome?.type === "escalated")
    useUi.getState().pushToast("warning", "Question framing needs review; no question was added");
  return outcome;
}

/** The approval gates without approving (the dialog's first step). */
export const approvalGates = (layer: Layer) =>
  send(null, () => ipc.run({ type: "approval_gates", layer }));

export const approve = (layer: Layer) =>
  send("approve", () => ipc.run({ type: "approve", layer })).then((o) => {
    if (o?.type === "approval_check" && o.approved) useUi.getState().flashApproved(layer);
    return o;
  });
