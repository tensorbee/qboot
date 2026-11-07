import { forwardRef, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState } from "react";

import { availableCommands, parseCommand, runCommand, type Command } from "../lib/commands";
import { redraft } from "../lib/drafting";
import { afterAnswer, answer, interviewOf } from "../lib/interview";
import { mark } from "../lib/playback";
import { fuzzyMatch } from "../lib/fuzzy";
import type { LayoutMode } from "../lib/layout";
import { shortcutLabel } from "../lib/keys";
import { useUi } from "../store/ui";
import { LAYOUT } from "../theme/tokens";

const LINE = 20;

export function completions(
  text: string,
  hasProject: boolean,
): { command: Command; positions: number[] }[] {
  if (!text.startsWith("/") || /\s/.test(text)) return [];
  const query = text.slice(1);
  return availableCommands(hasProject)
    .map((command) => {
      const byAlias = Math.max(
        ...command.aliases.map((a) => fuzzyMatch(query, a)?.score ?? -Infinity),
      );
      const byName = fuzzyMatch(query, command.name);
      const score = Math.max(byAlias, byName?.score ?? -Infinity);
      return { command, positions: byName?.positions ?? [], score };
    })
    .filter((m) => m.score > -Infinity)
    .sort((a, b) => b.score - a.score);
}

export interface ComposerHandle {
  focus: () => void;
}

/** Composer (spec/09 §6.1): grows to 6 lines; `/` opens command completion. */
export const Composer = forwardRef<ComposerHandle, { mode: LayoutMode; hasProject: boolean }>(
  function Composer({ mode, hasProject }, ref) {
    const text = useUi((s) => s.composer.text);
    const focused = useUi((s) => s.focus === "composer");
    const target = useUi((s) => s.answerTarget);
    const noteTarget = useUi((s) => s.noteTarget);
    const redraftTarget = useUi((s) => s.redraftTarget);
    const ui = useUi.getState;
    const area = useRef<HTMLTextAreaElement>(null);
    const [selected, setSelected] = useState(0);
    const [dismissed, setDismissed] = useState(false);
    useImperativeHandle(ref, () => ({ focus: () => area.current?.focus() }));

    const items = useMemo(
      () => (dismissed ? [] : completions(text, hasProject)),
      [text, hasProject, dismissed],
    );
    const open = focused && items.length > 0;

    // Grow with content up to 6 lines, then scroll.
    useLayoutEffect(() => {
      const el = area.current;
      if (!el) return;
      el.style.height = "auto";
      el.style.height = `${Math.min(el.scrollHeight, LINE * LAYOUT.composerMaxLines)}px`;
    }, [text]);

    const edit = (value: string) => {
      setSelected(0);
      setDismissed(false);
      ui().setComposer(value);
    };

    const run = (command: Command) => {
      ui().submitComposer(text.trim());
      runCommand(command.id, mode);
    };

    /** `⏎` with a question addressed: write the answer, then go to the next one. */
    const submitAnswer = (qid: string, value: string) => {
      const submission = ui().captureComposer();
      const selectedAtSubmit = ui().selectedQuestion;
      const interview = interviewOf();
      const boundScope = ui().answerScope;
      if (boundScope && boundScope !== interview?.scope) {
        void answer(boundScope, qid, value).then((ok) => {
          if (!ok) return;
          if (
            !ui().completeComposer(submission, value) ||
            ui().selectedQuestion !== selectedAtSubmit
          )
            return;
          ui().setAnswerTarget(null);
          ui().setFocus("main");
        });
        return;
      }

      const playback = ui().boot?.project?.project.playback;
      if (!interview && playback) {
        // A `?Q` on a diagram: written into its file; analysed after Reopen.
        void answer(playback.layer, qid, value).then((ok) => {
          if (!ok) return;
          if (
            !ui().completeComposer(submission, value) ||
            ui().selectedQuestion !== selectedAtSubmit
          )
            return;
          ui().setAnswerTarget(null);
          ui().setFocus("main");
        });
        return;
      }
      if (!interview) return;
      void answer(interview.scope, qid, value).then((ok) => {
        if (!ok) return;
        if (!ui().completeComposer(submission, value) || ui().selectedQuestion !== selectedAtSubmit)
          return;
        const next = afterAnswer(interview.questions, qid);
        ui().selectQuestion(next ?? qid);
        ui().setAnswerTarget(next, interview.scope);
        if (!next) ui().setFocus("main");
      });
    };

    const submit = () => {
      const value = text.trim();
      if (!value) return;
      if (target && !value.startsWith("/")) {
        submitAnswer(target, value);
        return;
      }
      const playback = ui().boot?.project?.project.playback;
      if (noteTarget && playback && !value.startsWith("/")) {
        const submission = ui().captureComposer();
        void mark(playback.layer, noteTarget.diagram, noteTarget.element, value).then((ok) => {
          if (!ok) return;
          if (!ui().completeComposer(submission, value)) return;
          ui().setNoteTarget(null);
          ui().setFocus("main");
        });
        return;
      }
      if (redraftTarget && !value.startsWith("/")) {
        ui().submitComposer(value);
        ui().setRedraftTarget(null);
        ui().setFocus("main");
        void redraft(redraftTarget, value, null);
        return;
      }
      const command = parseCommand(value, hasProject);
      if (command) run(command);
      else
        ui().pushToast(
          "warning",
          `No command “${value}”. Press ${shortcutLabel("mod+K")} to browse commands.`,
        );
    };

    const onKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
      const el = e.currentTarget;
      if (open) {
        if (e.key === "ArrowDown" || e.key === "ArrowUp") {
          e.preventDefault();
          const d = e.key === "ArrowDown" ? 1 : -1;
          setSelected((i) => Math.max(0, Math.min(items.length - 1, i + d)));
          return;
        }
        if (e.key === "Tab") {
          e.preventDefault();
          const m = items[selected];
          if (m) edit(`/${m.command.aliases[0]}`);
          return;
        }
        if (e.key === "Enter" && !e.shiftKey) {
          e.preventDefault();
          const m = items[selected];
          if (m) run(m.command);
          return;
        }
        if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          setDismissed(true);
          return;
        }
      }
      if (e.key === "Enter" && !e.shiftKey && !e.altKey) {
        e.preventDefault();
        submit();
      } else if (
        e.key === "ArrowUp" &&
        (text === "" || ui().composer.recall !== null) &&
        el.selectionStart === 0
      ) {
        e.preventDefault();
        ui().recall(-1);
      } else if (e.key === "ArrowDown" && ui().composer.recall !== null) {
        e.preventDefault();
        ui().recall(1);
      } else if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        ui().setAnswerTarget(null);
        ui().setNoteTarget(null);
        ui().setRedraftTarget(null);
        ui().setFocus("main");
      }
    };

    return (
      <div className={`composer${focused ? " composer-focused" : ""}`} data-region="composer">
        {open && (
          <ul className="completion" role="listbox" aria-label="Commands">
            {items.map((m, i) => (
              <li
                key={m.command.id}
                role="option"
                aria-selected={i === selected}
                className={`completion-row${i === selected ? " completion-row-selected" : ""}`}
                onMouseDown={(e) => {
                  e.preventDefault();
                  run(m.command);
                }}
              >
                <span className="mono">/{m.command.aliases[0]}</span>
                <span className="muted">{m.command.name}</span>
              </li>
            ))}
          </ul>
        )}
        <span className="composer-glyph" aria-hidden>
          ❯
        </span>
        <textarea
          ref={area}
          className="composer-input"
          rows={1}
          value={text}
          placeholder={
            target
              ? `Answer ${target}…`
              : noteTarget
                ? `Note on ${noteTarget.element}…`
                : redraftTarget
                  ? "What the redraft should change…"
                  : "Type / for actions"
          }
          aria-label="Composer"
          spellCheck={false}
          onChange={(e) => edit(e.target.value)}
          onKeyDown={onKeyDown}
          onFocus={() => useUi.getState().setFocus("composer")}
        />
        {text.trim() && (
          <span className="composer-send muted">
            <kbd className="kbd">⏎</kbd>{" "}
            {text.startsWith("/")
              ? "run"
              : target
                ? "answer"
                : noteTarget
                  ? "add note"
                  : redraftTarget
                    ? "redraft"
                    : "run"}
          </span>
        )}
      </div>
    );
  },
);
