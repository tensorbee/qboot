# 00 — Overview

## 1. What qboot is

qboot is a desktop application for macOS (and Linux), built with Tauri v2: a Rust back
end that owns all project state and model calls, and a polished React + TypeScript
interface. It takes an empty folder to a repository that is
**ready for Sprint 1** of incremental development by a local Qwen model.

It does this by:

1. asking a fixed intake questionnaire (no model involved),
2. running model-driven requirement interviews for four design layers
   (vision → architecture → contracts → backlog),
3. playing the model's understanding back as diagrams and wireframes
   with every element traced to a requirement or an open question,
4. drafting the layer's spec documents and putting them, like every other artifact,
   through the review system (spec/15): deterministic checks first, then blind,
   evidence-bound review calls, then repair or escalation,
5. running machine quality gates, and
6. letting the human approve and freeze each layer before the next starts.

The output is a repository containing docs, diagrams, requirements, assumptions,
contracts, a backlog of ready stories, task cards for Sprint 0 (walking skeleton),
a prompt pack and a check script.

## 2. Users

One primary user: a lead architect working alone with a local model on Apple
Silicon. They are expert, keyboard-first, and want to see and edit every artifact.
They want a polished desktop tool rather than a terminal interface.

## 3. Scope

### In scope (v1)

- Desktop app (Tauri v2, React + TypeScript): one window per project, native menus,
  dialogs and notifications. No command-line interface.
- Intake wizard, project skeleton generation (Rust first-class; generic for others).
- Model client for OpenAI-compatible local servers (llama.cpp `llama-server`,
  Ollama `/v1`, `mlx_lm.server`), with streaming, schema-constrained output where the
  server supports it, validation, retries and full request logging.
- Interview → playback → draft → review → gate → approve loop for four layers.
- Review system (spec/15): every artifact is checked by deterministic gates and tools,
  then by evidence-bound review calls of the same local model in fresh, blind
  states; repairs are bounded and escalate to the human instead of looping.
- One automated code-loop experiment on Sprint 0 task cards (tests from the spec, red
  first, frozen, then implement → verify → repair) as the go/no-go input for v2.
- Built-in diagram engine: model emits a JSON diagram IR; qboot lays it out once
  (deterministic, no external tools) and draws it as Unicode text files for the model
  and git, and as interactive vector graphics in the app.
- Backlog board, story refinement, task cards, Sprint 0 plan.
- State machine with approval hashes and staleness propagation.
- Themes (dark default, light, high contrast, follow system), TensorBee branding,
  full keyboard and mouse/trackpad support.

### Out of scope (v1)

- Running sprints (test-write / implement / fix / review loops). v1 generates the
  prompts and layout so v2 can add them without changing v1 artifacts.
- Cloud model providers, multi-user collaboration, a hosted web UI.
- A command-line or headless mode, Windows builds, auto-update.

## 4. Glossary

| Term | Meaning |
| --- | --- |
| Layer | One of `vision`, `architecture`, `contracts`, `backlog`. Codes: VIS, ARC, CON, BLG |
| Round | One interview iteration for a layer: questions out, answers in |
| Coverage | Per-category status for a layer: `unknown`, `assumed`, `confirmed` |
| Requirement | A statement extracted from an answer, ID `R-<LAYER>-NNN` |
| Assumption | A default accepted or question skipped, ID `A-<LAYER>-NNN` or `A-INTAKE-<Ix>` |
| Open question | Unresolved item, ID `Q-<LAYER>-NNN`; shown in diagrams as `?Q-<LAYER>-NNN` |
| Playback | Diagrams the model produces to show its understanding back to the user |
| Gate | A machine check (G1–G12) that must pass before a transition |
| Approve | Human action that freezes a layer's artifacts by hashing them |
| Stale | A layer whose upstream approved artifacts changed after it was approved |
| Prompt pack | Role prompt files used to build each model call |
| Context assembler | Code that builds a model call from named file slots under a token budget |

## 5. Assumptions (recorded; change only with the user)

- Rust stable (edition 2021 or newer), macOS on Apple Silicon is the primary target;
  Linux must also build and pass tests.
- Desktop: macOS 13+ on Apple Silicon (WKWebView) is primary; Linux (WebKitGTK 4.1)
  must build and pass tests. Minimum window 960 × 600.
- Model reached over HTTP on localhost; no API keys required, but an optional bearer
  token is supported.
- The model is a Qwen-family model; qboot must not depend on a specific size or version
  and must handle reasoning blocks (`<think>…</think>`) in output.

## 6. Relationship to the earlier specification document

This spec pack supersedes the earlier "Qwen Project Bootstrapper — Specification" doc.
Changes from that doc:

- The model emits diagram **IR as JSON** and qboot renders it, instead of the model
  emitting DOT/PlantUML for external renderers. External tools are no longer required.
- Machine-owned state files are TOML (`requirements.toml`, `coverage.toml`, …) with
  generated read-only Markdown views; human-edited files remain Markdown with markers.
- The interface is a Tauri desktop app. (An intermediate revision specified a
  ratatui terminal UI plus a headless CLI; both were dropped on 2026-10-26 in favour of
  the desktop app.)
