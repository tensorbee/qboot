import { ArrowLeft, FileCode, FolderSearch, RefreshCw, Square } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

import { Badge, TitleMeta } from "../components/primitives";
import type {
  DocumentSource,
  SourceCursor,
  SourceRow,
  SourceSelection,
  SourceServiceView,
} from "../ipc/bindings.gen";
import { errorMessage, ipc } from "../ipc/client";
import { openInEditor } from "../lib/commands";
import { useUi } from "../store/ui";
import { FileViewer } from "./FileViewer";

function status(row: SourceRow): string {
  if (row.managedCurrent) return "Registered artefact · retained history";
  if (!row.observedPresent) return "Retained history";
  if (row.status === "ready") return "Text retained";
  if (row.status === "partial") return "Partial text";
  if (row.status === "extraction_needed")
    return row.extractionAttempted || !["pdf", "docx"].includes(row.format)
      ? "Extraction needed"
      : "Text not extracted";
  return row.status === "invalid_text" ? "Invalid text" : "Unsupported format";
}

const formats: Record<SourceRow["format"], string> = {
  markdown: "Markdown",
  text: "Text",
  pdf: "PDF",
  docx: "DOCX",
  transcript: "Transcript",
  extraction_needed: "Media",
  unsupported: "Unsupported",
};

/** A guarded read view; placing documents in docs/ never approves their claims. */
export function Sources({ initialPath }: { initialPath?: string }) {
  const revision = useUi((s) => s.sourceRevision);
  const readOnly = useUi((s) => s.boot?.readOnly ?? true);
  const [service, setService] = useState<SourceServiceView | null>(null);
  const [pageAfter, setPageAfter] = useState<string | null>(null);
  const [detail, setDetail] = useState<DocumentSource | null>(null);
  const selected = useRef<DocumentSource | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [operationError, setOperationError] = useState<string | null>(null);
  const [metadataFallback, setMetadataFallback] = useState(false);
  const [loading, setLoading] = useState(false);
  const [working, setWorking] = useState<"refresh" | "extract" | null>(null);
  const serial = useRef(0);
  const navigation = useRef(0);
  const invalidate = useCallback(() => {
    serial.current++;
  }, []);

  const reload = useCallback(
    async (cursor: SourceCursor | null = null) => {
      const ticket = ++serial.current;
      setLoading(true);
      try {
        const next = await ipc.sources(cursor);
        if (ticket !== serial.current) return;
        setService(next);
        setPageAfter(cursor?.after ?? null);
        const previous = selected.current;
        if (previous || initialPath) {
          const row = next.sources.rows.find((r) => r.path === previous?.selection.path);
          const viewed =
            previous &&
            (!previous.selectedIsObserved || row?.managedCurrent || row?.observedPresent === false)
              ? await ipc.source({
                  ...previous.selection,
                  inventoryHead: next.sources.inventoryHead,
                })
              : await ipc.sourcePath(previous?.selection.path ?? initialPath ?? "");
          if (ticket !== serial.current) return;
          selected.current = viewed;
          setDetail(viewed);
        }
        setError(null);
        setMetadataFallback(false);
      } catch (e) {
        if (ticket === serial.current) {
          setError(errorMessage(e));
          if (initialPath) setMetadataFallback(true);
        }
      } finally {
        if (ticket === serial.current) setLoading(false);
      }
    },
    [initialPath],
  );

  useEffect(() => {
    let live = true;
    void Promise.resolve().then(() => {
      if (live) void reload();
    });
    return () => {
      live = false;
      invalidate();
    };
  }, [reload, revision, invalidate]);

  const open = async (selection: SourceSelection, before: number | null = null) => {
    navigation.current++;
    const ticket = ++serial.current;
    setLoading(true);
    try {
      const next = await ipc.source(selection, before);
      if (ticket !== serial.current) return;
      if (before !== null && selected.current?.selection.receipt === selection.receipt) {
        next.history = [...selected.current.history, ...next.history];
      }
      selected.current = next;
      setDetail(next);
      setError(null);
    } catch (e) {
      if (ticket === serial.current) setError(errorMessage(e));
    } finally {
      if (ticket === serial.current) setLoading(false);
    }
  };
  const mutate = async (kind: "refresh" | "extract") => {
    setOperationError(null);
    setWorking(kind);
    try {
      if (kind === "extract" && selected.current) {
        const location = navigation.current;
        const path = selected.current.selection.path;
        await ipc.extractSource(selected.current.selection);
        if (location === navigation.current && selected.current?.selection.path === path) {
          const next = await ipc.sourcePath(path);
          if (location === navigation.current && selected.current?.selection.path === path) {
            selected.current = next;
            setDetail(next);
          }
        }
      } else await ipc.refreshSources();
      await reload();
    } catch (e) {
      setOperationError(errorMessage(e));
    } finally {
      setWorking(null);
    }
  };
  const back = () => {
    navigation.current++;
    serial.current++;
    selected.current = null;
    setDetail(null);
    setError(null);
    setLoading(false);
    if (initialPath) useUi.getState().select("sources");
  };
  const ready = service?.sources.state === "ready";
  const blocked = loading || working !== null || error !== null || !!service?.extractionRunning;
  const sources = service?.sources;
  const observedRow = sources?.rows.find(
    (row) => row.path === detail?.selection.path && row.receipt === detail.selection.receipt,
  );
  const cancelControl = (working === "extract" || service?.extractionRunning) && (
    <button
      className="button"
      onClick={() =>
        void ipc.cancelSourceExtraction().catch((e) => setOperationError(errorMessage(e)))
      }
    >
      <Square size={12} aria-hidden /> Cancel extraction
    </button>
  );
  const operationNotice = operationError ? (
    <div className="banner banner-warning" role="alert">
      {operationError}
      <button className="button button-ghost" onClick={() => setOperationError(null)}>
        Dismiss
      </button>
    </div>
  ) : null;
  if (metadataFallback && initialPath)
    return (
      <>
        <p className="banner banner-warning" role="status">
          Showing original-file metadata. {error}
        </p>
        {cancelControl && <div className="calls-toolbar">{cancelControl}</div>}
        {operationNotice}
        <FileViewer key={initialPath} path={initialPath} line={null} />
      </>
    );
  return (
    <>
      <div className="pane-title">
        <h1>{detail ? "Source document" : "Sources"}</h1>
        <TitleMeta
          cells={[
            detail
              ? detail.version.receivedAt
              : `${sources?.rows.length ?? 0} documents on this page`,
          ]}
        />
      </div>
      <div className="calls-toolbar">
        {detail && (
          <button className="button button-ghost" onClick={back}>
            <ArrowLeft size={14} aria-hidden /> Sources
          </button>
        )}
        <button
          className="button"
          disabled={
            !service ||
            loading ||
            working !== null ||
            readOnly ||
            service?.extractionRunning ||
            sources?.state === "inactive"
          }
          onClick={() => void mutate("refresh")}
        >
          <RefreshCw size={14} aria-hidden /> Refresh sources
        </button>
        {!ready && (
          <button
            className="button button-ghost"
            disabled={loading || working !== null}
            onClick={() => void reload()}
          >
            Reload observation
          </button>
        )}
        {detail?.observedPresent && (
          <>
            <button
              className="button button-ghost"
              onClick={() => void openInEditor(detail.selection.path)}
            >
              <FileCode size={14} aria-hidden /> Open in editor
            </button>
            <button
              className="button button-ghost"
              onClick={() =>
                void ipc.reveal(detail.selection.path).catch((e) => setError(errorMessage(e)))
              }
            >
              <FolderSearch size={14} aria-hidden /> Reveal
            </button>
            {detail.canExtract && service?.workerAvailable && (
              <button
                className="button"
                disabled={blocked || !ready}
                onClick={() => void mutate("extract")}
              >
                Extract text
              </button>
            )}
          </>
        )}
        {cancelControl}
      </div>
      {loading && (
        <p className="muted calls-empty" role="status">
          Reading retained source evidence…
        </p>
      )}
      {working && (
        <p className="muted calls-empty" role="status">
          {working === "extract" ? "Extracting text locally…" : "Refreshing source inventory…"}
        </p>
      )}
      {error && (
        <p className="banner banner-warning" role="alert">
          {error} The last shown view may be out of date; reload before extracting.
        </p>
      )}
      {operationNotice}
      {sources?.state === "retained" && (
        <p className="banner banner-warning" role="status">
          Read-only retained observation. Current disk presence is unverified; extraction is
          disabled.
        </p>
      )}
      {sources?.reason && (
        <p className="banner banner-warning" role="status">
          {sources.reason}
        </p>
      )}
      {!service?.workerAvailable && service?.workerProblem && (
        <p className="muted calls-empty">
          Local text extraction is unavailable: {service.workerProblem}
        </p>
      )}
      <div
        className="calls-viewport sources-body"
        role="region"
        aria-label="Source evidence"
        tabIndex={0}
      >
        {detail ? (
          <article className="doc">
            <h2 className="doc-h mono sources-path">{detail.selection.path}</h2>
            <p className="doc-p">
              <Badge>
                {detail.selectedIsObserved ? "Observed version" : "Historical retained version"}
              </Badge>{" "}
              {!detail.observedPresent && "Not present in the last observation."}
            </p>
            {detail.managedCurrent && (
              <p className="doc-p">
                This path matched its registered version in the last observation. Showing earlier
                retained input.
              </p>
            )}
            <p className="doc-p small muted">
              Retained text is source material. It has not been approved as application
              requirements.
            </p>
            {observedRow?.problem && (
              <p className="doc-p" role="alert">
                {observedRow.problem}
              </p>
            )}
            {!detail.preview && observedRow?.status === "extraction_needed" && (
              <p className="doc-p">
                <Badge>{detail.canExtract ? "Text not extracted" : "Extraction needed"}</Badge>
              </p>
            )}
            <label className="sources-version">
              Retained version{" "}
              <select
                value={detail.selection.receipt}
                disabled={blocked}
                onChange={(e) => void open({ ...detail.selection, receipt: e.target.value })}
              >
                {!detail.history.some((v) => v.receipt === detail.selection.receipt) && (
                  <option value={detail.selection.receipt}>
                    {detail.version.receivedAt} · {detail.version.receipt.slice(0, 12)}
                  </option>
                )}
                {detail.history.map((v) => (
                  <option value={v.receipt} key={v.receipt}>
                    {v.receivedAt} · {v.receipt.slice(0, 12)}
                    {v.extractionAttempted ? " · extracted" : ""}
                  </option>
                ))}
              </select>
            </label>
            {detail.nextHistory !== null && (
              <button
                className="button button-ghost"
                disabled={blocked}
                onClick={() => void open(detail.selection, detail.nextHistory)}
              >
                Older versions
              </button>
            )}
            <dl className="sources-metadata">
              <dt>Original SHA256</dt>
              <dd className="mono">{detail.version.sha256}</dd>
              <dt>Receipt</dt>
              <dd className="mono">{detail.version.receipt}</dd>
            </dl>
            {detail.preview ? (
              <>
                <p className="doc-p">
                  <Badge>
                    {detail.preview.status === "extraction_needed"
                      ? "Text extraction needed"
                      : detail.preview.status === "partial"
                        ? "Partial text"
                        : "Text retained"}
                  </Badge>
                </p>
                <p className="doc-p muted small">
                  {detail.preview.extractor} · {detail.preview.coverage}
                </p>
                {detail.preview.notices.map((notice, i) => (
                  <p key={i} className="doc-p">
                    {notice}
                  </p>
                ))}
                {detail.preview.truncated && (
                  <p className="doc-p" role="status">
                    Preview limited to 64 KiB and 200 units. The complete extraction is retained.
                  </p>
                )}
                {detail.preview.metadataTruncated && (
                  <p className="doc-p" role="status">
                    Extraction details are shortened in this preview; the full details are retained.
                  </p>
                )}
                {detail.preview.units.map((unit) => (
                  <section key={unit.number} aria-label={unit.anchor}>
                    <h3 className="doc-h small">{unit.anchor}</h3>
                    <pre className="doc-pre sources-text">{unit.text}</pre>
                  </section>
                ))}
              </>
            ) : (
              <p className="doc-p muted">
                No text extraction is attached to this retained version. Scans and audio need
                another extraction step.
              </p>
            )}
          </article>
        ) : (
          <>
            <p className="sources-intro muted small">
              Place original documents anywhere under docs/. qboot retains their versions and
              provenance. Receiving a document does not approve its claims.
            </p>
            {!loading && sources?.rows.length === 0 && (
              <p className="calls-empty muted">No retained document sources in this observation.</p>
            )}
            {!!sources?.rows.length && (
              <table className="calls-table sources-table" aria-label="Document sources">
                <thead>
                  <tr>
                    <th scope="col">Document</th>
                    <th scope="col">Format</th>
                    <th scope="col">Text</th>
                  </tr>
                </thead>
                <tbody>
                  {sources.rows.map((row) => (
                    <tr key={row.path}>
                      <td>
                        <button
                          className="doc-link sources-path"
                          disabled={blocked}
                          onClick={() =>
                            void open({
                              path: row.path,
                              receipt: row.receipt,
                              inventoryHead: sources.inventoryHead,
                            })
                          }
                        >
                          {row.path}
                        </button>
                        {row.managedEdit && (
                          <p className="small">
                            Registered artefact changed outside qboot; review its approval status.
                          </p>
                        )}
                        {row.problem && <p className="small">{row.problem}</p>}
                      </td>
                      <td>{formats[row.format]}</td>
                      <td>{status(row)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
            {pageAfter && (
              <button
                className="button button-ghost"
                disabled={blocked}
                onClick={() => void reload()}
              >
                First documents
              </button>
            )}
            {sources?.next && (
              <button
                className="button"
                disabled={blocked}
                onClick={() => void reload(sources.next)}
              >
                Next documents
              </button>
            )}
          </>
        )}
      </div>
    </>
  );
}
