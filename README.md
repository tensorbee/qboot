<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/qboot-logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="assets/readme/qboot-logo-light.svg">
    <img src="assets/readme/qboot-logo-light.svg" alt="q-boot by TensorBee" width="360">
  </picture>
</p>

# qboot

qboot is a TensorBee desktop application that bootstraps software projects so they
can be developed incrementally by a **local Qwen model**. It takes an empty folder to
a repository that is ready for Sprint 1: reviewed requirements, diagrams, contracts,
a backlog of ready stories and small, verifiable task cards.

Implementation is at M11, in progress. See [HANDOVER.md](HANDOVER.md) and the
[current milestone report](handover/M11-REPORT.md) for verified status and remaining
acceptance work. Builds are private, proprietary and unsigned for development.
To continue development with Claude on another machine, start with the
[portable transfer handover](handover/CLAUDE-TRANSFER.md).

## Purpose

Local models are capable but forgetful: they work best on small, well-specified tasks
with all the context they need in front of them. qboot builds that context up front
and keeps it honest.

- **Guided design in four layers.** A fixed intake questionnaire, then model-driven
  interviews for **Vision → Architecture → Contracts → Backlog**. Each layer is
  played back as diagrams and wireframes in which every element traces to a
  requirement or an open question.
- **Everything is reviewed.** Model output is JSON validated against a schema; qboot
  writes the files. Each artifact passes deterministic checks first, then blind,
  evidence-bound review calls, then bounded repair or escalation to you.
- **You approve each layer.** Machine quality gates report missing coverage, trace
  links or oversized tasks. Approval freezes a layer; later edits mark dependent
  work as stale.
- **Files are the source of truth.** All project state lives in plain files in your
  project. Edit them in your own editor; qboot reloads them automatically.
- **Stateless, inspectable model calls.** Every call is assembled from files, with no
  hidden conversation history. The **Calls** view shows exact prompts, outputs,
  reasoning and validation.
- **Sprint 0 experiment.** qboot plans a walking skeleton, writes tests from the spec,
  proves they fail, freezes them, then implements and reviews each task against real
  build and test results.

The output is a repository containing docs, diagrams, requirements, assumptions,
contracts, a backlog, Sprint 0 task cards, a prompt pack and a check script. The full
specification is in [`spec/`](spec/README.md).

## Installation

### Requirements

- macOS on Apple Silicon (primary) or Linux.
- A local **OpenAI-compatible model server** running a Qwen model, for example
  [Ollama](https://ollama.com) (`/v1`), llama.cpp `llama-server` or `mlx_lm.server`.
- To build from source: Rust, Node.js, pnpm and the native dependencies listed in the
  [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/). This machine
  uses Rust 1.99.0, Node 24.16.0 and pnpm 11.8.0.

### Run from source

```sh
git clone git@github.com:tensorbee/qboot.git
cd qboot
pnpm install --frozen-lockfile
pnpm tauri dev
```

To run only the interface in a browser, with deterministic mock IPC:

```sh
pnpm -C app dev
```

### Build packages

macOS (`.app` and `.dmg`, unsigned):

```sh
pnpm tauri build --bundles app,dmg --no-sign
```

If Finder automation prevents Tauri's DMG layout step from completing, use
`bash tools/package-macos.sh`. It builds the same unsigned `.app`, packages it with an
Applications shortcut using `hdiutil`, verifies the image and writes its SHA-256.

Linux (AppImage and `.deb`):

```sh
docker build -f tools/release-linux.Dockerfile -t qboot-linux:local .
```

The Linux builder uses Ubuntu 22.04 and writes packages to the image's `/output`
directory, with checksums and a native smoke-test log. It publishes nothing. Use
`--build-arg UBUNTU_VERSION=24.04` for a separate compatibility build. A container
smoke test does not replace interactive desktop acceptance.

### Set up a model

Start your model server, for example with Ollama:

```sh
ollama serve
ollama pull qwen3   # or any Qwen model you prefer
```

In qboot, open **Settings → Model**, set the base URL (Ollama defaults to
`http://127.0.0.1:11434/v1`) and model name, then run **Doctor** to check the
connection and the server's capabilities. Settings are stored in
`~/.config/qboot/config.toml` (user defaults) and `<project>/qboot.toml` (per
project); see [spec/11-config.md](spec/11-config.md) for every option, including a
second model for review roles.

## Usage

qboot has no command-line interface; everything happens in the desktop app.

1. **Create a project.** Choose **New Project**, select a folder and answer the intake
   questions. qboot generates the project skeleton and `qboot.toml`.
2. **Design the layers.** Work through **Vision**, **Architecture**, **Contracts** and
   **Backlog**. Answer the interview questions, analyse the answers and continue
   rounds until coverage is sufficient. Review the diagrams and documents, fix
   anything the gate report flags, then approve the layer. A failed deterministic
   check must be fixed before approval.
3. **Refine stories.** In **Backlog**, open a story to refine its questions,
   wireframes, tests and task cards.
4. **Run Sprint 0.** Once the backlog is approved, open **Sprint 0** and choose
   **Plan Sprint 0**. Inspect the reviewed plan and task previews, then choose
   **Approve plan**; the cards are created in `sprints/sprint-0/tasks/`. Choose
   **Continue Sprint 0 and verify** to run the approved work. If its inputs change,
   restore them or choose **Propose replacement plan**, which keeps existing code,
   frozen tests and task records and needs separate approval.
5. **Handle escalations.** If a review needs you, use its escalation card to edit the
   pending artifact, retry with a note, or discard it. Code and test audits cannot
   bypass verification with an override. Any call in **Calls** can be exported as a
   reproducible test scenario.

**Demo project.** The built-in demo is read-only. Use **File → Reveal in Finder**, copy
its folder to a permanent location and open the copy to experiment.

**Themes.** Use the **Theme** selector in the header (or on Welcome) to choose Dark,
Light, High contrast or System. **⌘⇧T / Ctrl⇧T** toggles dark and light.

## Development

```sh
cargo xtask ci          # full pipeline: fmt, clippy, tests, insta, TS lint/format/
                        # typecheck, vitest, Playwright visual + axe, bindings check
cargo xtask bindings    # regenerate TS bindings and UI fixtures from Rust
cargo xtask brand       # regenerate logo SVGs and app icons from assets/brand/
cargo run -p qboot-testkit --bin mock-model -- --fixtures <dir>   # fake model server
```

Focused checks:

```sh
cargo test -p qboot-core --test code_loop
pnpm -C app e2e sprint0.spec.ts calls.spec.ts
cargo bench -p qboot-diagram
```

For a manual check, open an editable project copy, change a requirement in your
editor, verify its approval is invalidated, inspect the gate report, and follow the
normal review steps to approve it again. In Sprint 0, inspect each task's red-first
result, frozen tests and review ledger; success requires real build and test
results, not just a model response.

### Repository layout

```
app/        React + TypeScript front end (Vite), vitest and Playwright tests
crates/
  qboot-app/      Tauri v2 shell: windows, menus, typed IPC
  qboot-core/     domain: config, store, formats, workflow, gates, review, context
  qboot-model/    OpenAI-compatible client, streaming, schema validation
  qboot-diagram/  diagram IR, layout, text and vector rendering
  qboot-testkit/  mock model server, fixtures, demo project
assets/     brand logos, default prompt pack, JSON schemas, project templates
spec/       the specification
xtask/      CI, brand, schema and bindings tasks
```
