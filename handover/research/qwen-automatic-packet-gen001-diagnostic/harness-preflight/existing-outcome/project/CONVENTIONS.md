# Conventions

packet-gen001: The app tracks which pilot users have finished an onboarding checklist.

Follow these rules on every change.

## Naming

- Crates, modules, functions, methods and variables use snake_case.
- Types, traits and enums use PascalCase.
- Constants use SCREAMING_SNAKE_CASE.
- The library package is `packet-gen001-core` and its crate name is `packet_gen001_core`. The binary package is `packet-gen001` (crate `packet_gen001`).

## Module layout

- Cargo workspace, resolver 3, members `crates/*`. Edition 2024 is set on `[workspace.package]`.
- Domain code lives in `crates/packet-gen001-core`. `lib.rs` declares modules. One module per file.
- `crates/packet-gen001` is a thin binary: call the library, then print or exit. Do not put domain logic in `main.rs`.

## Errors

- Libraries return typed errors with `thiserror`. Do not depend on `anyhow` from a library.
- `anyhow` is allowed only in binaries, for the top-level `Result`.
- No `unwrap` or `expect` outside tests. If a call cannot fail, add a comment that says why.

## Tests

- One behaviour per test.
- The test name describes that behaviour, for example `submit_rejects_an_empty_title`.
- Put unit tests in a `tests` module next to the code.
- `cargo test --all` must pass.

## Format and lint

- rustfmt: `cargo fmt --all --check` must pass.
- clippy: `cargo clippy --all-targets -- -D warnings` must pass.

## Tasks and commits

- No TODO without a TASK-NNN id. Write `TODO(TASK-NNN): imperative note`. The same rule applies to FIXME.
- Commit messages are one line: `TASK-NNN: imperative summary`.
