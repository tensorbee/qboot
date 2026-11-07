import * as Tooltip from "@radix-ui/react-tooltip";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import {
  interviewBoot,
  playbackBoot,
  playbackFirstDiagram,
  escalatedBoot,
  sprintReadyBoot,
} from "../src/ipc/fixtures.gen";
import { EscalationCard, QuestionCardView } from "../src/screens/Interview";
import { Playback } from "../src/screens/Playback";
import { Inspector } from "../src/layout/Inspector";
import { Composer } from "../src/layout/Composer";
import { ipc } from "../src/ipc/client";
import type { Outcome } from "../src/ipc/bindings.gen";
import { useUi } from "../src/store/ui";

const initial = useUi.getState();
beforeEach(() => useUi.setState(initial, true));
afterEach(() => vi.restoreAllMocks());
const question = interviewBoot.project?.project.interview?.questions.find(
  (q) => q.answerKind === "unanswered",
);
if (!question) throw new Error("Fixture needs an unanswered canonical question");

describe("operator question choices", () => {
  it("shows a recommendation and own-answer action before the card is selected", () => {
    const answer = vi.fn();
    render(
      <QuestionCardView
        q={question}
        index={0}
        selected={false}
        writable
        onSelect={() => {}}
        onAnswer={answer}
      />,
    );
    expect(screen.getByText("Recommended")).toBeTruthy();
    expect(answer).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: /Write your own answer/ }));
    expect(useUi.getState().answerTarget).toBe(question.id);
    expect(useUi.getState().focus).toBe("composer");
    expect(answer).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: /Use recommendation/ }));
    expect(answer).toHaveBeenCalledExactlyOnceWith("default");
  });

  it("keeps answer actions visible but disabled in a read-only project", () => {
    render(
      <QuestionCardView
        q={question}
        index={0}
        selected={false}
        writable={false}
        onSelect={() => {}}
        onAnswer={() => {}}
      />,
    );
    expect(
      screen.getByRole("button", { name: /Write your own answer/ }).hasAttribute("disabled"),
    ).toBe(true);
  });

  it("keeps unsent answers with their question when switching targets", () => {
    const ui = useUi.getState();
    ui.setAnswerTarget("Q-VIS-002");
    ui.setComposer("My own answer for the second question.");
    ui.setAnswerTarget("Q-VIS-006");
    expect(useUi.getState().composer.text).toBe("");
    ui.setComposer("A different sixth answer.");
    ui.setAnswerTarget("Q-VIS-002");
    expect(useUi.getState().composer.text).toBe("My own answer for the second question.");
    ui.submitComposer("My own answer for the second question.");
    ui.setAnswerTarget("Q-VIS-006");
    expect(useUi.getState().composer.text).toBe("A different sixth answer.");
    ui.setAnswerTarget("Q-VIS-002");
    expect(useUi.getState().composer.text).toBe("");
  });
});

it("binds own-answer entry to the canonical card's scope", () => {
  render(
    <QuestionCardView
      q={question}
      scope="vision"
      index={0}
      selected={false}
      writable
      onSelect={() => {}}
      onAnswer={() => {}}
    />,
  );
  fireEvent.click(screen.getByRole("button", { name: /Write your own answer/ }));
  expect(useUi.getState().answerScope).toBe("vision");
});

it("keeps a general composer draft separate and confirms hidden unsent answers on close", () => {
  const ui = useUi.getState();
  ui.setComposer("An unsent general note.");
  ui.setAnswerTarget("Q-VIS-002", "vision");
  expect(useUi.getState().composer.text).toBe("");
  ui.setComposer("An unsent custom answer.");
  ui.setAnswerTarget(null);
  expect(useUi.getState().composer.text).toBe("An unsent general note.");
  ui.setComposer("");
  ui.requestClose();
  expect(useUi.getState().overlay).toBe("confirm-close");
  ui.setAnswerTarget("Q-VIS-002", "vision");
  expect(useUi.getState().composer.text).toBe("An unsent custom answer.");
});

it("a delayed answer response preserves a newer draft for another question", async () => {
  let finish!: (outcome: Outcome) => void;
  const pending = new Promise<Outcome>((resolve) => {
    finish = resolve;
  });
  vi.spyOn(ipc, "run").mockReturnValue(pending);
  const ui = useUi.getState();
  ui.setBoot(interviewBoot);
  ui.setAnswerTarget("Q-VIS-002", "vision");
  ui.setComposer("The submitted second answer.");
  render(<Composer mode="wide" hasProject />);
  fireEvent.keyDown(screen.getByRole("textbox", { name: "Composer" }), { key: "Enter" });
  act(() => {
    ui.setAnswerTarget("Q-VIS-006", "vision");
    ui.setComposer("My newer unsent sixth answer.");
    ui.selectQuestion("Q-VIS-006");
  });
  await act(async () => {
    finish({ type: "done" });
  });
  expect(useUi.getState().composer.text).toBe("My newer unsent sixth answer.");
  expect(useUi.getState().answerTarget).toBe("Q-VIS-006");
  expect(useUi.getState().selectedQuestion).toBe("Q-VIS-006");
});

it("a delayed answer response preserves a retyped identical answer", async () => {
  let finish!: (outcome: Outcome) => void;
  const pending = new Promise<Outcome>((resolve) => {
    finish = resolve;
  });
  vi.spyOn(ipc, "run").mockReturnValue(pending);
  const ui = useUi.getState();
  ui.setBoot(interviewBoot);
  ui.setAnswerTarget("Q-VIS-002", "vision");
  ui.setComposer("My answer.");
  render(<Composer mode="wide" hasProject />);
  fireEvent.keyDown(screen.getByRole("textbox", { name: "Composer" }), { key: "Enter" });
  act(() => {
    ui.setComposer("An intervening edit.");
    ui.setComposer("My answer.");
  });
  await act(async () => {
    finish({ type: "done" });
  });
  expect(useUi.getState().composer.text).toBe("My answer.");
  expect(useUi.getState().answerTarget).toBe("Q-VIS-002");
});

it("a clicked story question submits its own scope while vision is active", async () => {
  const run = vi.spyOn(ipc, "run").mockResolvedValue({ type: "done" });
  const select = vi.fn();
  useUi.getState().setBoot(interviewBoot);
  render(
    <>
      <QuestionCardView
        q={{ ...question, id: "Q-STY-001" }}
        scope="story:STORY-001"
        index={0}
        selected={false}
        writable
        onSelect={select}
        onAnswer={() => {}}
      />
      <Composer mode="wide" hasProject />
    </>,
  );
  fireEvent.click(screen.getByRole("button", { name: /Write your own answer/ }));
  expect(select).toHaveBeenCalledExactlyOnceWith();
  fireEvent.change(screen.getByRole("textbox", { name: "Composer" }), {
    target: { value: "My story answer." },
  });
  await act(async () => {
    fireEvent.keyDown(screen.getByRole("textbox", { name: "Composer" }), { key: "Enter" });
  });
  expect(run).toHaveBeenCalledWith({
    type: "set_answer",
    scope: "story:STORY-001",
    qid: "Q-STY-001",
    answer: "My story answer.",
  });
});

it("diagram keyboard and inspector answer actions restore the canonical question draft", async () => {
  const view = playbackBoot.project;
  if (!view?.project.playback) throw new Error("Fixture needs playback");
  const diagram = playbackFirstDiagram;
  vi.spyOn(ipc, "diagram").mockResolvedValue(diagram);
  const element = diagram.elements.find((e) => e.tags.some((t) => t.startsWith("?Q-")));
  const tag = element?.tags.find((t) => t.startsWith("?Q-"));
  if (!element || !tag) throw new Error("Fixture needs a question-tagged element");
  const qid = tag.slice(1);
  const ui = useUi.getState();
  ui.setBoot(playbackBoot);
  ui.select("vision");
  ui.setDiagramChoice(diagram.name);
  ui.setDiagramSelected(element.element);
  ui.setAnswerTarget(qid, "vision");
  ui.setComposer("My saved diagram answer.");
  ui.setAnswerTarget(null);
  ui.setFocus("main");
  await act(async () => {
    render(
      <Tooltip.Provider>
        <Playback view={view} layer="vision" readOnly={false} />
        <Inspector view={view} width={360} overlay={false} />
      </Tooltip.Provider>,
    );
  });
  fireEvent.keyDown(window, { key: "a" });
  expect(useUi.getState().answerScope).toBe("vision");
  expect(useUi.getState().composer.text).toBe("My saved diagram answer.");
  act(() => {
    ui.setAnswerTarget(null);
  });
  fireEvent.click(screen.getByRole("button", { name: new RegExp(`Answer ${qid}`) }));
  expect(useUi.getState().answerScope).toBe("vision");
  expect(useUi.getState().composer.text).toBe("My saved diagram answer.");
});

it("an unresolved code decision offers design review instead of code repair", () => {
  const escalation = escalatedBoot.project?.project.escalations[0];
  const task = sprintReadyBoot.project?.project.sprint0?.tasks[0];
  if (!escalation || !task) throw new Error("Fixtures need an escalation and active task");
  useUi.getState().setBoot(sprintReadyBoot);
  render(
    <EscalationCard
      e={{
        ...escalation,
        kind: "code_change",
        scope: `code:${task.card.id}:implementation`,
        stop: "operator_decision",
      }}
    />,
  );
  expect(screen.getByRole("region", { name: "Design decision needed" })).toBeTruthy();
  expect(screen.queryByRole("button", { name: /Retry|Fix it myself|Accept anyway/ })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Review design" }));
  expect(useUi.getState().selected).toBe("contracts");
  fireEvent.click(screen.getByRole("button", { name: "Open review report" }));
  expect(useUi.getState().openFile).toEqual({ path: escalation.report, line: null });
});
