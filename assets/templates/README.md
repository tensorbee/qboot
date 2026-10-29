# Templates

These files are the project skeletons qboot writes at init. qboot renders them
with plain `{{var}}` substitution, including inside path segments. There is no
logic, no conditionals and no loops.

qboot copies `common/` first, then one language folder (`rust/`, `typescript/`,
`python/` or `generic/`), keeping relative paths. A file from the language
folder replaces a `common/` file at the same relative path. This `README.md` is
for maintainers. It is not copied into a generated project.

A file named `gitignore` is written as `.gitignore`. `scripts/check.sh` is
written to `scripts/check.sh`.

## Variables

qboot validates every variable before rendering.

| Variable | Example | Meaning |
| --- | --- | --- |
| `{{name}}` | `doc-approvals` | Project slug: lowercase letters, digits and `-`. |
| `{{crate}}` | `doc_approvals` | `name` with each `-` replaced by `_`. Rust crate name and Python import name. |
| `{{purpose}}` | `Route documents through review.` | One-sentence purpose. |
| `{{build}}` | `cargo build --all-targets` | `[checks].build`. May be empty. |
| `{{test}}` | `cargo test --all` | `[checks].test`. May be empty. |
| `{{lint}}` | `cargo clippy --all-targets -- -D warnings` | `[checks].lint`. May be empty. |
| `{{fmt}}` | `cargo fmt --all --check` | `[checks].fmt`. May be empty. |

Check commands contain no single quotes. `common/scripts/check.sh` wraps each
command in single quotes.

## Layout

```
assets/templates/
  README.md                         this file
  common/                           copied for every language
    docs/diagrams/conventions.md    wireframe widget vocabulary
    lessons.md                      lessons read into later prompts
    scripts/check.sh                build, test, lint, fmt
    gitignore                       written as .gitignore
  rust/                             Cargo workspace, one lib crate, one bin crate
    CONVENTIONS.md
    Cargo.toml
    crates/{{name}}-core/           library crate {{crate}}_core
    crates/{{name}}/                binary, depends on {{name}}-core by path
  typescript/                       strict tsc and vitest
    CONVENTIONS.md
    package.json
    tsconfig.json
    src/index.ts
    src/index.test.ts
  python/                           src layout and pytest
    CONVENTIONS.md
    pyproject.toml
    src/{{crate}}/__init__.py
    tests/test_smoke.py
  generic/                          conventions and a project readme
    CONVENTIONS.md
    README.md
```

`scripts/check.sh` runs build, then test, then lint, then format. For each step
it prints `== <step> ==`, runs the command when it is non-empty, and otherwise
prints `(no <step> command configured)`. The script exits non-zero on the first
failing step.

The Rust skeleton has no third-party dependencies. Keep it clean under
`cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`.
