import { House } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { SectionLabel, StatusIcon } from "../components/primitives";
import { Tooltip } from "../components/Tooltip";
import type { ProjectView } from "../ipc/bindings.gen";
import { NAV_ITEMS, useUi, type NavItem } from "../store/ui";
import { FileTree } from "./FileTree";
import { itemName, itemStatus, layerOf } from "./project";

function Row({ view, item, compact }: { view: ProjectView; item: NavItem; compact: boolean }) {
  const selected = useUi((s) => s.selected === item);
  const select = useUi((s) => s.select);
  const status = itemStatus(view, item);
  const rounds = item !== "home" && item !== "sprint0" ? (layerOf(view, item)?.rounds ?? 0) : 0;
  const row = (
    <button
      className={`nav-row${selected ? " nav-row-selected" : ""}`}
      role="option"
      aria-selected={selected}
      aria-label={compact ? itemName(item) : undefined}
      data-item={item}
      onClick={() => select(item)}
      onDoubleClick={() => {
        select(item);
        useUi.getState().setFocus("main");
      }}
      tabIndex={-1}
    >
      {status ? (
        <StatusIcon status={status} size={14} />
      ) : (
        <House size={14} aria-hidden className="tone-muted" />
      )}
      {!compact && <span className="nav-label">{itemName(item)}</span>}
      {!compact && rounds > 0 && <span className="nav-detail tabular">R{rounds}</span>}
    </button>
  );
  return compact ? <Tooltip content={itemName(item)}>{row}</Tooltip> : row;
}

function NavList({ view, compact }: { view: ProjectView; compact: boolean }) {
  return (
    <>
      <Row view={view} item="home" compact={compact} />
      {compact ? <div className="nav-gap" /> : <SectionLabel>Layers</SectionLabel>}
      {NAV_ITEMS.slice(1).map((item) => (
        <Row key={item} view={view} item={item} compact={compact} />
      ))}
    </>
  );
}

/** Keyboard selection: ↑/↓, j/k, Home/End; ⏎ moves focus to main. */
function onNavKey(e: React.KeyboardEvent) {
  const ui = useUi.getState();
  const i = NAV_ITEMS.indexOf(ui.selected);
  const go = (n: number) => {
    e.preventDefault();
    ui.select(NAV_ITEMS[Math.max(0, Math.min(NAV_ITEMS.length - 1, n))] ?? "home");
  };
  switch (e.key) {
    case "ArrowDown":
    case "j":
      return go(i + 1);
    case "ArrowUp":
    case "k":
      return go(i - 1);
    case "Home":
      return go(0);
    case "End":
      return go(NAV_ITEMS.length - 1);
    case "Enter":
      e.preventDefault();
      ui.setFocus("main");
  }
}

function Files({ view }: { view: ProjectView }) {
  return (
    <div className="sidebar-files">
      <SectionLabel>Files</SectionLabel>
      <FileTree files={view.project.files} />
    </div>
  );
}

export function Sidebar({ view, width }: { view: ProjectView; width: number }) {
  return (
    <nav className="sidebar" style={{ width }} aria-label="Sidebar">
      <div
        role="listbox"
        aria-label="Project"
        className="nav-list"
        data-region="sidebar"
        tabIndex={-1}
        onKeyDown={onNavKey}
      >
        <NavList view={view} compact={false} />
      </div>
      <Files view={view} />
    </nav>
  );
}

/** 56 px icon rail; expands as an overlay on hover (150 ms) or focus (spec/09 §3.3). */
export function Rail({ view, width }: { view: ProjectView; width: number }) {
  const focused = useUi((s) => s.focus === "sidebar");
  const [hover, setHover] = useState(false);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const expanded = focused || hover;
  return (
    <div
      className="rail-slot"
      onMouseEnter={() => {
        timer.current = window.setTimeout(() => setHover(true), 150);
      }}
      onMouseLeave={() => {
        window.clearTimeout(timer.current);
        setHover(false);
      }}
    >
      <nav
        className={`sidebar rail${expanded ? " rail-expanded" : ""}`}
        style={expanded ? { width } : undefined}
        aria-label="Sidebar"
      >
        <div
          role="listbox"
          aria-label="Project"
          className="nav-list"
          data-region="sidebar"
          tabIndex={-1}
          onKeyDown={onNavKey}
        >
          <NavList view={view} compact={!expanded} />
        </div>
        {expanded && <Files view={view} />}
      </nav>
    </div>
  );
}
