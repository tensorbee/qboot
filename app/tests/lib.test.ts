import { describe, expect, it } from "vitest";

import {
  approvedBoot,
  demoBoot,
  draftReviewBoot,
  interviewAnalysedBoot,
  interviewAnsweredBoot,
  playbackBoot,
  sourcesBoot,
  staleBoot,
} from "../src/ipc/fixtures.gen";
import { COMMANDS, availableCommands, parseCommand } from "../src/lib/commands";
import { tokenize } from "../src/lib/syntax";
import { buildTree } from "../src/layout/FileTree";
import { useUi } from "../src/store/ui";
import { contextShort, duration, homePath, hostOf, shortDate, shortTime } from "../src/lib/format";
import { fuzzyMatch } from "../src/lib/fuzzy";
import { keyName } from "../src/lib/keys";
import { layoutMode } from "../src/lib/layout";

const key = (k: string, mods: Partial<KeyboardEvent> = {}) =>
  ({
    key: k,
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    ...mods,
  }) as KeyboardEvent;

describe("layoutMode (spec/09 §3.3)", () => {
  it("switches at 1360 and 1100 px", () => {
    expect(layoutMode(2560)).toBe("wide");
    expect(layoutMode(1360)).toBe("wide");
    expect(layoutMode(1359)).toBe("rail");
    expect(layoutMode(1100)).toBe("rail");
    expect(layoutMode(1099)).toBe("narrow");
    expect(layoutMode(960)).toBe("narrow");
  });
});

describe("fuzzyMatch", () => {
  it("matches subsequences case-insensitively with positions", () => {
    expect(fuzzyMatch("tt", "Toggle theme")?.positions).toEqual([0, 7]);
    expect(fuzzyMatch("QUIT", "Quit qboot")).not.toBeNull();
    expect(fuzzyMatch("xyz", "Toggle theme")).toBeNull();
    expect(fuzzyMatch("", "Quit")?.score).toBe(0);
  });

  it("prefers word starts and runs", () => {
    const a = fuzzyMatch("th", "Toggle theme")?.score ?? 0;
    const b = fuzzyMatch("th", "Show help")?.score ?? -1;
    expect(a).toBeGreaterThan(b);
  });
});

describe("keyName", () => {
  it("names shortcuts with the platform modifier", () => {
    // jsdom's navigator.platform is not Mac: mod = Ctrl.
    expect(keyName(key("k", { ctrlKey: true }))).toBe("mod+k");
    expect(keyName(key("T", { ctrlKey: true, shiftKey: true }))).toBe("mod+shift+t");
    expect(keyName(key("?", { shiftKey: true }))).toBe("?");
    expect(keyName(key("F6", { shiftKey: true }))).toBe("shift+F6");
    expect(keyName(key("Escape"))).toBe("Escape");
  });
});

describe("format", () => {
  it("formats RFC 3339 timestamps", () => {
    expect(shortTime("2026-10-25T16:40:00Z")).toBe("Oct 25 16:40");
    expect(shortDate("2026-10-24T10:12:00Z")).toBe("Oct 24");
    expect(shortTime("garbage")).toBe("garbage");
  });
});

describe("commands", () => {
  it("parses aliases, names and slashes", () => {
    expect(parseCommand("/theme", true)?.id).toBe("toggle-theme");
    expect(parseCommand("  help ", false)?.id).toBe("help");
    expect(parseCommand("Toggle theme", false)?.id).toBe("toggle-theme");
    expect(parseCommand("/deploy", true)).toBeUndefined();
  });

  it("hides project commands without a project (no dead commands)", () => {
    expect(availableCommands(false).map((c) => c.id)).toEqual([
      "new-project",
      "open-folder",
      "help",
      "doctor",
      "settings",
      "toggle-theme",
      "quit",
    ]);
    expect(parseCommand("/sidebar", false)).toBeUndefined();
  });

  it("offers state-dependent commands only when they apply", () => {
    useUi.setState({ boot: null, openFile: null });
    const ids = () => availableCommands(true).map((c) => c.id);
    // No open file, no stale layer, no interview: those are hidden, everything else shows.
    const hidden = [
      "sources",
      "open-in-editor",
      "recheck",
      "start-layer",
      "run-round",
      "analyse-answers",
      "close-interview",
      "draft-documents",
      "approve-layer",
      "redraft",
      "cancel-call",
    ];
    expect(ids()).toEqual(COMMANDS.map((c) => c.id).filter((id) => !hidden.includes(id)));
    useUi.setState({ boot: sourcesBoot });
    expect(ids()).toContain("sources");
    useUi.setState({ boot: demoBoot });
    expect(ids()).not.toContain("sources");
    // Interview commands follow the round: analyse when all answered, then next round.
    useUi.setState({ boot: interviewAnsweredBoot });
    expect(ids()).toContain("analyse-answers");
    expect(ids()).not.toContain("run-round");
    useUi.setState({ boot: interviewAnalysedBoot });
    expect(ids()).toContain("run-round");
    expect(ids()).not.toContain("analyse-answers");
    expect(ids()).not.toContain("close-interview");
    // Drafting from playback; approve and redraft in review; nothing once approved.
    useUi.setState({ boot: playbackBoot });
    expect(ids()).toContain("draft-documents");
    expect(ids()).not.toContain("approve-layer");
    useUi.setState({ boot: draftReviewBoot });
    expect(ids()).toEqual(expect.arrayContaining(["approve-layer", "redraft"]));
    expect(ids()).not.toContain("draft-documents");
    useUi.setState({ boot: approvedBoot });
    expect(ids()).not.toContain("approve-layer");
    expect(ids()).not.toContain("redraft");
    useUi.setState({ busy: "round" });
    expect(ids()).toContain("cancel-call");
    useUi.setState({ busy: null });
    useUi.setState({ boot: staleBoot, openFile: { path: "docs/vision.md", line: null } });
    expect(ids()).toContain("open-in-editor");
    const recheck = availableCommands(true).find((c) => c.id === "recheck");
    expect(recheck?.name).toBe("Recheck Architecture");
    // A read-only window cannot recheck.
    useUi.setState({ boot: { ...staleBoot, readOnly: true } });
    expect(ids()).not.toContain("recheck");
    useUi.setState({ boot: null, openFile: null });
  });
});

describe("model formatting (header pill, Doctor)", () => {
  it("shortens context, durations, paths and URLs", () => {
    expect(contextShort(32768)).toBe("32K");
    expect(contextShort(131072)).toBe("128K");
    expect(contextShort(512)).toBe("512");
    expect(duration(640)).toBe("640 ms");
    expect(duration(81200)).toBe("81.2 s");
    expect(homePath("/Users/me/.config/qboot/config.toml")).toBe("~/.config/qboot/config.toml");
    expect(homePath("/home/me")).toBe("~");
    expect(homePath("/etc/qboot")).toBe("/etc/qboot");
    expect(hostOf("http://127.0.0.1:11434/v1")).toBe("127.0.0.1:11434");
  });

  it("parses ⌘D and ⌘, for Doctor and Settings", () => {
    expect(parseCommand("/doctor", false)?.id).toBe("doctor");
    expect(parseCommand("settings", false)?.id).toBe("settings");
  });
});

describe("syntax (TOML and JSON viewers)", () => {
  const classes = (line: string, lang: "toml" | "json") =>
    tokenize(line, lang)
      .filter((t) => t.cls)
      .map((t) => `${t.cls}:${t.text.trim()}`);

  it("tokenizes TOML keys, strings, numbers, headers and comments", () => {
    expect(classes('id = "R-VIS-001" # first', "toml")).toEqual([
      "key:id",
      "punct:=",
      'string:"R-VIS-001"',
      "comment:# first",
    ]);
    expect(classes("[[requirement]]", "toml")).toEqual(["header:[[requirement]]"]);
    expect(classes("round = 2", "toml")).toEqual(["key:round", "punct:=", "number:2"]);
    expect(classes("mandatory = false", "toml")).toEqual([
      "key:mandatory",
      "punct:=",
      "literal:false",
    ]);
    // The text is preserved exactly.
    const line = 'sources = ["Q-VIS-007", "Q-VIS-008"]';
    expect(
      tokenize(line, "toml")
        .map((t) => t.text)
        .join(""),
    ).toBe(line);
  });

  it("tells JSON keys from string values", () => {
    expect(classes('  "id": "system", "n": 3,', "json")).toEqual([
      'key:"id"',
      "punct::",
      'string:"system"',
      "punct:,",
      'key:"n"',
      "punct::",
      "number:3",
      "punct:,",
    ]);
  });
});

describe("file tree", () => {
  it("nests folders first, then files, alphabetically", () => {
    const f = (path: string) => ({
      path,
      kind: "markdown" as const,
      layer: null,
      badge: "none" as const,
    });
    const tree = buildTree([
      f("docs/vision.md"),
      f("CONVENTIONS.md"),
      f("docs/adr/ADR-0001-a.md"),
      f("backlog/stories/STORY-001.md"),
    ]);
    const names = (n: typeof tree): unknown[] =>
      n.map((x) => (x.file ? x.name : [x.name, names(x.children)]));
    expect(names(tree)).toEqual([
      ["backlog", [["stories", ["STORY-001.md"]]]],
      ["docs", [["adr", ["ADR-0001-a.md"]], "vision.md"]],
      "CONVENTIONS.md",
    ]);
  });
});
