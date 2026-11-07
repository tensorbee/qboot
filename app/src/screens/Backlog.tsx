import { useEffect, useState } from "react";

import { TitleMeta } from "../components/primitives";
import type { Command, ProjectView, StoryStatus, StorySummary } from "../ipc/bindings.gen";
import { errorMessage, ipc } from "../ipc/client";
import { modelBlocked } from "../lib/interview";
import { useUi } from "../store/ui";
import { StoryRefine } from "./StoryRefine";

export const COLUMNS: { status: StoryStatus; label: string }[] = [
  { status: "not_ready", label: "Not ready" },
  { status: "refining", label: "Refining" },
  { status: "ready", label: "Ready" },
  { status: "carded", label: "Carded" },
];

export async function planningCommand(command: Command, model = false) {
  const ui = useUi.getState();
  if (model) ui.setBusy("draft");
  try {
    await ipc.run(command);
    return true;
  } catch (error) {
    ui.pushToast("critical", errorMessage(error));
    return false;
  } finally {
    if (model) ui.setBusy(null);
  }
}

function StoryMeta({ story }: { story: StorySummary }) {
  return (
    <>
      <span className="badge">{story.epic}</span>
      <span className="mono small" aria-label={`Priority ${story.priority}`}>
        {"●".repeat(story.priority)}
        {"○".repeat(5 - story.priority)}
      </span>
      {story.unmetDependencies.length > 0 && (
        <span
          title={`Waiting for ${story.unmetDependencies.join(", ")}`}
          aria-label="Unmet dependencies"
        >
          ↗ {story.unmetDependencies.length}
        </span>
      )}
      {story.openQuestions > 0 && <span className="tone-warning">◆ {story.openQuestions}</span>}
      {story.walkingSkeleton && <span className="badge">walking skeleton</span>}
    </>
  );
}

export function Backlog({ view, readOnly }: { view: ProjectView; readOnly: boolean }) {
  const selectedStory = useUi((s) => s.selectedStory);
  const [list, setList] = useState(false);
  const [sort, setSort] = useState<"rank" | "priority" | "title">("rank");
  const [dragging, setDragging] = useState<StorySummary | null>(null);
  const backlog = view.project.backlog;
  const layer = view.project.layers.find((l) => l.layer === "backlog");
  const writable =
    !readOnly &&
    !useUi.getState().boot?.demo &&
    ["drafting", "review"].includes(layer?.state ?? "");
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (
        e.key.toLowerCase() === "v" &&
        !selectedStory &&
        !(e.target instanceof HTMLInputElement) &&
        !(e.target instanceof HTMLTextAreaElement) &&
        !useUi.getState().overlay
      ) {
        setList((v) => !v);
        e.preventDefault();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selectedStory]);
  if (selectedStory) return <StoryRefine view={view} id={selectedStory} readOnly={!writable} />;
  if (!backlog) return null;
  const sorted = [...backlog.stories].sort((a, b) =>
    sort === "title" ? a.title.localeCompare(b.title) : a[sort] - b[sort],
  );
  const open = (id: string) => useUi.getState().selectStory(id);
  const drop = (status: StoryStatus, before: string | null) => {
    if (!dragging || !writable) return;
    if (dragging.status !== status)
      useUi
        .getState()
        .pushToast(
          "warning",
          "Status comes from refinement gates. Drag within the same column to reorder.",
        );
    else void planningCommand({ type: "reorder_story", story: dragging.id, before });
    setDragging(null);
  };
  return (
    <>
      <div className="pane-title">
        <h1>Backlog</h1>
        <TitleMeta cells={[`${backlog.stories.length} stories`, "BLG"]} />
      </div>
      <div className="backlog-toolbar">
        <button className="button" onClick={() => setList(!list)}>
          {list ? "Board" : "List"} <span className="mono faint">V</span>
        </button>
        {list && (
          <label>
            Sort{" "}
            <select
              aria-label="Sort stories"
              value={sort}
              onChange={(e) => setSort(e.target.value as typeof sort)}
            >
              <option value="rank">Board order</option>
              <option value="priority">Priority</option>
              <option value="title">Title</option>
            </select>
          </label>
        )}
        <span className="faint small">Reorder within a column · Enter opens a story</span>
        {layer?.state === "drafting" && (
          <button
            className="button"
            disabled={!writable}
            onClick={() => void planningCommand({ type: "review_backlog" })}
          >
            Review backlog
          </button>
        )}
        {layer?.state === "review" && (
          <button
            className="button button-primary"
            disabled={!writable}
            onClick={() => useUi.getState().openApproval("backlog")}
          >
            Approve backlog…
          </button>
        )}
      </div>
      <div
        className="pane-body backlog-content"
        role="region"
        aria-label={list ? "Story list" : "Backlog board"}
        tabIndex={0}
      >
        {list ? (
          <table className="backlog-list">
            <thead>
              <tr>
                <th>Story</th>
                <th>Epic / priority</th>
                <th>Status</th>
                <th>Dependencies</th>
              </tr>
            </thead>
            <tbody>
              {sorted.map((s) => (
                <tr key={s.id}>
                  <td>
                    <button className="button button-ghost" onClick={() => open(s.id)}>
                      <span className="mono">{s.id}</span> {s.title}
                    </button>
                  </td>
                  <td>
                    <div className="story-meta">
                      <StoryMeta story={s} />
                    </div>
                  </td>
                  <td>{COLUMNS.find((c) => c.status === s.status)?.label}</td>
                  <td>{s.dependsOn.join(", ") || "—"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        ) : (
          <div className="backlog-board">
            {COLUMNS.map((column) => {
              const stories = sorted.filter((s) => s.status === column.status);
              const forbidden = dragging !== null && dragging.status !== column.status;
              return (
                <section
                  key={column.status}
                  className={`backlog-column${forbidden ? " drop-forbidden" : ""}`}
                  aria-label={column.label}
                  title={
                    forbidden
                      ? "Status is computed from gates; drag within the same column"
                      : undefined
                  }
                  onDragOver={(e) => {
                    e.preventDefault();
                    e.dataTransfer.dropEffect = forbidden ? "none" : "move";
                  }}
                  onDrop={(e) => {
                    e.preventDefault();
                    drop(column.status, null);
                  }}
                >
                  <h2>
                    {column.label}
                    <span className="mono faint">{stories.length}</span>
                  </h2>
                  {stories.map((s, i) => (
                    <article
                      key={s.id}
                      className={`story-card${dragging?.id === s.id ? " story-dragging" : ""}`}
                      draggable={writable}
                      onDragStart={(e) => {
                        setDragging(s);
                        e.dataTransfer?.setData("text/plain", s.id);
                        if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
                      }}
                      onDragEnd={() => setDragging(null)}
                      onDragOver={(e) => e.preventDefault()}
                      onDrop={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        drop(column.status, s.id);
                      }}
                    >
                      <button
                        className="story-open"
                        onClick={() => open(s.id)}
                        onDoubleClick={() => open(s.id)}
                        onKeyDown={(e) => {
                          if (!e.altKey || !writable) return;
                          if (e.key === "ArrowUp" && i > 0) {
                            e.preventDefault();
                            void planningCommand({
                              type: "reorder_story",
                              story: s.id,
                              before: stories[i - 1]?.id ?? null,
                            });
                          } else if (e.key === "ArrowDown" && i < stories.length - 1) {
                            e.preventDefault();
                            void planningCommand({
                              type: "reorder_story",
                              story: s.id,
                              before: stories[i + 2]?.id ?? null,
                            });
                          }
                        }}
                        aria-describedby="story-reorder-help"
                      >
                        <span className="mono faint small">{s.id}</span> <strong>{s.title}</strong>
                      </button>
                      <div className="story-meta">
                        <StoryMeta story={s} />
                      </div>
                    </article>
                  ))}
                  {stories.length === 0 && <p className="faint small">No stories</p>}
                </section>
              );
            })}
          </div>
        )}
      </div>
      <p className="visually-hidden" id="story-reorder-help">
        Alt plus arrow keys reorder within a column.
      </p>
      <div className="backlog-footer small faint" role="status">
        {dragging
          ? `Moving ${dragging.id} · drop within ${COLUMNS.find((c) => c.status === dragging.status)?.label}`
          : (modelBlocked() ?? "Story status is computed from files and gates.")}
      </div>
    </>
  );
}
