# qboot

qboot is a TensorBee desktop application for turning a project idea into reviewed
requirements, diagrams, contracts and small development tasks using a local model.
Project files remain the source of truth and can be edited in your own editor.

Implementation is at M11, in progress. See [HANDOVER.md](HANDOVER.md) and the
[current milestone report](handover/M11-REPORT.md) for verified status and remaining
acceptance work. Builds are private, proprietary and unsigned for development.

To continue development with Claude on another machine, start with the
[portable transfer handover](handover/CLAUDE-TRANSFER.md).

## Use the application

1. Choose **New Project**, select a folder and answer the intake questions. Configure
   your local OpenAI-compatible model endpoint in **Settings → Model** and run
   **Doctor** to check the connection and capabilities.
2. Work through **Vision**, **Architecture**, **Contracts** and **Backlog**. Answer
   the interview questions, analyse the answers and continue rounds until coverage
   is sufficient. Review the diagrams and documents before approving each layer.
3. In **Backlog**, open a story to refine its questions, wireframes, tests and task
   cards. Gate reports explain missing coverage, trace links or oversized tasks.
   A failed deterministic check must be fixed before approval.
4. Once the backlog is approved, open **Sprint 0** and choose **Plan Sprint 0**.
   Inspect the reviewed plan and task previews, then choose **Approve plan**.
   Approval creates the cards in `sprints/sprint-0/tasks/` and links them from the
   plan. Choose **Continue Sprint 0 and verify** to run the approved work.
   If its inputs change, restore them or choose **Propose replacement plan**.
   Replacement retains existing code, frozen tests and task records, archives the
   previous plan/history and reserves fresh task IDs. It needs separate approval.
   The default experiment writes tests, proves they fail against a stub, freezes
   them, then implements and reviews each task in dependency order.
5. If a review needs you, use its escalation card to edit the pending artifact,
   retry with a note, or discard it. Code and test audits cannot bypass verification
   with an override. **Calls** shows exact prompts, retry outputs, reasoning and
   validation; a call can be exported as a reproducible test scenario.

The built-in demo is read-only. Use **File → Reveal in Finder**, copy its folder
to a permanent location and open that copy to experiment with changes. Outside
edits reload automatically and can invalidate earlier approvals.

Use the **Theme** selector in the header to choose Dark, Light, High contrast or
System. The choice is saved; System follows the operating system's appearance.
The same selector is available on Welcome, and **⌘⇧T / Ctrl⇧T** toggles dark/light.

## Run from source

The workspace uses Rust, Node.js, pnpm and Tauri v2. Install the native dependencies
listed in the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).
On this development machine, Rust 1.99.0, Node 24.16.0 and pnpm 11.8.0 are used.

```sh
pnpm install --frozen-lockfile
pnpm tauri dev
```

To run the interface with deterministic mock IPC in a browser:

```sh
pnpm -C app dev
```

## Test changes

```sh
cargo xtask ci
```

This runs Rust formatting, strict Clippy, workspace tests and snapshots, generated
IPC/fixture checks, frontend lint, formatting, TypeScript, Vitest, WebKit visual and
accessibility tests, and schema consistency checks. Focused checks include:

```sh
cargo test -p qboot-core --test code_loop
pnpm -C app e2e sprint0.spec.ts calls.spec.ts
cargo bench -p qboot-diagram
```

For a manual check, open an editable project copy, change a requirement in your
editor, verify its approval is invalidated, inspect the gate report, and follow
the normal review steps to approve it again. In Sprint 0, inspect each task's
red-first result, frozen tests and review ledger; success requires real build and
test results, not just a model response.

## Build development packages

```sh
pnpm tauri build --bundles app,dmg --no-sign
docker build -f tools/release-linux.Dockerfile -t qboot-linux:local .
```

The Linux builder uses Ubuntu 22.04 and creates AppImage and Debian packages in
the image's `/output` directory, with checksums and a native smoke-test log. It
publishes nothing. Use `--build-arg UBUNTU_VERSION=24.04` for a separate compatibility
build. A container smoke test does not replace interactive desktop acceptance.

If Finder automation prevents Tauri's DMG layout step from completing, use
`bash tools/package-macos.sh`. It builds the same unsigned `.app`, packages it with
an Applications shortcut using `hdiutil`, verifies the image and writes its SHA-256.
