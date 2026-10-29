import { describe, expect, it } from "vitest";

import { interviewBoot } from "../src/ipc/fixtures.gen";
import { afterAnswer, answerLine, isAnswered, nextUnanswered } from "../src/lib/interview";
import { useUi } from "../src/store/ui";

const questions = interviewBoot.project?.project.interview?.questions ?? [];

describe("interview cards (spec/09 §5.6)", () => {
  it("reads the fixture's mixed answers", () => {
    expect(questions.map((q) => [q.id, q.answerKind])).toEqual([
      ["Q-VIS-001", "free"],
      ["Q-VIS-002", "unanswered"],
      ["Q-VIS-003", "default"],
      ["Q-VIS-004", "skip"],
      ["Q-VIS-005", "option"],
      ["Q-VIS-006", "unanswered"],
    ]);
    expect(questions.filter(isAnswered).map((q) => answerLine(q))).toEqual([
      "Only the pilot coordinator; nobody else invites.",
      "default",
      "skip",
      "Email",
    ]);
  });

  it("moves to the next unanswered question, wrapping", () => {
    expect(nextUnanswered(questions, "Q-VIS-002")).toBe("Q-VIS-006");
    expect(nextUnanswered(questions, "Q-VIS-006")).toBe("Q-VIS-002");
    // Just answered: it no longer counts as unanswered.
    expect(afterAnswer(questions, "Q-VIS-002")).toBe("Q-VIS-006");
    expect(afterAnswer(questions.slice(0, 5), "Q-VIS-002")).toBeNull();
  });
});

describe("model activity (spec/09 §6.3)", () => {
  const callId = "01JBQ7Z00000000000000MOCK01";
  it("streams tokens, splits reasoning, and a retry starts the output again", () => {
    const ui = useUi.getState();
    ui.onModel({ type: "started", callId, role: "interviewer", estPromptTokens: 100, budget: 400 });
    ui.onModel({ type: "token", callId, text: "think", inReasoning: true });
    ui.onModel({ type: "token", callId, text: '{"questions"', inReasoning: false });
    // Events of another call are ignored.
    ui.onModel({ type: "token", callId: "other", text: "x", inReasoning: false });
    let a = useUi.getState().activity;
    expect([a?.output, a?.reasoning, a?.outputChars]).toEqual(['{"questions"', "think", 12]);
    ui.onModel({ type: "retry", callId, attempt: 2, reason: "model.schema_invalid: /: bad" });
    a = useUi.getState().activity;
    expect([a?.output, a?.retry?.attempt]).toEqual(["", 2]);
    ui.onModel({
      type: "finished",
      callId,
      promptTokens: 100,
      completionTokens: 7,
      estimated: false,
      elapsedMs: 1200,
    });
    expect(useUi.getState().activity?.finished?.completionTokens).toBe(7);
  });
});
