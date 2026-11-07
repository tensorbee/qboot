// Interview and review actions (spec/03 §3, spec/15 §3.4). Each sends one engine
// command; files and the snapshot come back from Rust.

import type {
  Command,
  EscalationAction,
  InterviewView,
  Layer,
  Outcome,
  QuestionCard,
} from "../ipc/bindings.gen";
import { errorMessage, ipc } from "../ipc/client";
import { LAYER_NAMES } from "../layout/project";
import { useUi, type Busy } from "../store/ui";
import { openInEditor } from "./commands";

export function interviewOf(): InterviewView | null {
  const ui = useUi.getState();
  return (ui.selectedStory ? ui.storyView?.interview : ui.boot?.project?.project.interview) ?? null;
}

/** Why model actions are unavailable, or null when they can run. */
export function modelBlocked(): string | null {
  const ui = useUi.getState();
  if (ui.boot?.demo) return "The demo project is read-only";
  if (ui.boot?.readOnly) return "This project is open read-only";
  if (ui.model?.health === "offline") return "Model offline — run Doctor";
  if (ui.busy) return "A model call is running";
  return null;
}

async function send(busy: Busy, command: Command): Promise<Outcome | null> {
  const ui = useUi.getState();
  if (busy) ui.setBusy(busy);
  try {
    const outcome = await ipc.run(command);
    handle(outcome);
    return outcome;
  } catch (e) {
    ui.pushToast("critical", errorMessage(e));
    return null;
  } finally {
    if (busy) ui.setBusy(null);
  }
}

function handle(outcome: Outcome) {
  const ui = useUi.getState();
  switch (outcome.type) {
    case "round":
      ui.setSummary(null);
      ui.setCoverageFilter(null);
      ui.selectQuestion(outcome.questions[0] ?? null);
      ui.pushToast(
        "good",
        `Round ${outcome.round}: ${outcome.questions.length} question${outcome.questions.length === 1 ? "" : "s"}`,
      );
      break;
    case "analysed":
      ui.setSummary(outcome.summary);
      break;
    case "escalated":
      // The escalation card shows the reason; the notice event toasts it.
      break;
    case "opened":
      openInEditor(outcome.path);
      break;
    default:
      break;
  }
}

export const startLayer = (layer: Layer) =>
  send("start", { type: "start_layer", layer }).then((o) => {
    if (o) useUi.getState().pushToast("good", `${LAYER_NAMES[layer]} interview started`);
    return o;
  });

export const runRound = (scope: string) => send("round", { type: "run_round", scope });

export const analyse = (scope: string) => send("ingest", { type: "ingest_answers", scope });

export const answer = (scope: string, qid: string, text: string) =>
  send(null, { type: "set_answer", scope, qid, answer: text }).then((o) => o !== null);

export const closeInterview = (layer: Layer, reason: string | null) =>
  send("close", { type: "close_interview", layer, reason }).then((o) => {
    if (o)
      useUi
        .getState()
        .pushToast(
          "good",
          `${LAYER_NAMES[layer]} interview closed${reason ? " with an override" : ""}`,
        );
    return o;
  });

export const answerCategory = (scope: string, category: string, text: string) =>
  send("category", { type: "answer_category", scope, category, text });

export const resolveEscalation = (runId: string, action: EscalationAction) =>
  send(action.type === "fix_myself" ? null : "resolve", {
    type: "resolve_escalation",
    runId,
    action,
  });

export const cancelCall = () => ipc.run({ type: "cancel" }).catch(() => null);

export const resetPrompts = (role: string | null) =>
  ipc.run({ type: "reset_prompts", role }).catch((e) => {
    useUi.getState().pushToast("critical", errorMessage(e));
    return null;
  });

/** The answer line of an answered card: `✓ default`, `✓ skip`, `✓ Email`, the text. */
export function answerLine(q: QuestionCard): string {
  switch (q.answerKind) {
    case "default":
      return "default";
    case "skip":
      return "skip";
    case "option":
      return q.answer.replace(/^option:\s*/i, "");
    default:
      return q.answer;
  }
}

export const isAnswered = (q: QuestionCard) =>
  q.answerKind !== "unanswered" && q.answerProblem === null;

/** The next unanswered question once `qid` has just been answered. */
export function afterAnswer(questions: QuestionCard[], qid: string): string | null {
  return nextUnanswered(
    questions.map((q) =>
      q.id === qid ? { ...q, answerKind: "free" as const, answerProblem: null } : q,
    ),
    qid,
  );
}

/** The next unanswered question after `qid` (wrapping), for keyboard flow. */
export function nextUnanswered(questions: QuestionCard[], qid: string | null): string | null {
  const start = questions.findIndex((q) => q.id === qid);
  for (let i = 1; i <= questions.length; i++) {
    const q = questions[(start + i + questions.length) % questions.length];
    if (q && !isAnswered(q)) return q.id;
  }
  return null;
}

/** Layer menu and palette entries for the interview (spec/10 §2). */
export function interviewActions(
  action: "start_layer" | "run_round" | "analyse_answers" | "close_interview",
): void {
  const ui = useUi.getState();
  const view = ui.boot?.project;
  if (!view) return;
  const blocked = modelBlocked();
  const interview = view.project.interview;
  const say = (text: string) => ui.pushToast("info", text);
  switch (action) {
    case "start_layer": {
      const layer = view.currentLayer;
      const state = view.project.layers.find((l) => l.layer === layer)?.state;
      if (!layer || state !== "not_started") return say("No layer is waiting to start.");
      ui.select(layer);
      void startLayer(layer);
      return;
    }
    case "run_round":
      if (!interview) return say("No layer is being interviewed.");
      if (interview.round > 0 && !interview.ingested)
        return say(`Analyse the answers of round ${interview.round} first.`);
      if (blocked) return say(blocked);
      ui.select(interview.scope as Layer);
      void runRound(interview.scope);
      return;
    case "analyse_answers":
      if (!interview || interview.ingested || !interview.allAnswered)
        return say("Answer every question of the round first.");
      if (blocked) return say(blocked);
      void analyse(interview.scope);
      return;
    case "close_interview":
      if (!interview) return say("No layer is being interviewed.");
      if (!interview.stopRuleMet)
        return say(
          "The coverage gate (G3) does not pass; use “Close with a reason…” on the round summary.",
        );
      void closeInterview(interview.scope as Layer, null);
      return;
  }
}
