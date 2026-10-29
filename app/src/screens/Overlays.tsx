import { Command as Cmdk } from "cmdk";
import { useMemo, useRef, useState } from "react";

import { Dialog } from "../components/Dialog";
import { Kbd } from "../components/primitives";
import type { ProjectView } from "../ipc/bindings.gen";
import { inTauri, ipc } from "../ipc/client";
import { availableCommands, runCommand } from "../lib/commands";
import { fuzzyMatch } from "../lib/fuzzy";
import type { LayoutMode } from "../lib/layout";
import { LAYER_NAMES, layerOf, stateLabel } from "../layout/project";
import { useUi, type Region } from "../store/ui";

function Highlighted({ text, positions }: { text: string; positions: number[] }) {
  return (
    <span>
      {[...text].map((c, i) => (
        <span key={i} className={positions.includes(i) ? "match" : undefined}>
          {c}
        </span>
      ))}
    </span>
  );
}

/** Command palette (spec/09 §5.15). */
export function CommandPalette({ mode, hasProject }: { mode: LayoutMode; hasProject: boolean }) {
  const open = useUi((s) => s.overlay === "palette");
  const close = useUi((s) => s.close);
  const [query, setQuery] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const items = useMemo(
    () =>
      availableCommands(hasProject)
        .map((command) => {
          const byName = fuzzyMatch(query, command.name);
          const byAlias = Math.max(
            ...command.aliases.map((a) => fuzzyMatch(query, a)?.score ?? -Infinity),
          );
          return {
            command,
            positions: byName?.positions ?? [],
            score: Math.max(byName?.score ?? -Infinity, byAlias),
          };
        })
        .filter((m) => m.score > -Infinity)
        .sort((a, b) => b.score - a.score),
    [query, hasProject],
  );
  // The highlighted command must be one that is listed: cmdk would otherwise
  // keep pointing aria-activedescendant at a filtered-out item.
  const [selected, setSelected] = useState("");
  const active = items.some((m) => m.command.id === selected)
    ? selected
    : (items[0]?.command.id ?? "");
  const onClose = () => {
    setQuery("");
    setSelected("");
    close();
  };
  return (
    <Dialog
      open={open}
      onClose={onClose}
      title="Command palette"
      width={640}
      className="palette"
      hideTitle
      initialFocus={input}
    >
      <Cmdk
        shouldFilter={false}
        label="Command palette"
        loop
        value={active}
        onValueChange={setSelected}
      >
        <Cmdk.Input
          ref={input}
          className="palette-input"
          value={query}
          onValueChange={setQuery}
          placeholder="Search commands"
        />
        <Cmdk.List className="palette-list">
          <Cmdk.Empty className="palette-empty muted">No matching commands</Cmdk.Empty>
          {items.map(({ command, positions }) => {
            const Icon = command.icon;
            return (
              <Cmdk.Item
                key={command.id}
                value={command.id}
                className="palette-row"
                onSelect={() => {
                  onClose();
                  runCommand(command.id, mode);
                }}
              >
                <Icon size={16} aria-hidden className="tone-muted" />
                <Highlighted text={command.name} positions={positions} />
                <span className="palette-hint faint truncate">{command.hint}</span>
                {command.shortcut && <Kbd shortcut={command.shortcut} />}
              </Cmdk.Item>
            );
          })}
        </Cmdk.List>
      </Cmdk>
    </Dialog>
  );
}

type Binding = [string, string];

const GLOBAL: Binding[] = [
  ["mod+K", "Command palette"],
  ["mod+D", "Doctor (model connection)"],
  ["mod+,", "Settings"],
  ["mod+O", "Open folder"],
  ["mod+E", "Open the file in your editor"],
  ["mod+shift+E", "Reveal in Finder"],
  ["mod+shift+R", "Reload files"],
  ["?", "Help"],
  ["F6", "Next region"],
  ["shift+F6", "Previous region"],
  ["mod+\\", "Toggle sidebar"],
  ["mod+I", "Toggle inspector"],
  ["mod+1", "Vision … Sprint 0 (⌘1–⌘5)"],
  ["mod+shift+T", "Toggle theme"],
  ["mod+=", "Zoom in / out (⌘= ⌘−)"],
  ["mod+.", "Cancel the running model call"],
  ["Escape", "Cancel the call, or close popover or overlay"],
  ["mod+W", "Close window"],
  ["mod+Q", "Quit"],
];

const REGION: Record<Region, [string, Binding[]]> = {
  sidebar: [
    "Sidebar",
    [
      ["↑↓", "Move selection (also j / k)"],
      ["Enter", "Open in main"],
      ["Home", "First / last (Home / End)"],
    ],
  ],
  main: ["Home", [["↑↓", "Scroll"]]],
  composer: [
    "Composer",
    [
      ["Enter", "Run"],
      ["shift+Enter", "New line"],
      ["/", "Command completion"],
      ["↑", "Previous entry"],
      ["Escape", "Leave composer"],
    ],
  ],
  inspector: [
    "Inspector",
    [
      ["↑↓", "Scroll"],
      ["mod+I", "Hide"],
    ],
  ],
};

/** The interview screen's keys (spec/09 §5.6). */
const INTERVIEW: [string, Binding[]] = [
  "Interview",
  [
    ["j", "Next / previous question (j / k)"],
    ["Enter", "Answer in the composer"],
    ["1", "Choose an option (1–6)"],
    ["D", "Accept the default"],
    ["shift+D", "Accept every remaining default"],
    ["S", "Skip"],
    ["mod+Enter", "Analyse answers"],
    ["N", "Next round"],
  ],
];

/** The playback screen's keys (spec/09 §5.7). */
const PLAYBACK: [string, Binding[]] = [
  "Playback",
  [
    ["Tab", "Next element in reading order"],
    ["M", "Mark the element wrong and write a note"],
    ["A", "Answer the element's open question"],
    ["R", "Redraw with notes"],
    ["V", "Changes since the last version"],
    ["[", "Previous / next diagram ([ / ])"],
    ["mod+Enter", "Draft documents"],
  ],
];

/** The document review screen's keys (spec/09 §5.8). */
const DOCUMENT: [string, Binding[]] = [
  "Document review",
  [
    ["T", "Next trace chip"],
    ["j", "Next / previous finding (j / k)"],
    ["Enter", "Jump to the finding"],
    ["F", "Repair with the finding"],
    ["Q", "Turn the finding into a question"],
    ["mod+E", "Open in editor"],
    ["mod+Enter", "Approve…"],
  ],
];

const MOUSE: Binding[] = [
  ["Click", "Focus and select"],
  ["Double-click", "Open"],
  ["Drag", "Resize panes at a divider"],
];

function summary(view: ProjectView | null, readOnly: boolean): string {
  if (!view) return "No project is open. Open the demo project to explore the interface.";
  const prefix = readOnly ? "Demo project, read-only. " : "";
  const layer = view.currentLayer;
  if (!layer || !view.nextStep) return `${prefix}Every layer is approved.`;
  const snap = layerOf(view, layer);
  const round = snap && snap.rounds > 0 ? ` (round ${snap.rounds})` : "";
  return `${prefix}${LAYER_NAMES[layer]} is ${stateLabel(snap?.state ?? "not_started")}${round}. Next step: ${view.nextStep.text}.`;
}

function Group({ title, bindings }: { title: string; bindings: Binding[] }) {
  return (
    <section className="help-group">
      <h3 className="section-label">{title}</h3>
      <dl>
        {bindings.map(([key, action]) => (
          <div key={key + action} className="help-row">
            <dt>
              {/^[A-Z][a-z]/.test(key) && !["Escape", "Enter", "Home", "Tab"].includes(key) ? (
                <span className="mouse-key">{key}</span>
              ) : (
                <Kbd shortcut={key} />
              )}
            </dt>
            <dd>{action}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

/** Help sheet (spec/09 §5.16). */
export function HelpSheet({ view, readOnly }: { view: ProjectView | null; readOnly: boolean }) {
  const open = useUi((s) => s.overlay === "help");
  const close = useUi((s) => s.close);
  const focus = useUi((s) => s.focus);
  // The main region's screen: interview, playback or document review.
  const screen = useUi((s) => {
    if (s.focus !== "main" || s.openFile) return null;
    const state = s.boot?.project?.project.layers.find((l) => l.layer === s.selected)?.state;
    if (state === "interviewing" || state === "not_started") return "interview";
    if (state === "playback") return "playback";
    if (state === "drafting" || state === "review") return "document";
    return null;
  });
  const [regionTitle, regionBindings] =
    screen === "interview"
      ? INTERVIEW
      : screen === "playback"
        ? PLAYBACK
        : screen === "document"
          ? DOCUMENT
          : REGION[focus];
  return (
    <Dialog open={open} onClose={close} title="Help" width={760} className="help">
      <p className="help-summary">{summary(view, readOnly)}</p>
      <div className="help-columns">
        <Group title="Global" bindings={GLOBAL} />
        <div>
          {view && <Group title={`${regionTitle} (focused)`} bindings={regionBindings} />}
          <Group title="Mouse and trackpad" bindings={MOUSE} />
        </div>
      </div>
    </Dialog>
  );
}

/** Quit / close confirmation when the composer holds unsent text. */
export function ConfirmDialogs() {
  const overlay = useUi((s) => s.overlay);
  const close = useUi((s) => s.close);
  const quitting = overlay === "confirm-quit";
  const open = quitting || overlay === "confirm-close";
  const primary = useRef<HTMLButtonElement>(null);
  const confirm = () => {
    close();
    if (inTauri()) (quitting ? ipc.quitApp() : ipc.closeWindow()).catch(() => {});
  };
  return (
    <Dialog
      open={open}
      onClose={close}
      title={quitting ? "Quit qboot?" : "Close this window?"}
      description="The composer has unsent text. It will be lost."
      width={440}
      initialFocus={primary}
    >
      <div className="dialog-actions">
        <button className="button" onClick={close}>
          Cancel
        </button>
        <button className="button button-primary" onClick={confirm} ref={primary}>
          {quitting ? "Quit" : "Close"} <Kbd shortcut="Enter" />
        </button>
      </div>
    </Dialog>
  );
}
