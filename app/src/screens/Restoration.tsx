import { useState } from "react";

import { Dialog } from "../components/Dialog";
import type { RestorationSelection } from "../ipc/bindings.gen";
import { errorMessage, ipc } from "../ipc/client";

function permissions(mode: number | null, directory: boolean): string {
  if (mode === null) return "Missing folder";
  const owner = [
    mode & 0o400 && "read",
    mode & 0o200 && "write",
    mode & 0o100 && (directory ? "open" : "run"),
  ]
    .filter(Boolean)
    .join(", ");
  const outside = mode & 0o77 ? "; others have access" : "; owner only";
  return `0${mode.toString(8)} · ${owner || "no owner access"}${outside}`;
}

export function Restoration({
  selection,
  onClose,
}: {
  selection: RestorationSelection;
  onClose: () => void;
}) {
  const [current, setCurrent] = useState(selection);
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState(false);
  const [error, setError] = useState("");
  const { preview, path } = current;
  const needed = preview.actions.length > 0 || preview.resuming;
  const refresh = async () => {
    setBusy(true);
    setError("");
    try {
      setCurrent(await ipc.refreshRestoration(path));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const apply = async () => {
    setBusy(true);
    setError("");
    try {
      await ipc.applyRestoration(path, preview.id);
      setDone(true);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const open = async () => {
    setBusy(true);
    setError("");
    try {
      await ipc.openProject(path);
      onClose();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog
      open
      onClose={() => {
        if (!busy) onClose();
      }}
      title="Restore copied project"
      width={720}
      description="Review the permissions and empty folders qboot can restore from this project's saved records. Document and code contents stay unchanged."
      className="restoration-dialog"
    >
      <p className="mono small restoration-path">{path}</p>
      {done ? (
        <p role="status">Restoration complete. You can now open the project.</p>
      ) : (
        <>
          <p>
            {preview.resuming
              ? "Continue the recorded restoration."
              : needed
                ? `${preview.actions.length} verified changes are ready for your review.`
                : "This copy needs no repairs."}
          </p>
          {preview.actions.length > 0 && (
            <div
              className="restoration-changes"
              tabIndex={0}
              role="region"
              aria-label="Verified restoration changes"
            >
              <ul>
                {preview.actions.map((action) => (
                  <li key={action.path}>
                    <p className="mono small restoration-path">{action.path}</p>
                    <p>
                      {action.directory
                        ? "Create an empty private folder"
                        : "Restore file permissions"}
                    </p>
                    <p className="small muted">
                      {permissions(action.fromMode, action.directory)} →{" "}
                      {permissions(action.toMode, action.directory)}
                    </p>
                    <p className="small muted">{action.reason}</p>
                  </li>
                ))}
              </ul>
            </div>
          )}
        </>
      )}
      {error && (
        <p role="alert" className="restoration-error">
          {error}{" "}
          {done ? "You can retry opening or close this preview." : "Preview again before retrying."}
        </p>
      )}
      {busy && <p role="status">{done ? "Opening project…" : "Checking project records…"}</p>}
      <div className="dialog-actions">
        <button className="button" disabled={busy} onClick={onClose}>
          {done ? "Close" : "Cancel"}
        </button>
        {!done && (
          <button className="button" disabled={busy} onClick={() => void refresh()}>
            Preview again
          </button>
        )}
        {done || !needed ? (
          <button
            className="button button-primary"
            disabled={busy || (!done && Boolean(error))}
            onClick={() => void open()}
          >
            Open project
          </button>
        ) : (
          <button
            className="button button-primary"
            disabled={busy || Boolean(error)}
            onClick={() => void apply()}
          >
            {preview.resuming ? "Continue restoration" : "Apply verified changes"}
          </button>
        )}
      </div>
    </Dialog>
  );
}
