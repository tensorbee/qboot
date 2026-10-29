# 14 — Open decisions

Claude Code: do not resolve these yourself. Use the stated default and flag it in
the milestone report where it matters.

| ID | Decision | Default used until decided | Needed by |
| --- | --- | --- | --- |
| D1 | TensorBee logo files | supplied 2026-10-26 (`tensorbee-logo.svg`, `tensorbee-mark.svg`); the wordmark is live text in Helvetica Neue — an outlined version is preferred | M0 |
| D2 | Brand accent colour(s) | decided 2026-10-26: monochrome; `accent` = text colour, emphasis by inversion (spec/09 §2) | M0 |
| D3 | Pilot project for M5 onwards | none; mock fixtures only | M5 |
| D4 | Standard local server | decided 2026-10-26: **Ollama** is the default profile; llama.cpp stays supported; Doctor auto-detects the server (`server = "auto"`) | M1 |
| D5 | Same Qwen for the reviewer and test-auditor roles, or a different local model (`[model.roles]`) | same model, separate blind calls | M8 |
| D6 | Contracts as compiling code stubs (gate) vs warn-only check | warn-only | M9 |
| D7 | G5 strictness during pilots | `error` | M8 |
| D8 | Product name (`qboot` is a working name) and bundle identifier | qboot, `io.tensorbee.qboot` | M11 |
| D9 | Licence and whether qboot is open-sourced under the TensorBee GitHub org | proprietary, private | M11 |
| D10 | Front-end package manager | pnpm | M0 |
| D11 | macOS code signing and notarisation (Apple Developer account) | unsigned development builds | M11 |
| D12 | Windows support | not in v1 | M11 |
| D13 | Bundled fonts | Archivo variable (UI and expanded display voice) and JetBrains Mono (code and data), both SIL OFL | M0 |
| D14 | App icon artwork | generated from `tensorbee-mark.svg` on a neutral tile | M0 |
| D15 | Review loop attempt cap (`[review].max_attempts`) | 4 | M8 |
| D16 | Scratch workspace for Verify: git worktree vs file copy | git worktree; copy when not a repository | M4 |
| D17 | Run the code loop on Sprint 0 task cards in v1 (M11) or keep it manual | automated, one run per walking-skeleton task | M11 |
