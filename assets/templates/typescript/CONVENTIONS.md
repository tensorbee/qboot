# Conventions

{{name}}: {{purpose}}

Follow these rules on every change.

## Language

- TypeScript strict mode stays on (`"strict": true` in `tsconfig.json`). Do not weaken it.
- Target ES2022. `"moduleResolution"` stays `"bundler"`. Source lives under `src/`.
- The package is an ES module (`"type": "module"`).
- Named exports only. Do not use `export default`.

## Errors

- Return a result value (`{ ok: true, value }` or `{ ok: false, error }`), or throw a subclass of `Error` with a stable string `code`.
- Do not throw a bare string.

## Tests

- Vitest. One behaviour per test, in a `*.test.ts` file next to the code.
- The test name describes that behaviour, for example `projectName returns the project slug`.
- `tsc --noEmit` and `vitest run` must pass.

## Format and lint

- Format with prettier. Lint with eslint. Both must pass.

## Tasks and commits

- No TODO without a TASK-NNN id. Write `TODO(TASK-NNN): imperative note`. The same rule applies to FIXME.
- Commit messages are one line: `TASK-NNN: imperative summary`.
