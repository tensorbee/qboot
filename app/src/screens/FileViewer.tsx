import { FileCode, FolderSearch, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { Badge, Kbd, StatusIcon } from "../components/primitives";
import type { DocBlock, FileView, Inline } from "../ipc/bindings.gen";
import { errorMessage, ipc } from "../ipc/client";
import { openInEditor } from "../lib/commands";
import { tokenize } from "../lib/syntax";
import { useUi } from "../store/ui";

/** Trace chips can be selectable (document review, spec/09 §5.8). */
export interface ChipSelect {
  selected: string | null;
  onSelect: (id: string) => void;
}

function Inlines({
  inlines,
  chips,
  onLink,
}: {
  inlines: Inline[];
  chips?: ChipSelect;
  onLink?: (url: string) => void;
}) {
  const showFile = useUi((s) => s.showFile);
  return (
    <>
      {inlines.map((i, n) => {
        switch (i.type) {
          case "text":
            return <span key={n}>{i.text}</span>;
          case "strong":
            return <strong key={n}>{i.text}</strong>;
          case "emphasis":
            return <em key={n}>{i.text}</em>;
          case "code":
            return (
              <code key={n} className="doc-code-inline">
                {i.text}
              </code>
            );
          case "trace":
            // Trace tags render as chips; the file keeps plain brackets (spec/04 §9).
            return (
              <span key={n} className="trace" aria-label={`traces ${i.ids.join(", ")}`}>
                {i.ids.map((id) =>
                  chips ? (
                    <button
                      key={id}
                      className={`trace-chip trace-chip-button${chips.selected === id ? " trace-chip-on" : ""}`}
                      aria-pressed={chips.selected === id}
                      onClick={() => chips.onSelect(id)}
                    >
                      {id}
                    </button>
                  ) : (
                    <span key={id} className="trace-chip">
                      {id}
                    </span>
                  ),
                )}
              </span>
            );
          case "link": {
            // Project files open in the viewer; other links are shown, not followed.
            const local = !/^[a-z]+:/i.test(i.url) && !i.url.startsWith("#");
            return local ? (
              <button
                key={n}
                className="doc-link"
                onClick={() =>
                  (onLink ?? showFile)(i.url.replace(/^\.\//, "").split("#")[0] ?? i.url)
                }
              >
                {i.text}
              </button>
            ) : (
              <span key={n} className="doc-link-external" title={i.url}>
                {i.text}
              </span>
            );
          }
        }
      })}
    </>
  );
}

export function Block({
  block,
  chips,
  onLink,
}: {
  block: DocBlock;
  chips?: ChipSelect;
  onLink?: (url: string) => void;
}) {
  switch (block.type) {
    case "heading": {
      const level = Math.min(block.level, 4);
      const Tag = `h${level + 1}` as "h2" | "h3" | "h4" | "h5";
      return (
        <Tag className={`doc-h doc-h${block.level}`} data-line={block.line}>
          <Inlines inlines={block.inlines} chips={chips} onLink={onLink} />
        </Tag>
      );
    }
    case "paragraph":
      return (
        <p className="doc-p" data-line={block.line}>
          <Inlines inlines={block.inlines} chips={chips} onLink={onLink} />
        </p>
      );
    case "list_item":
      return (
        <div
          className={`doc-li${block.ordered ? " doc-li-ordered" : ""}`}
          style={{ paddingLeft: `${block.depth * 20}px` }}
          data-line={block.line}
        >
          <span className="doc-bullet" aria-hidden>
            {block.ordered ? "·" : "■"}
          </span>
          <span>
            <Inlines inlines={block.inlines} chips={chips} onLink={onLink} />
          </span>
        </div>
      );
    case "code":
      return (
        <pre className="doc-pre" data-line={block.line}>
          {block.lang && <span className="doc-pre-lang">{block.lang}</span>}
          <code>{block.text}</code>
        </pre>
      );
    case "quote":
      return (
        <blockquote className="doc-quote" data-line={block.line}>
          <Inlines inlines={block.inlines} chips={chips} onLink={onLink} />
        </blockquote>
      );
    case "rule":
      return <hr className="doc-rule" />;
    case "table":
      return (
        <table className="doc-table" data-line={block.line}>
          <tbody>
            {block.rows.map((row, r) => (
              <tr key={r}>
                {row.map((cell, c) =>
                  r === 0 ? <th key={c}>{cell}</th> : <td key={c}>{cell}</td>,
                )}
              </tr>
            ))}
          </tbody>
        </table>
      );
    case "marker":
      return (
        <div className="doc-marker" data-line={block.line}>
          {block.text.replace(/^<!--\s*|\s*-->$/g, "")}
        </div>
      );
  }
}

function Source({ view, highlight }: { view: FileView; highlight: number | null }) {
  const lang = view.kind === "toml" ? "toml" : view.kind === "json" ? "json" : null;
  const lines = view.text.replace(/\n$/, "").split("\n");
  return (
    <ol className="source" aria-label="File contents">
      {lines.map((line, i) => {
        const n = i + 1;
        return (
          <li
            key={n}
            className={`source-line${n === highlight ? " source-line-hit" : ""}`}
            data-line={n}
            aria-current={n === highlight ? "location" : undefined}
          >
            <span className="source-n" aria-hidden>
              {n}
            </span>
            <span className="source-text">
              {lang
                ? tokenize(line, lang).map((t, k) => (
                    <span key={k} className={t.cls ? `tok-${t.cls}` : undefined}>
                      {t.text}
                    </span>
                  ))
                : line || " "}
            </span>
          </li>
        );
      })}
    </ol>
  );
}

/** A project file in the main region (spec/09 §5.14), or its error view (§9). */
export function FileViewer({ path, line }: { path: string; line: number | null }) {
  const revision = useUi((s) => s.fileRevisions[path] ?? 0);
  const closeFile = useUi((s) => s.closeFile);
  const [view, setView] = useState<FileView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const body = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let live = true;
    ipc
      .viewFile(path)
      .then((v) => {
        if (!live) return;
        setView(v);
        setError(null);
      })
      .catch((e) => live && setError(errorMessage(e)));
    return () => {
      live = false;
    };
  }, [path, revision]);

  const target = view?.problem?.line ?? line;
  useEffect(() => {
    if (!view || !target) return;
    // The block starting at or just before the line (documents group lines).
    const candidates = [...(body.current?.querySelectorAll<HTMLElement>("[data-line]") ?? [])];
    const el = candidates
      .filter((e) => Number(e.dataset.line) <= target)
      .reduce<HTMLElement | null>(
        (best, e) => (!best || Number(e.dataset.line) >= Number(best.dataset.line) ? e : best),
        null,
      );
    el?.scrollIntoView({ block: "center", behavior: "instant" as ScrollBehavior });
    // Mark the target in documents too (source views mark the line itself).
    if (!el || el.classList.contains("source-line")) return;
    el.classList.add("doc-target");
    return () => el.classList.remove("doc-target");
  }, [view, target]);

  const problem = view?.problem ?? null;
  return (
    <div className="viewer">
      <div className="viewer-bar">
        <span className="viewer-path mono truncate">{path}</span>
        {view?.generated && <Badge>Generated</Badge>}
        {problem && <Badge tone="critical">Error</Badge>}
        <span className="viewer-actions">
          <button
            className="button button-ghost"
            onClick={() => openInEditor(path, target ?? undefined)}
          >
            <FileCode size={14} aria-hidden /> Open in editor <Kbd shortcut="mod+E" />
          </button>
          <button
            className="button button-ghost"
            onClick={() =>
              ipc.reveal(path).catch((e) => useUi.getState().pushToast("critical", errorMessage(e)))
            }
          >
            <FolderSearch size={14} aria-hidden /> Reveal
          </button>
          <button className="icon-button" aria-label="Close file" onClick={closeFile}>
            <X size={14} />
          </button>
        </span>
      </div>
      {error && (
        <div className="viewer-error" role="alert">
          <StatusIcon status="failed" size={14} label="" />
          {error}
        </div>
      )}
      {view?.generated && !problem && (
        <p className="viewer-note muted small">
          Generated by qboot from its stores. Edits to this file are overwritten.
        </p>
      )}
      {problem && (
        <div className="problem" role="alert">
          <div className="problem-head">
            <StatusIcon status="failed" size={14} label="" />
            <span>
              Line {problem.line}: {problem.message}
            </span>
          </div>
          <p className="problem-fix muted small">
            <span className="mono">{problem.code}</span> · Fix the file in your editor; qboot
            reloads it as soon as it is saved.
          </p>
        </div>
      )}
      <div
        className="viewer-body"
        ref={body}
        role="region"
        tabIndex={0}
        aria-label={`Contents of ${path}`}
      >
        {view &&
          (view.kind === "binary" ? (
            <div className="doc">
              <h2 className="doc-h">Binary document</h2>
              <p className="doc-p">{view.binaryBytes?.toLocaleString()} bytes</p>
              <p className="doc-p muted">
                Use Open in editor or Reveal to open the original document.
              </p>
            </div>
          ) : view.blocks && !problem ? (
            <article className="doc">
              {view.blocks.map((b, i) => (
                <Block key={i} block={b} />
              ))}
            </article>
          ) : (
            <Source view={view} highlight={problem?.line ?? line} />
          ))}
      </div>
    </div>
  );
}
