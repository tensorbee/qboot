//! The intake questionnaire I1–I16 (spec/11 §3): what the init wizard asks,
//! how answers are validated and which defaults apply.

use serde::{Deserialize, Serialize};

use crate::formats::stores::{Assumption, Extra};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IntakeOption {
    pub value: String,
    pub label: String,
}

/// How a question is answered (spec/09 §5.5 input types).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum IntakeInput {
    Text {
        max: u32,
        slug: bool,
    },
    /// Rows added and removed; at least `min`.
    List {
        min: u32,
        placeholder: String,
    },
    Choice {
        options: Vec<IntakeOption>,
    },
    /// Tokens (languages and frameworks).
    MultiText {
        suggestions: Vec<String>,
    },
    Number {
        min: u32,
        max: u32,
    },
    /// I11: build, test, lint, fmt.
    Commands,
    /// I12: base URL and model name.
    Endpoint,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IntakeQuestion {
    /// `I1` … `I16`.
    pub id: String,
    pub label: String,
    pub question: String,
    /// What the answer drives, shown under the input.
    pub drives: String,
    pub input: IntakeInput,
    pub required: bool,
}

fn opts(pairs: &[(&str, &str)]) -> Vec<IntakeOption> {
    pairs
        .iter()
        .map(|(v, l)| IntakeOption {
            value: (*v).into(),
            label: (*l).into(),
        })
        .collect()
}

pub const PROJECT_TYPES: &[(&str, &str)] = &[
    ("web-app", "Web app"),
    ("api-service", "API service"),
    ("cli", "CLI"),
    ("desktop-app", "Desktop app"),
    ("library", "Library"),
    ("data-pipeline", "Data pipeline"),
    ("mixed", "Mixed"),
];
pub const RUNS_ON: &[(&str, &str)] = &[
    ("local", "Local machine"),
    ("single-server", "Single server"),
    ("aws", "AWS"),
    ("on-prem", "On-prem"),
    ("mixed", "Mixed"),
];
pub const SENSITIVE: &[(&str, &str)] = &[
    ("none", "None"),
    ("personal", "Personal data"),
    ("health", "Health data"),
    ("financial", "Financial data"),
];

/// The questionnaire in order (spec/11 §3).
pub fn questions() -> Vec<IntakeQuestion> {
    let q = |id: &str,
             label: &str,
             question: &str,
             drives: &str,
             input: IntakeInput,
             required: bool| {
        IntakeQuestion {
            id: id.into(),
            label: label.into(),
            question: question.into(),
            drives: drives.into(),
            input,
            required,
        }
    };
    vec![
        q(
            "I1",
            "Name",
            "What is the project called?",
            "Folder-safe slug used for crates, packages and the window title.",
            IntakeInput::Text {
                max: 64,
                slug: true,
            },
            true,
        ),
        q(
            "I2",
            "Purpose",
            "What does it do, in one sentence?",
            "The first line of every model prompt and the vision's purpose.",
            IntakeInput::Text {
                max: 200,
                slug: false,
            },
            true,
        ),
        q(
            "I3",
            "Users",
            "Who uses it? One role per line, with what they do.",
            "Actors in the vision and roles in stories.",
            IntakeInput::List {
                min: 1,
                placeholder: "Reviewer: approves or rejects documents".into(),
            },
            true,
        ),
        q(
            "I4",
            "Project type",
            "What kind of project is it?",
            "Templates, and whether screens get wireframes.",
            IntakeInput::Choice {
                options: opts(PROJECT_TYPES),
            },
            true,
        ),
        q(
            "I5",
            "Languages",
            "Which languages and frameworks?",
            "The skeleton, CONVENTIONS.md and the check commands.",
            IntakeInput::MultiText {
                suggestions: vec![
                    "rust".into(),
                    "typescript".into(),
                    "python".into(),
                    "react".into(),
                    "axum".into(),
                    "fastapi".into(),
                ],
            },
            true,
        ),
        q(
            "I6",
            "Runs on",
            "Where does it run?",
            "Deployment questions in the architecture interview.",
            IntakeInput::Choice {
                options: opts(RUNS_ON),
            },
            false,
        ),
        q(
            "I7",
            "Data stores",
            "Which data stores, if decided?",
            "Data store questions in the architecture interview.",
            IntakeInput::Text {
                max: 200,
                slug: false,
            },
            false,
        ),
        q(
            "I8",
            "Sensitive data",
            "Does it handle sensitive or regulated data?",
            "Adds security, privacy and audit to every interview.",
            IntakeInput::Choice {
                options: opts(SENSITIVE),
            },
            false,
        ),
        q(
            "I9",
            "External systems",
            "Which external systems does it talk to? One per line.",
            "The context diagram and integration contracts.",
            IntakeInput::List {
                min: 0,
                placeholder: "Hospital SSO (SAML)".into(),
            },
            false,
        ),
        q(
            "I10",
            "Constraints",
            "Any hard constraints?",
            "Constraints in the vision; checked in every layer.",
            IntakeInput::Text {
                max: 400,
                slug: false,
            },
            false,
        ),
        q(
            "I11",
            "Check commands",
            "How are build, test, lint and format run?",
            "scripts/check.sh and gate G12.",
            IntakeInput::Commands,
            false,
        ),
        q(
            "I12",
            "Model",
            "Which local model server and model?",
            "Every model call ([model] in qboot.toml).",
            IntakeInput::Endpoint,
            false,
        ),
        q(
            "I13",
            "Context length",
            "How many tokens of context does the server serve?",
            "The prompt budget of every call.",
            IntakeInput::Number {
                min: 2048,
                max: 1_048_576,
            },
            false,
        ),
        q(
            "I14",
            "Task size",
            "Largest task, in changed lines?",
            "How the backlog is split into task cards.",
            IntakeInput::Number { min: 50, max: 1000 },
            false,
        ),
        q(
            "I15",
            "Sprint length",
            "How many tasks per sprint?",
            "Sprint planning.",
            IntakeInput::Number { min: 3, max: 30 },
            false,
        ),
        q(
            "I16",
            "Questions per round",
            "How many questions per interview round?",
            "The size of each interview round.",
            IntakeInput::Number { min: 3, max: 12 },
            false,
        ),
    ]
}

/// `[checks]` commands (I11).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Checks {
    pub build: String,
    pub test: String,
    pub lint: String,
    pub fmt: String,
}

/// What the user typed. `None` (or empty) means "use the default".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IntakeAnswers {
    pub name: Option<String>,
    pub purpose: Option<String>,
    pub users: Vec<String>,
    pub project_type: Option<String>,
    pub languages: Vec<String>,
    pub runs_on: Option<String>,
    pub data_stores: Option<String>,
    pub sensitive_data: Option<String>,
    pub external_systems: Option<Vec<String>>,
    pub constraints: Option<String>,
    pub checks: Option<Checks>,
    pub base_url: Option<String>,
    pub model: Option<String>,
    pub context_tokens: Option<u32>,
    pub max_task_lines: Option<u32>,
    pub sprint_tasks: Option<u32>,
    pub batch_size: Option<u32>,
}

/// Defaults the wizard shows as placeholders (computed by the app: folder
/// name, user config, the model server).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IntakeDefaults {
    pub name: String,
    pub languages: Vec<String>,
    pub runs_on: String,
    pub data_stores: String,
    pub sensitive_data: String,
    pub base_url: String,
    pub model: String,
    pub context_tokens: u32,
    pub max_task_lines: u32,
    pub sprint_tasks: u32,
    pub batch_size: u32,
    /// Per language template, keyed by the template folder name.
    pub checks: Vec<(String, Checks)>,
}

/// One problem with an answer, keyed by question ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IntakeError {
    pub id: String,
    pub message: String,
}

/// Answers with every default applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Intake {
    pub name: String,
    pub purpose: String,
    pub users: Vec<String>,
    pub project_type: String,
    pub languages: Vec<String>,
    pub runs_on: String,
    pub data_stores: String,
    pub sensitive_data: String,
    pub external_systems: Vec<String>,
    pub constraints: String,
    pub checks: Checks,
    pub base_url: String,
    pub model: String,
    pub context_tokens: u32,
    pub max_task_lines: u32,
    pub sprint_tasks: u32,
    pub batch_size: u32,
    /// Template folder chosen from the languages.
    pub template: String,
    /// Optional questions answered by default (I6–I16), for `A-INTAKE-I<n>`.
    pub defaulted: Vec<String>,
}

/// `Doc Approvals!` → `doc-approvals`.
pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.trim().chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

pub fn is_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !s.ends_with('-')
        && !s.contains("--")
}

/// The template folder for the languages (spec/11 §4).
pub fn template_for(languages: &[String]) -> &'static str {
    for l in languages {
        match l.trim().to_lowercase().as_str() {
            "rust" => return "rust",
            "typescript" | "ts" | "javascript" | "node" | "react" => return "typescript",
            "python" | "py" => return "python",
            _ => {}
        }
    }
    "generic"
}

/// Default `[checks]` per template (I11).
pub fn default_checks(template: &str) -> Checks {
    let c = |b: &str, t: &str, l: &str, f: &str| Checks {
        build: b.into(),
        test: t.into(),
        lint: l.into(),
        fmt: f.into(),
    };
    match template {
        "rust" => c(
            "cargo build --all-targets",
            "cargo test --all",
            "cargo clippy --all-targets -- -D warnings",
            "cargo fmt --all --check",
        ),
        "typescript" => c(
            "npm install --no-audit --no-fund && npx tsc --noEmit",
            "npx vitest run",
            "",
            "",
        ),
        "python" => c(
            "python3 -m compileall -q src",
            "python3 -m pytest -q",
            "",
            "",
        ),
        _ => c("", "", "", ""),
    }
}

impl IntakeDefaults {
    /// Built-in defaults (spec/11 §3) for a folder.
    pub fn for_folder(folder_name: &str) -> IntakeDefaults {
        IntakeDefaults {
            name: slugify(folder_name),
            languages: vec!["rust".into()],
            runs_on: "local".into(),
            data_stores: "none decided".into(),
            sensitive_data: "none".into(),
            base_url: "http://127.0.0.1:11434/v1".into(),
            model: "qwen".into(),
            context_tokens: 32_768,
            max_task_lines: 300,
            sprint_tasks: 8,
            batch_size: 6,
            checks: ["rust", "typescript", "python", "generic"]
                .iter()
                .map(|t| ((*t).to_string(), default_checks(t)))
                .collect(),
        }
    }
}

fn nonempty(s: &Option<String>) -> Option<String> {
    s.as_ref()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn in_choices(v: &str, choices: &[(&str, &str)]) -> bool {
    choices.iter().any(|(c, _)| *c == v)
}

/// Validate and apply defaults. Every problem is returned, keyed by question.
pub fn resolve(a: &IntakeAnswers, d: &IntakeDefaults) -> Result<Intake, Vec<IntakeError>> {
    let mut errors = Vec::new();
    let mut err = |id: &str, m: String| {
        errors.push(IntakeError {
            id: id.into(),
            message: m,
        });
    };
    let mut defaulted = Vec::new();

    let name = nonempty(&a.name).unwrap_or_else(|| d.name.clone());
    if !is_slug(&name) {
        err(
            "I1",
            format!(
                "\"{name}\" is not valid: use lowercase letters, digits and single hyphens, starting with a letter (e.g. {})",
                slugify(&name).trim_start_matches(|c: char| c.is_ascii_digit() || c == '-')
            ),
        );
    }
    let purpose = nonempty(&a.purpose).unwrap_or_default();
    if purpose.is_empty() {
        err("I2", "A one-sentence purpose is required.".into());
    } else if purpose.chars().count() > 200 {
        err(
            "I2",
            format!("{} characters; keep it to 200.", purpose.chars().count()),
        );
    }
    let users: Vec<String> = a
        .users
        .iter()
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
        .collect();
    if users.is_empty() {
        err("I3", "Name at least one role.".into());
    }
    let project_type = nonempty(&a.project_type).unwrap_or_default();
    if !in_choices(&project_type, PROJECT_TYPES) {
        err("I4", "Choose a project type.".into());
    }
    let mut languages: Vec<String> = a
        .languages
        .iter()
        .map(|l| l.trim().to_lowercase())
        .filter(|l| !l.is_empty())
        .collect();
    if languages.is_empty() {
        languages = d.languages.clone();
    }
    let mut opt = |id: &str, given: Option<String>, default: &str| {
        given.unwrap_or_else(|| {
            defaulted.push(id.to_string());
            default.to_string()
        })
    };
    let runs_on = opt("I6", nonempty(&a.runs_on), &d.runs_on);
    let data_stores = opt("I7", nonempty(&a.data_stores), &d.data_stores);
    let sensitive_data = opt("I8", nonempty(&a.sensitive_data), &d.sensitive_data);
    let constraints_given = nonempty(&a.constraints);
    let external_given = a.external_systems.as_ref().map(|v| {
        v.iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
    });
    let base_url = opt("I12", nonempty(&a.base_url), &d.base_url);
    let model_given = nonempty(&a.model);
    let model = model_given.clone().unwrap_or_else(|| d.model.clone());
    let template = template_for(&languages).to_string();

    let external_systems = match external_given {
        Some(v) => v,
        None => {
            defaulted.push("I9".into());
            Vec::new()
        }
    };
    let constraints = match constraints_given {
        Some(c) => c,
        None => {
            defaulted.push("I10".into());
            String::new()
        }
    };
    let checks = match &a.checks {
        Some(c) => Checks {
            build: c.build.trim().to_string(),
            test: c.test.trim().to_string(),
            lint: c.lint.trim().to_string(),
            fmt: c.fmt.trim().to_string(),
        },
        None => {
            defaulted.push("I11".into());
            d.checks
                .iter()
                .find(|(t, _)| *t == template)
                .map(|(_, c)| c.clone())
                .unwrap_or_else(|| default_checks(&template))
        }
    };
    let mut num = |id: &str, given: Option<u32>, default: u32, min: u32, max: u32| -> u32 {
        match given {
            Some(v) if (min..=max).contains(&v) => v,
            Some(v) => {
                errors.push(IntakeError {
                    id: id.into(),
                    message: format!(
                        "{v} is not valid: expected a whole number from {min} to {max}"
                    ),
                });
                default
            }
            None => {
                defaulted.push(id.to_string());
                default
            }
        }
    };
    let context_tokens = num("I13", a.context_tokens, d.context_tokens, 2048, 1_048_576);
    let max_task_lines = num("I14", a.max_task_lines, d.max_task_lines, 50, 1000);
    let sprint_tasks = num("I15", a.sprint_tasks, d.sprint_tasks, 3, 30);
    let batch_size = num("I16", a.batch_size, d.batch_size, 3, 12);
    // I12 is defaulted only when both parts were.
    if model_given.is_some() {
        defaulted.retain(|id| id != "I12");
    }

    if !in_choices(&runs_on, RUNS_ON) {
        errors.push(IntakeError {
            id: "I6".into(),
            message: "Choose where it runs.".into(),
        });
    }
    if !in_choices(&sensitive_data, SENSITIVE) {
        errors.push(IntakeError {
            id: "I8".into(),
            message: "Choose a sensitivity.".into(),
        });
    }
    if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
        errors.push(IntakeError {
            id: "I12".into(),
            message: format!(
                "\"{base_url}\" is not valid: expected a URL such as http://127.0.0.1:11434/v1"
            ),
        });
    }
    // check.sh quotes commands in single quotes (assets/templates).
    for (step, cmd) in [
        ("build", &checks.build),
        ("test", &checks.test),
        ("lint", &checks.lint),
        ("fmt", &checks.fmt),
    ] {
        if cmd.contains('\'') {
            errors.push(IntakeError {
                id: "I11".into(),
                message: format!(
                    "The {step} command cannot contain single quotes; use double quotes."
                ),
            });
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    defaulted.sort_by_key(|id| id[1..].parse::<u32>().unwrap_or(0));
    defaulted.dedup();
    Ok(Intake {
        name,
        purpose,
        users,
        project_type,
        languages,
        runs_on,
        data_stores,
        sensitive_data,
        external_systems,
        constraints,
        checks,
        base_url,
        model,
        context_tokens,
        max_task_lines,
        sprint_tasks,
        batch_size,
        template,
        defaulted,
    })
}

impl Intake {
    /// `A-INTAKE-I<n>` for every defaulted optional answer (spec/11 §3).
    pub fn assumptions(&self) -> Vec<Assumption> {
        self.defaulted
            .iter()
            .map(|id| {
                let text = match id.as_str() {
                    "I6" => format!("It runs on: {}.", self.runs_on),
                    "I7" => format!("Data stores: {}.", self.data_stores),
                    "I8" => format!("Sensitive data: {}.", self.sensitive_data),
                    "I9" => "It talks to no external systems.".to_string(),
                    "I10" => "There are no hard constraints.".to_string(),
                    "I11" => format!(
                        "Checks use the {} template commands: build `{}`, test `{}`, lint `{}`, fmt `{}`.",
                        self.template, self.checks.build, self.checks.test, self.checks.lint, self.checks.fmt
                    ),
                    "I12" => format!("The model is {} at {}.", self.model, self.base_url),
                    "I13" => format!("The server serves {} tokens of context.", self.context_tokens),
                    "I14" => format!("Tasks change at most {} lines.", self.max_task_lines),
                    "I15" => format!("A sprint has {} tasks.", self.sprint_tasks),
                    "I16" => format!("Interview rounds ask {} questions.", self.batch_size),
                    other => format!("{other} uses its default."),
                };
                Assumption {
                    id: format!("A-INTAKE-{id}"),
                    layer: "vision".into(),
                    story: String::new(),
                    text,
                    source: format!("intake:{id}"),
                    kind: "intake-default".into(),
                    status: "active".into(),
                    extra: Extra::new(),
                }
            })
            .collect()
    }

    /// The `[intake]` table of `qboot.toml` (I1–I10).
    pub fn table(&self) -> toml::Table {
        let mut t = toml::Table::new();
        let list = |v: &[String]| toml::Value::Array(v.iter().map(|s| s.clone().into()).collect());
        t.insert("name".into(), self.name.clone().into());
        t.insert("purpose".into(), self.purpose.clone().into());
        t.insert("users".into(), list(&self.users));
        t.insert("project_type".into(), self.project_type.clone().into());
        t.insert("languages".into(), list(&self.languages));
        t.insert("runs_on".into(), self.runs_on.clone().into());
        t.insert("data_stores".into(), self.data_stores.clone().into());
        t.insert("sensitive_data".into(), self.sensitive_data.clone().into());
        t.insert("external_systems".into(), list(&self.external_systems));
        t.insert("constraints".into(), self.constraints.clone().into());
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn minimal() -> IntakeAnswers {
        IntakeAnswers {
            purpose: Some("Route documents through review.".into()),
            users: vec!["Author: submits".into()],
            project_type: Some("web-app".into()),
            ..IntakeAnswers::default()
        }
    }

    #[test]
    fn sixteen_questions_in_order() {
        let ids: Vec<String> = questions().into_iter().map(|q| q.id).collect();
        assert_eq!(ids, (1..=16).map(|n| format!("I{n}")).collect::<Vec<_>>());
        assert_eq!(questions().iter().filter(|q| q.required).count(), 5);
    }

    /// spec/12 M4: every defaulted optional answer becomes `A-INTAKE-I<n>`.
    #[test]
    fn every_defaulted_optional_answer_is_an_assumption() {
        let d = IntakeDefaults::for_folder("Doc Approvals");
        let intake = resolve(&minimal(), &d).expect("valid");
        assert_eq!(intake.name, "doc-approvals");
        assert_eq!(intake.template, "rust");
        let ids: Vec<String> = intake.assumptions().into_iter().map(|a| a.id).collect();
        assert_eq!(
            ids,
            (6..=16)
                .map(|n| format!("A-INTAKE-I{n}"))
                .collect::<Vec<_>>()
        );
        assert!(
            intake
                .assumptions()
                .iter()
                .all(|a| a.kind == "intake-default" && a.source.starts_with("intake:I"))
        );
        // Answered optional questions are not assumptions.
        let answered = IntakeAnswers {
            runs_on: Some("aws".into()),
            external_systems: Some(vec![]),
            batch_size: Some(8),
            model: Some("qwen3.8:27b".into()),
            ..minimal()
        };
        let ids: Vec<String> = resolve(&answered, &d).expect("valid").defaulted;
        assert!(!ids.contains(&"I6".to_string()));
        assert!(
            !ids.contains(&"I9".to_string()),
            "an explicitly empty list is an answer"
        );
        assert!(!ids.contains(&"I12".to_string()));
        assert!(!ids.contains(&"I16".to_string()));
    }

    #[test]
    fn validation_reports_every_problem_by_question() {
        let bad = IntakeAnswers {
            name: Some("My App".into()),
            purpose: Some("x".repeat(201)),
            users: vec![" ".into()],
            project_type: Some("game".into()),
            sprint_tasks: Some(99),
            checks: Some(Checks {
                build: "echo 'hi'".into(),
                ..Checks::default()
            }),
            ..IntakeAnswers::default()
        };
        let errs = resolve(&bad, &IntakeDefaults::for_folder("x")).expect_err("invalid");
        let ids: Vec<&str> = errs.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["I1", "I2", "I3", "I4", "I15", "I11"]);
        assert!(errs[0].message.contains("my-app"), "{}", errs[0].message);
    }

    #[test]
    fn languages_pick_templates_and_checks() {
        assert_eq!(template_for(&["TypeScript".into()]), "typescript");
        assert_eq!(template_for(&["react".into(), "rust".into()]), "typescript");
        assert_eq!(template_for(&["go".into()]), "generic");
        let py = resolve(
            &IntakeAnswers {
                languages: vec!["python".into()],
                ..minimal()
            },
            &IntakeDefaults::for_folder("p"),
        )
        .expect("valid");
        assert_eq!(py.checks.test, "python3 -m pytest -q");
        assert_eq!(slugify("  Doc  Approvals!! v2 "), "doc-approvals-v2");
    }
}
