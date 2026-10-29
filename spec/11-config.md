# 11 — Configuration and templates

## 1. Files

| File | Scope | Owner |
| --- | --- | --- |
| `<project>/qboot.toml` | project | user + qboot (Settings and the init wizard edit it with `toml_edit` to preserve comments) |
| `~/.config/qboot/config.toml` | user defaults (model endpoint, UI prefs) | user + qboot (Settings) |
| `~/.config/qboot/theme.toml` | token overrides | user |
| `~/.config/qboot/keys.toml` | key binding overrides | user |
| `~/.config/qboot/ui.toml` | window size/position per project, pane widths, recent projects, open windows at quit | qboot |
| `~/.config/qboot/capabilities/<host>-<port>-<model>.toml` | doctor results when run outside a project; copied into `.qboot/capabilities.toml` at init | qboot |

`~/.config/qboot` is used on every platform (also macOS, so the files are easy to find
and version); `$XDG_CONFIG_HOME/qboot` when set.

Precedence: project `qboot.toml` > user `config.toml` > built-in defaults. Unknown
keys → warning with file:line (shown as a toast and in Settings, not an error).
Invalid values → error with file:line and the allowed values; Settings shows the
error inline and the app keeps the last valid value. The Settings sheet (spec/09
§5.4) is the in-app editor for these files and shows where each value comes from.

## 2. `qboot.toml`

```toml
schema_version = 1

[intake]                         # answers to I1–I16 (spec §3 below)
name = "doc-approvals"
purpose = "Route clinical documents through review and approval with an audit trail."
users = ["Author: writes and submits documents", "Reviewer: approves or rejects"]
project_type = "web-app"         # web-app|api-service|cli|desktop-app|library|data-pipeline|mixed
languages = ["rust", "typescript"]
runs_on = "aws"                  # local|single-server|aws|on-prem|mixed
data_stores = "postgres"
sensitive_data = "health"        # none|personal|health|financial
external_systems = ["SMTP relay", "Hospital SSO (SAML)"]
constraints = "Must run in a single AWS account; no data leaves eu-west-2."

[model]
server = "auto"                  # auto|ollama|llama-cpp|mlx|generic (D4: Doctor detects)
base_url = "http://127.0.0.1:11434/v1"
name = "qwen"
api_key_env = ""                 # name of env var holding a bearer token, optional
context_tokens = 32768
budget_ratio = 0.6
top_p = 0.9
timeout_s = 600
first_token_timeout_s = 120
max_retries = 2

[model.temperature]              # per role; missing roles use the prompt file value
interviewer = 0.5
spec-writer = 0.2

[model.extra_body]               # merged into every request body, e.g. chat template switches

[model.roles]                    # optional: a second local model for review roles (D5)
# reviewer = { base_url = "http://127.0.0.1:8081/v1", name = "qwen-coder" }
# test-auditor = { base_url = "http://127.0.0.1:8081/v1", name = "qwen-coder" }

[review]                         # spec/15 §9
max_attempts = 4
critic_temperature = 0.6
repair_temperature = 0.2
step_timeout_s = 300
red_first = true
lenses.documents = ["gaps", "contradiction", "ambiguity", "testability"]
lenses.diagrams = ["faithfulness"]
lenses.test_list = ["edge_cases"]
lenses.code = ["spec_conformance", "edge_cases"]

[interview]
batch_size = 6
max_rounds = 6

[planning]
max_task_lines = 300
sprint_tasks = 8
ready_priority = 2
implementer_prompt_tokens = 2000 # G10 reserve for the v2 implementer prompt
implementer_max_tokens = 8000    # G10 output reserve

[gates]
g5_mode = "error"                # error|warn

[checks]                         # I11; written into scripts/check.sh
build = "cargo build --all-targets"
test  = "cargo test --all"
lint  = "cargo clippy --all-targets -- -D warnings"
fmt   = "cargo fmt --all --check"
timeout_s = 600

[diagrams]
charset = "unicode"              # unicode|ascii
file_width = 78                  # G7 width for written .txt files

[ui]                             # usually in the user config.toml, not per project
theme = "tensorbee-dark"         # tensorbee-dark|tensorbee-light|high-contrast|system
font_scale = 1.0                 # 0.85–1.4
reduced_motion = "system"        # system|true|false
show_reasoning = false
editor = ""                      # "Open in editor" command, {path} {line}; empty = OS default app
notifications = true             # native notification when long work finishes in the background
```

## 3. Intake questionnaire (I1–I16)

| ID | Question | Input | Default | Required |
| --- | --- | --- | --- | --- |
| I1 | Project name | text, slug-validated | folder name | yes |
| I2 | One-sentence purpose | text ≤ 200 chars | — | yes |
| I3 | Who uses it (role: one line) | list ≥1 | — | yes |
| I4 | Project type | choice | — | yes |
| I5 | Languages and frameworks | multi-text | rust | yes |
| I6 | Where it runs | choice | local | no |
| I7 | Data stores | text | "none decided" | no |
| I8 | Sensitive or regulated data | choice | none | no |
| I9 | External systems | list | empty | no |
| I10 | Hard constraints | text | empty | no |
| I11 | Build/test/lint/fmt commands | 4 texts | per language template | no |
| I12 | Model endpoint + model name | 2 texts | from user config, else `http://127.0.0.1:11434/v1` and the first `qwen*` model the server lists | no |
| I13 | Context length served | number | probed if model reachable, else 32768 | no |
| I14 | Max task size (lines) | number 50–1000 | 300 | no |
| I15 | Sprint length (tasks) | number 3–30 | 8 | no |
| I16 | Questions per round | number 3–12 | 6 | no |

Every defaulted optional answer writes assumption `A-INTAKE-I<n>`.

## 4. Templates generated at `init`

Stored in `assets/templates/` (`common/` + one folder per language: `rust/`,
`typescript/`, `python/`, `generic/`). Rendered with simple `{{var}}` substitution
(no logic in templates).

| File | Content |
| --- | --- |
| `CONVENTIONS.md` | Language-specific: naming, module layout, error handling (Rust: `thiserror` in libs, no `unwrap` outside tests), testing style (one behaviour per test, test names describe behaviour), formatting tools, "no TODO without task ID", commit message format |
| `docs/diagrams/conventions.md` | Widget vocabulary (spec/07 §4.5), annotation rules, size limits |
| `scripts/check.sh` | `set -euo pipefail`; runs build, test, lint, fmt from `[checks]` in that order, printing `== step ==` headers; exits non-zero on first failure |
| `lessons.md` | Heading + one-line explanation of how it is used |
| `.gitignore` additions | `.qboot/log/`, `.qboot/lock`, `.qboot/review/work/` |
| Skeleton | Rust: cargo workspace with one lib crate and one bin crate that compiles and has one passing test; TypeScript: package.json with tsc + vitest; Python: pyproject with pytest; generic: README only and `check.sh` echoing configured commands |

`init` also runs `git init` if the folder is not a repository (the wizard asks first)
and makes one commit "qboot init" when git exists.
