# qboot specification — index

| File | Contents |
| --- | --- |
| 00-overview.md | Purpose, scope, glossary, assumptions |
| 01-architecture.md | Crates and front end, dependencies, runtime model, engine API, IPC, errors, security, logging |
| 02-model-client.md | How qboot talks to the local model: requests, streaming, validation, retries, context budget, probe |
| 03-workflow-and-state.md | Layer state machine, interview loop, IDs, commands, state.toml, staleness |
| 04-file-formats.md | Every file qboot reads or writes |
| 05-schemas/ | JSON schemas for every model output, plus README |
| 06-gates.md | Quality gates G1–G12 |
| 07-diagrams.md | Diagram IR, layouts, rendering |
| 08-prompts/ | Prompt pack (first drafts) and its file format |
| 09-ui-design.md | Desktop app visual design, layout, screens, components, interaction, motion |
| 10-app-shell.md | Windows, menus, project lifecycle, command → app action map, packaging |
| 11-config.md | Configuration, intake questions, templates |
| 12-milestones.md | M0–M11 with acceptance criteria and demos |
| 13-testing.md | Test strategy, mock model, snapshots, CI |
| 14-open-decisions.md | Decisions for the user, with defaults |
| 15-review-system.md | Review of every artifact: deterministic gates and tools, evidence-bound single-model critique, bounded repair, escalation |
