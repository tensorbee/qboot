import { ChevronDown, ChevronRight, FileText } from "lucide-react";
import { useMemo, useState } from "react";

import { StatusIcon, type Status } from "../components/primitives";
import type { FileBadge, FileEntry, ReviewStatus } from "../ipc/bindings.gen";
import { inTauri, ipc } from "../ipc/client";
import { useUi } from "../store/ui";

interface Node {
  name: string;
  path: string;
  file?: FileEntry;
  children: Node[];
}

/** Folders collapsed by default: deep or generated areas. */
const COLLAPSED = ["docs/interview", "docs/diagrams", "docs/reports", "backlog/tasks"];

const BADGE: Record<FileBadge, [Status, string] | null> = {
  none: null,
  approved: ["approved", "approved"],
  review: ["current", "changed since approval"],
  stale: ["stale", "stale"],
  generated: null,
  error: ["failed", "does not parse"],
};

/** Review badges (spec/09 §5.13): the worst status of a file's reviewed artifacts. */
const REVIEW_ORDER: ReviewStatus[] = ["needs_human", "overridden", "accepted"];
const REVIEW_MARK: Record<ReviewStatus, [Status, string] | null> = {
  accepted: ["approved", "review accepted"],
  needs_human: ["open", "review needs you"],
  overridden: ["stale", "accepted with override"],
  discarded: null,
};

function useReviews(): Map<string, ReviewStatus> {
  const reviews = useUi((s) => s.boot?.project?.project.reviews);
  const running = useUi((s) => s.review?.artifact ?? null);
  return useMemo(() => {
    const out = new Map<string, ReviewStatus>();
    for (const r of reviews ?? []) {
      const path = r.artifact.split("#")[0] ?? r.artifact;
      const cur = out.get(path);
      if (!cur || REVIEW_ORDER.indexOf(r.status) < REVIEW_ORDER.indexOf(cur))
        out.set(path, r.status);
    }
    if (running) out.delete(running.split("#")[0] ?? running);
    return out;
  }, [reviews, running]);
}

export function buildTree(files: FileEntry[]): Node[] {
  const root: Node = { name: "", path: "", children: [] };
  for (const f of files) {
    const parts = f.path.split("/");
    let node = root;
    parts.forEach((part, i) => {
      const path = parts.slice(0, i + 1).join("/");
      let child = node.children.find((c) => c.name === part && !c.file === i < parts.length - 1);
      if (!child) {
        child = { name: part, path, children: [] };
        if (i === parts.length - 1) child.file = f;
        node.children.push(child);
      }
      node = child;
    });
  }
  // Folders first, then files; both alphabetical.
  const sort = (n: Node) => {
    n.children.sort((a, b) =>
      !a.file === !b.file ? a.name.localeCompare(b.name) : a.file ? 1 : -1,
    );
    n.children.forEach(sort);
  };
  sort(root);
  return root.children;
}

interface Row {
  node: Node;
  depth: number;
}

function visible(nodes: Node[], collapsed: Set<string>, depth = 0): Row[] {
  return nodes.flatMap((node) => [
    { node, depth },
    ...(!node.file && !collapsed.has(node.path)
      ? visible(node.children, collapsed, depth + 1)
      : []),
  ]);
}

/** Folders that contain a file with a problem or a change stay visible. */
function attention(node: Node): boolean {
  if (node.file)
    return (
      node.file.badge === "error" || node.file.badge === "review" || node.file.badge === "stale"
    );
  return node.children.some(attention);
}

/** Files sidebar section (spec/09 §5.14): a tree with state badges. */
export function FileTree({ files }: { files: FileEntry[] }) {
  const tree = useMemo(() => buildTree(files), [files]);
  const openFile = useUi((s) => s.openFile?.path ?? null);
  const showFile = useUi((s) => s.showFile);
  const reviews = useReviews();
  const runningReview = useUi((s) => (s.busy ? (s.review?.artifact.split("#")[0] ?? null) : null));
  const [collapsed, setCollapsed] = useState<Set<string>>(() => {
    const all = new Set(COLLAPSED);
    // Expand folders that hold something needing attention.
    const walk = (n: Node) => {
      if (!n.file && attention(n)) all.delete(n.path);
      n.children.forEach(walk);
    };
    tree.forEach(walk);
    return all;
  });
  const [active, setActive] = useState<string | null>(null);
  const rows = visible(tree, collapsed);
  const current = active ?? openFile ?? rows[0]?.node.path ?? null;

  const toggle = (path: string, open?: boolean) =>
    setCollapsed((c) => {
      const next = new Set(c);
      const isOpen = !next.has(path);
      if (open ?? !isOpen) next.delete(path);
      else next.add(path);
      return next;
    });

  const focusRow = (path: string) => {
    setActive(path);
    document.querySelector<HTMLElement>(`[data-tree-path="${CSS.escape(path)}"]`)?.focus();
  };

  const onKey = (e: React.KeyboardEvent, row: Row) => {
    const i = rows.findIndex((r) => r.node.path === row.node.path);
    const go = (n: number) => {
      const r = rows[Math.max(0, Math.min(rows.length - 1, n))];
      if (r) focusRow(r.node.path);
    };
    switch (e.key) {
      case "ArrowDown":
        e.preventDefault();
        return go(i + 1);
      case "ArrowUp":
        e.preventDefault();
        return go(i - 1);
      case "ArrowRight":
        e.preventDefault();
        if (!row.node.file) toggle(row.node.path, true);
        return;
      case "ArrowLeft":
        e.preventDefault();
        if (!row.node.file && !collapsed.has(row.node.path)) return toggle(row.node.path, false);
        // Up to the parent folder.
        return focusRow(row.node.path.split("/").slice(0, -1).join("/") || row.node.path);
      case "Enter":
        e.preventDefault();
        e.stopPropagation();
        if (row.node.file) showFile(row.node.path);
        else toggle(row.node.path);
    }
  };

  return (
    <ul className="tree" role="tree" aria-label="Files">
      {rows.map((row) => {
        const { node, depth } = row;
        const isOpen = !collapsed.has(node.path);
        const badge = node.file ? BADGE[node.file.badge] : null;
        const reviewStatus = node.file ? reviews.get(node.path) : undefined;
        const review = reviewStatus ? REVIEW_MARK[reviewStatus] : null;
        const reviewing = runningReview === node.path;
        const selected = node.file !== undefined && node.path === openFile;
        return (
          <li
            key={node.path}
            role="treeitem"
            aria-level={depth + 1}
            aria-expanded={node.file ? undefined : isOpen}
            aria-selected={node.file ? selected : undefined}
            aria-label={`${node.name}${badge ? `, ${badge[1]}` : ""}${review ? `, ${review[1]}` : ""}${reviewing ? ", review running" : ""}${node.file?.badge === "generated" ? ", generated" : ""}`}
            tabIndex={node.path === current ? 0 : -1}
            data-tree-path={node.path}
            className={`tree-row${selected ? " tree-row-selected" : ""}${node.file?.badge === "generated" ? " tree-row-generated" : ""}`}
            style={{ paddingLeft: `${8 + depth * 14}px` }}
            onClick={() => {
              setActive(node.path);
              if (node.file) showFile(node.path);
              else toggle(node.path);
            }}
            onKeyDown={(e) => onKey(e, row)}
            onContextMenu={(e) => {
              if (!node.file || !inTauri()) return;
              e.preventDefault();
              ipc.contextMenu("file", node.path).catch(() => {});
            }}
          >
            {node.file ? (
              <FileText size={13} aria-hidden className="tone-muted" />
            ) : isOpen ? (
              <ChevronDown size={13} aria-hidden />
            ) : (
              <ChevronRight size={13} aria-hidden />
            )}
            <span className="tree-name truncate">{node.name}</span>
            {reviewing && <StatusIcon status="progress" size={11} label="" />}
            {review && <StatusIcon status={review[0]} size={11} label="" />}
            {badge && <StatusIcon status={badge[0]} size={11} label="" />}
          </li>
        );
      })}
    </ul>
  );
}
