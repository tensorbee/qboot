import { useRef } from "react";
import { Lock } from "lucide-react";
import { TitleMeta, StatusIcon } from "../components/primitives";
import type { Command, ProjectView } from "../ipc/bindings.gen";
import { errorMessage, ipc } from "../ipc/client";
import { modelBlocked } from "../lib/interview";
import { useUi } from "../store/ui";
import { Block } from "./FileViewer";
import { EscalationCard } from "./Interview";

export async function sprintCommand(command: Command) {
  const ui = useUi.getState();
  ui.setBusy("draft");
  try {
    const result = await ipc.run(command);
    if (result.type === "checked") ui.setGates(result);
    return result;
  } catch (error) {
    ui.pushToast("critical", errorMessage(error));
    return null;
  } finally {
    ui.setBusy(null);
  }
}

export function Sprint0({ view, readOnly }: { view: ProjectView; readOnly: boolean }) {
  const previewNodes = useRef(new Map<string, HTMLDetailsElement>());
  const selected = useUi((s) => s.selectedCodeTask);
  const busy = useUi((s) => s.busy);
  const sprint = view.project.sprint0;
  const task = sprint?.tasks.find((t) => t.card.id === selected);
  const proposal = sprint?.proposal;
  const planningBlocked =
    (readOnly ? "This project is read-only" : modelBlocked()) ?? sprint?.planningBlocked;
  const approvalBlocked = (readOnly ? "This project is read-only" : null) ?? proposal?.blocked;
  const blocked = (readOnly ? "This project is read-only" : modelBlocked()) ?? sprint?.blocked;
  const escalations = view.project.escalations.filter(
    (e) =>
      e.scope === "sprint0" ||
      e.scope === "sprint0-proposal" ||
      sprint?.tasks.some((t) => e.scope.startsWith(`code:${t.card.id}:`)),
  );
  return (
    <>
      <div className="pane-title">
        {task && (
          <button
            className="button button-ghost"
            onClick={() => useUi.getState().selectCodeTask(null)}
          >
            ← Plan
          </button>
        )}
        <h1>{task ? task.card.id : "Sprint 0"}</h1>
        <TitleMeta cells={[sprint?.ready ? "ready" : "walking skeleton"]} />
      </div>
      <div
        className="pane-body sprint-content"
        role="region"
        aria-label="Sprint 0 content"
        tabIndex={0}
      >
        {blocked && (
          <p className="banner banner-warning" role="status">
            {blocked}
          </p>
        )}
        {sprint?.blocked && sprint.blocked !== blocked && (
          <p className="muted small">{sprint.blocked}</p>
        )}
        {!task ? (
          <>
            <section className="sprint-intro">
              <h2>Connect the smallest end-to-end path</h2>
              <p className="muted">
                Sprint 0 connects the architecture containers and checks that the skeleton builds.
                The approved backlog supplies the business work for later sprints.
              </p>
              {(sprint?.planned || !proposal) && (
                <button
                  className="button button-primary"
                  disabled={
                    !!(sprint?.planned ? blocked : planningBlocked) || !!busy || sprint?.ready
                  }
                  title={(sprint?.planned ? blocked : planningBlocked) ?? undefined}
                  onClick={() => void sprintCommand({ type: "plan_sprint0" })}
                >
                  {busy
                    ? "Working on Sprint 0…"
                    : sprint?.planned
                      ? "Continue Sprint 0 and verify"
                      : "Plan Sprint 0"}
                </button>
              )}
              {(sprint?.planned || proposal) && (
                <button
                  className="button"
                  disabled={!!planningBlocked || !!busy}
                  title={planningBlocked ?? undefined}
                  onClick={() => void sprintCommand({ type: "propose_sprint0" })}
                >
                  {sprint?.planned ? "Propose replacement plan" : "Generate another proposal"}
                </button>
              )}
              {sprint?.planned && (
                <button
                  className="button"
                  onClick={() => useUi.getState().showFile("sprints/sprint-0/plan.md")}
                >
                  Open plan
                </button>
              )}
              {sprint?.ready && (
                <p className="tone-good">
                  Sprint 0 is ready. Required reviews and build checks passed.
                </p>
              )}
              {sprint && !sprint.automated && (
                <p className="small muted">
                  Automatic code execution is disabled in project settings. Planning and build
                  verification remain available.
                </p>
              )}
            </section>
            {sprint?.proposalError && (
              <p className="banner banner-warning" role="status">
                {sprint.proposalError}
              </p>
            )}
            {proposal && !proposal.approved && (
              <section className="sprint-proposal" aria-label="Plan proposal">
                <h2>Review the proposed plan</h2>
                <p className="muted">
                  The proposal has a recorded review. Approve this exact preview to make it the
                  active plan; run the tasks separately.
                </p>
                {proposal.predecessorRun && (
                  <p className="small muted">
                    Approval archives the previous plan and history. Existing code, frozen tests and
                    task records are retained.
                  </p>
                )}
                <p className="small mono sprint-preview-hash">Preview SHA-256: {proposal.hash}</p>
                {approvalBlocked && (
                  <p className="banner banner-warning" role="status">
                    {approvalBlocked}
                  </p>
                )}
                <button
                  className="button button-primary"
                  disabled={!!approvalBlocked || !!busy}
                  title={approvalBlocked ?? undefined}
                  onClick={() =>
                    void sprintCommand({
                      type: "approve_sprint0",
                      runId: proposal.runId,
                      hash: proposal.hash,
                    })
                  }
                >
                  Approve plan
                </button>
                {proposal.files.map((file) => (
                  <details
                    key={file.path}
                    open={file.path.endsWith("/plan.md")}
                    ref={(node) => {
                      if (node) previewNodes.current.set(file.path, node);
                      else previewNodes.current.delete(file.path);
                    }}
                  >
                    <summary className="mono small">{file.path}</summary>
                    <article className="document-content">
                      {file.blocks
                        .filter((b) => b.type !== "marker")
                        .map((block, i) => (
                          <Block
                            key={i}
                            block={block}
                            onLink={(url) => {
                              const path = url.startsWith("tasks/")
                                ? `sprints/sprint-0/${url}`
                                : url;
                              const node = previewNodes.current.get(path);
                              if (node) {
                                node.open = true;
                                node.scrollIntoView({ block: "nearest" });
                                node.querySelector("summary")?.focus();
                              } else useUi.getState().showFile(path);
                            }}
                          />
                        ))}
                    </article>
                  </details>
                ))}
              </section>
            )}
            {(sprint?.tasks.length ?? 0) > 0 && (
              <ol className="sprint-tasks" aria-label="Sprint 0 tasks">
                {sprint?.tasks.map((t) => (
                  <li key={t.card.id}>
                    <button
                      className="sprint-task"
                      onClick={() => useUi.getState().selectCodeTask(t.card.id)}
                    >
                      <StatusIcon
                        status={
                          t.accepted
                            ? "approved"
                            : t.state.phase === "needs_human"
                              ? "open"
                              : "not-started"
                        }
                      />
                      <span>
                        <strong className="mono">{t.card.id}</strong> {t.card.title}
                        <span className="small muted sprint-task-meta">
                          {t.state.phase.replaceAll("_", " ")} · {t.card.estLines}/{t.card.maxLines}{" "}
                          lines · {t.card.tokens}/{t.card.budget} context tokens
                        </span>
                      </span>
                      {t.state.redFirst && <Lock size={14} aria-label="Tests frozen" />}
                    </button>
                  </li>
                ))}
              </ol>
            )}
            {sprint?.gates.map((g) => (
              <p key={g.gate} className={g.passed ? "tone-good small" : "tone-critical small"}>
                {g.gate} · {g.summary}
              </p>
            ))}
          </>
        ) : (
          <>
            <h2>{task.card.title}</h2>
            <div className="sprint-task-actions">
              <button
                className="button button-primary"
                disabled={!!blocked || !!task.blocked || !!busy}
                title={blocked ?? task.blocked ?? undefined}
                onClick={() => void sprintCommand({ type: "run_code_task", taskId: task.card.id })}
              >
                {task.accepted ? "Implementation accepted" : "Run code task"}
              </button>
              <button
                className="button"
                onClick={() =>
                  useUi.getState().showFile(`sprints/sprint-0/tasks/${task.card.id}.md`)
                }
              >
                Open task card
              </button>
            </div>
            {task.blocked && <p className="muted small">{task.blocked}</p>}
            <section className="sprint-freeze" aria-label="Frozen tests">
              <h3>
                <Lock size={14} aria-hidden="true" /> Tests and red-first check
              </h3>
              <p className={task.state.redFirst ? "tone-good" : "muted"}>
                {task.state.redFirst
                  ? "Every named test compiled and failed against the stub before freezing."
                  : "Tests have not yet passed the red-first check."}
              </p>
              {Object.keys(task.state.frozenHashes).map((path) => (
                <button
                  className="doc-link mono small"
                  key={path}
                  onClick={() => useUi.getState().showFile(path)}
                >
                  {path} · frozen
                </button>
              ))}
              <p className="small faint">
                {task.state.upheldDisputes} upheld disputes · {task.state.counterexamples} accepted
                counterexamples · {(task.state.elapsedMs / 1000).toFixed(1)}s
              </p>
            </section>
            <article className="document-content">
              {task.card.blocks
                .filter((b) => b.type !== "marker")
                .map((b, i) => (
                  <Block block={b} key={i} />
                ))}
            </article>
          </>
        )}
        {escalations
          .filter((e) => !task || e.scope.startsWith(`code:${task.card.id}:`))
          .map((e) => (
            <EscalationCard key={e.runId} e={e} />
          ))}
      </div>
    </>
  );
}
