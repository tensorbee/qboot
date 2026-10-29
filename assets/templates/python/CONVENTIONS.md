# Conventions

{{name}}: {{purpose}}

Follow these rules on every change.

## Layout

- Src layout: the importable package is `src/{{crate}}`. Tests live in `tests/`.
- The project name is `{{name}}`. `requires-python` stays `>=3.10`.
- Pytest is configured with `pythonpath = ["src"]`.

## Types, style and exceptions

- Type hints on every public function. Prefer `list[str]` and `X | None` (Python 3.10).
- Format with black and lint with ruff. Match the style they accept.
- Raise a specific `Exception` subclass, or a built-in such as `ValueError`, with a message that says what failed.
- Do not use a bare `except:`.

## Tests

- Pytest. One behaviour per test.
- The test name describes that behaviour, for example `test_project_name_returns_the_slug`.
- `pytest` must pass.

## Tasks and commits

- No TODO without a TASK-NNN id. Write `TODO(TASK-NNN): imperative note`. The same rule applies to FIXME.
- Commit messages are one line: `TASK-NNN: imperative summary`.
