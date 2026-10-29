# Conventions

{{name}}: {{purpose}}

Follow these rules on every change.

## Changes

- Keep each change small enough to review.
- Do not present placeholder behaviour as finished work.
- `scripts/check.sh` must exit 0 before a task is finished. It runs build, test, lint and format from `[checks]` in `qboot.toml`.

## Tests

- One behaviour per test.
- The test name describes that behaviour.

## Tasks and commits

- No TODO without a TASK-NNN id. Write `TODO(TASK-NNN): imperative note`. The same rule applies to FIXME.
- Commit messages are one line: `TASK-NNN: imperative summary`.
