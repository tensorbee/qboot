//! Configuration (spec/11 §1–2): built-in defaults < user `~/.config/qboot/config.toml`
//! < project `qboot.toml`. Unknown keys are warnings with file:line; invalid values
//! are errors with file:line and the allowed values, and the previous layer's value
//! stays in effect. Edits go through `toml_edit`, preserving comments and keys qboot
//! does not know.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use qboot_model::{ModelConfig, ServerProfile};
use serde::{Deserialize, Serialize};

// ── setting descriptors ──────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Section {
    Model,
    Appearance,
    Editor,
}

/// How a setting is edited and validated.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Kind {
    Text {
        placeholder: String,
    },
    Url,
    /// Environment variable name, or empty.
    EnvVar,
    Integer {
        min: i32,
        max: i32,
    },
    Float {
        min: f64,
        max: f64,
        step: f64,
    },
    Choice {
        options: Vec<ChoiceOption>,
    },
    Bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChoiceOption {
    pub value: String,
    pub label: String,
}

/// A value as stored in TOML and shown in Settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SettingValue {
    Bool(bool),
    Number(f64),
    Text(String),
}

impl SettingValue {
    fn from_item(item: &toml_edit::Item) -> Option<SettingValue> {
        let v = item.as_value()?;
        if let Some(b) = v.as_bool() {
            Some(SettingValue::Bool(b))
        } else if let Some(i) = v.as_integer() {
            Some(SettingValue::Number(i as f64))
        } else if let Some(f) = v.as_float() {
            Some(SettingValue::Number(f))
        } else {
            v.as_str().map(|s| SettingValue::Text(s.to_string()))
        }
    }

    fn describe(&self) -> String {
        match self {
            SettingValue::Bool(b) => b.to_string(),
            SettingValue::Number(n) => trim_number(*n),
            SettingValue::Text(s) => format!("\"{s}\""),
        }
    }
}

fn trim_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

#[derive(Debug, Clone)]
pub struct Descriptor {
    /// Dotted TOML key, e.g. `model.base_url`.
    pub key: &'static str,
    pub section: Section,
    pub label: &'static str,
    pub help: &'static str,
    pub kind: fn() -> Kind,
}

fn choices(pairs: &[(&str, &str)]) -> Kind {
    Kind::Choice {
        options: pairs
            .iter()
            .map(|(v, l)| ChoiceOption {
                value: v.to_string(),
                label: l.to_string(),
            })
            .collect(),
    }
}

/// Settings editable in the Settings sheet (spec/09 §5.4; M2 sections).
pub const DESCRIPTORS: &[Descriptor] = &[
    Descriptor {
        key: "model.server",
        section: Section::Model,
        label: "Server",
        help: "Which local server qboot talks to. Doctor detects it automatically.",
        kind: || {
            let options: Vec<(&str, &str)> = ServerProfile::ALL
                .iter()
                .map(|p| (p.as_str(), p.label()))
                .collect();
            choices(&options)
        },
    },
    Descriptor {
        key: "model.base_url",
        section: Section::Model,
        label: "Address",
        help: "OpenAI-compatible base URL, ending in /v1.",
        kind: || Kind::Url,
    },
    Descriptor {
        key: "model.name",
        section: Section::Model,
        label: "Model",
        help: "The model name the server lists, e.g. qwen3.8:27b.",
        kind: || Kind::Text {
            placeholder: "qwen".into(),
        },
    },
    Descriptor {
        key: "model.context_tokens",
        section: Section::Model,
        label: "Context",
        help: "Tokens the server serves for this model. Doctor checks it.",
        kind: || Kind::Integer {
            min: 2048,
            max: 1_048_576,
        },
    },
    Descriptor {
        key: "model.budget_ratio",
        section: Section::Model,
        label: "Prompt budget",
        help: "Share of the context a prompt may use; the rest is left for the answer.",
        kind: || Kind::Float {
            min: 0.2,
            max: 0.9,
            step: 0.05,
        },
    },
    Descriptor {
        key: "model.api_key_env",
        section: Section::Model,
        label: "API key variable",
        help: "Name of an environment variable holding a bearer token. Usually empty for local servers.",
        kind: || Kind::EnvVar,
    },
    Descriptor {
        key: "model.first_token_timeout_s",
        section: Section::Model,
        label: "First-token timeout (s)",
        help: "How long to wait for a model that is still loading.",
        kind: || Kind::Integer { min: 5, max: 3600 },
    },
    Descriptor {
        key: "model.timeout_s",
        section: Section::Model,
        label: "Call timeout (s)",
        help: "Longest a single model call may take.",
        kind: || Kind::Integer { min: 10, max: 7200 },
    },
    Descriptor {
        key: "model.max_retries",
        section: Section::Model,
        label: "Retries",
        help: "Corrective retries when the output is invalid.",
        kind: || Kind::Integer { min: 0, max: 5 },
    },
    Descriptor {
        key: "ui.theme",
        section: Section::Appearance,
        label: "Theme",
        help: "System follows the macOS appearance.",
        kind: || {
            choices(&[
                ("tensorbee-dark", "Dark"),
                ("tensorbee-light", "Light"),
                ("high-contrast", "High contrast"),
                ("system", "System"),
            ])
        },
    },
    Descriptor {
        key: "ui.font_scale",
        section: Section::Appearance,
        label: "Text size",
        help: "Scales all text and spacing.",
        kind: || Kind::Float {
            min: 0.85,
            max: 1.4,
            step: 0.05,
        },
    },
    Descriptor {
        key: "ui.reduced_motion",
        section: Section::Appearance,
        label: "Reduce motion",
        help: "System follows the macOS accessibility setting.",
        kind: || choices(&[("system", "System"), ("true", "On"), ("false", "Off")]),
    },
    Descriptor {
        key: "ui.show_reasoning",
        section: Section::Appearance,
        label: "Show reasoning",
        help: "Expand the model's reasoning while a call runs.",
        kind: || Kind::Bool,
    },
    Descriptor {
        key: "ui.editor",
        section: Section::Editor,
        label: "Open in editor",
        help: "Command with {path} and {line}, e.g. code -g {path}:{line}. Empty opens the file's default app.",
        kind: || Kind::Text {
            placeholder: "code -g {path}:{line}".into(),
        },
    },
];

pub fn descriptor(key: &str) -> Option<&'static Descriptor> {
    DESCRIPTORS.iter().find(|d| d.key == key)
}

/// Every key spec/11 §2 defines, so later sections are not reported unknown.
/// `*` = any key (maps such as per-role temperatures).
const KNOWN: &[(&str, &[&str])] = &[
    ("", &["schema_version"]),
    (
        "intake",
        &[
            "name",
            "purpose",
            "users",
            "project_type",
            "languages",
            "runs_on",
            "data_stores",
            "sensitive_data",
            "external_systems",
            "constraints",
        ],
    ),
    (
        "model",
        &[
            "server",
            "base_url",
            "name",
            "api_key_env",
            "context_tokens",
            "budget_ratio",
            "top_p",
            "timeout_s",
            "first_token_timeout_s",
            "max_retries",
            "temperature",
            "extra_body",
            "roles",
        ],
    ),
    ("model.temperature", &["*"]),
    ("model.extra_body", &["*"]),
    ("model.roles", &["*"]),
    (
        "interview",
        &["batch_size", "max_rounds", "vision_decision_packets"],
    ),
    (
        "planning",
        &[
            "max_task_lines",
            "sprint_tasks",
            "ready_priority",
            "implementer_prompt_tokens",
            "implementer_max_tokens",
            "run_code_loop",
        ],
    ),
    ("gates", &["g5_mode"]),
    ("checks", &["build", "test", "lint", "fmt", "timeout_s"]),
    ("diagrams", &["charset", "file_width"]),
    (
        "ui",
        &[
            "theme",
            "font_scale",
            "reduced_motion",
            "show_reasoning",
            "editor",
            "notifications",
        ],
    ),
    (
        "review",
        &[
            "max_attempts",
            "critic_temperature",
            "repair_temperature",
            "step_timeout_s",
            "red_first",
            "lenses",
        ],
    ),
    ("review.lenses", &["*"]),
];

// ── settings ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ReducedMotion {
    System,
    On,
    Off,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct UiSettings {
    /// `tensorbee-dark` | `tensorbee-light` | `high-contrast` | `system`.
    pub theme: String,
    pub font_scale: f64,
    pub reduced_motion: ReducedMotion,
    pub show_reasoning: bool,
    pub editor: String,
    pub notifications: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        UiSettings {
            theme: "tensorbee-dark".into(),
            font_scale: 1.0,
            reduced_motion: ReducedMotion::System,
            show_reasoning: false,
            editor: String::new(),
            notifications: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    pub model: ModelConfig,
    pub ui: UiSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Source {
    Default,
    User,
    Project,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Severity {
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Diagnostic {
    pub severity: Severity,
    pub file: String,
    pub line: u32,
    pub message: String,
}

impl Diagnostic {
    pub fn code(&self) -> &'static str {
        match self.severity {
            Severity::Warning => "config.unknown_key",
            Severity::Error => "config.invalid",
        }
    }
}

/// Where the config files are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigPaths {
    pub user: PathBuf,
    pub project: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub settings: Settings,
    /// Where each descriptor key's value came from.
    pub sources: BTreeMap<String, Source>,
    pub diagnostics: Vec<Diagnostic>,
    pub paths: ConfigPaths,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{0}")]
    Invalid(String),
    #[error("unknown setting `{0}`")]
    UnknownKey(String),
    #[error("{path}: {message}")]
    Io { path: String, message: String },
    #[error("{path}:{line}: {message}")]
    Parse {
        path: String,
        line: u32,
        message: String,
    },
}

impl ConfigError {
    pub fn code(&self) -> &'static str {
        match self {
            ConfigError::Invalid(_) => "config.invalid",
            ConfigError::UnknownKey(_) => "config.unknown_key",
            ConfigError::Io { .. } => "config.io",
            ConfigError::Parse { .. } => "config.parse",
        }
    }
}

/// `$XDG_CONFIG_HOME/qboot`, else `~/.config/qboot` (spec/11 §1, also on macOS).
pub fn config_dir() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("qboot"));
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config/qboot"))
}

pub fn user_config_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("config.toml"))
}

/// Load defaults, then the user file, then the project file.
pub fn load(paths: &ConfigPaths) -> Loaded {
    let mut loaded = Loaded {
        settings: Settings::default(),
        sources: DESCRIPTORS
            .iter()
            .map(|d| (d.key.to_string(), Source::Default))
            .collect(),
        diagnostics: Vec::new(),
        paths: paths.clone(),
    };
    apply_file(&mut loaded, &paths.user.clone(), Source::User);
    if let Some(project) = paths.project.clone() {
        apply_file(&mut loaded, &project, Source::Project);
    }
    loaded
}

fn apply_file(loaded: &mut Loaded, path: &Path, source: Source) {
    let Ok(text) = fs::read_to_string(path) else {
        return; // a missing file means defaults
    };
    let file = path.display().to_string();
    let doc = match toml_edit::Document::parse(text.as_str()) {
        Ok(d) => d,
        Err(e) => {
            let line = e.span().map_or(1, |s| line_of(&text, s.start));
            loaded.diagnostics.push(Diagnostic {
                severity: Severity::Error,
                file,
                line,
                message: format!("not valid TOML: {}", e.message()),
            });
            return;
        }
    };
    walk(loaded, &text, &file, "", doc.as_table(), source);
}

fn walk(
    loaded: &mut Loaded,
    text: &str,
    file: &str,
    table: &str,
    t: &toml_edit::Table,
    source: Source,
) {
    let known = KNOWN
        .iter()
        .find(|(name, _)| *name == table)
        .map(|(_, k)| *k);
    for (key, item) in t.iter() {
        let line = t
            .key(key)
            .and_then(toml_edit::Key::span)
            .map_or(1, |s| line_of(text, s.start));
        let full = if table.is_empty() {
            key.to_string()
        } else {
            format!("{table}.{key}")
        };
        let is_known = known.is_some_and(|k| k.contains(&"*") || k.contains(&key))
            || KNOWN.iter().any(|(name, _)| *name == full);
        if !is_known {
            loaded.diagnostics.push(Diagnostic {
                severity: Severity::Warning,
                file: file.to_string(),
                line,
                message: format!("unknown key `{full}` (ignored)"),
            });
            continue;
        }
        if let Some(sub) = item.as_table() {
            match full.as_str() {
                // Maps of arbitrary keys are applied whole (spec/11, spec/02 §2).
                "model.extra_body" | "model.temperature" => {
                    apply_map(loaded, file, line, &full, sub, source);
                }
                _ if !known.is_some_and(|k| k.contains(&"*")) => {
                    walk(loaded, text, file, &full, sub, source);
                }
                _ => {}
            }
            continue;
        }
        if let Some(d) = descriptor(&full) {
            match SettingValue::from_item(item) {
                Some(value) => match apply(&mut loaded.settings, d, &value) {
                    Ok(()) => {
                        loaded.sources.insert(full, source);
                    }
                    Err(message) => loaded.diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        file: file.to_string(),
                        line,
                        message: format!("`{full}`: {message}"),
                    }),
                },
                None => loaded.diagnostics.push(Diagnostic {
                    severity: Severity::Error,
                    file: file.to_string(),
                    line,
                    message: format!("`{full}`: {}", expected(&(d.kind)())),
                }),
            }
        }
    }
}

/// `[model.extra_body]` (merged into every request body) and
/// `[model.temperature]` (per-role temperatures, 0–2). A later file adds to and
/// overrides an earlier one key by key.
fn apply_map(
    loaded: &mut Loaded,
    file: &str,
    line: u32,
    full: &str,
    t: &toml_edit::Table,
    source: Source,
) {
    let mut error = |message: String| {
        loaded.diagnostics.push(Diagnostic {
            severity: Severity::Error,
            file: file.to_string(),
            line,
            message: format!("`{full}`: {message}"),
        });
    };
    let Ok(table) = t.to_string().parse::<toml::Table>() else {
        error("not a table of values".into());
        return;
    };
    let model = &mut loaded.settings.model;
    if full == "model.extra_body" {
        for (k, v) in table {
            match serde_json::to_value(&v) {
                Ok(json) => {
                    model.extra_body.insert(k, json);
                }
                Err(e) => error(format!("`{k}`: {e}")),
            }
        }
    } else {
        for (role, v) in table {
            match v.as_float().or_else(|| v.as_integer().map(|i| i as f64)) {
                Some(t) if (0.0..=2.0).contains(&t) => {
                    model.temperature.insert(role, t as f32);
                }
                _ => error(format!("`{role}`: expected a number from 0 to 2")),
            }
        }
    }
    loaded.sources.insert(full.to_string(), source);
}

fn line_of(text: &str, offset: usize) -> u32 {
    let line = text[..offset.min(text.len())].matches('\n').count() + 1;
    u32::try_from(line).unwrap_or(u32::MAX)
}

fn expected(kind: &Kind) -> String {
    match kind {
        Kind::Text { .. } | Kind::EnvVar => "expected text".into(),
        Kind::Url => "expected a URL such as http://127.0.0.1:11434/v1".into(),
        Kind::Integer { min, max } => format!("expected a whole number from {min} to {max}"),
        Kind::Float { min, max, .. } => {
            format!(
                "expected a number from {} to {}",
                trim_number(*min),
                trim_number(*max)
            )
        }
        Kind::Choice { options } => format!(
            "expected one of {}",
            options
                .iter()
                .map(|o| format!("\"{}\"", o.value))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Kind::Bool => "expected true or false".into(),
    }
}

/// Check a value against its descriptor. `Err` carries the message shown inline.
pub fn validate(d: &Descriptor, value: &SettingValue) -> Result<(), String> {
    let kind = (d.kind)();
    let bad = || {
        Err(format!(
            "{} is not valid: {}",
            value.describe(),
            expected(&kind)
        ))
    };
    match (&kind, value) {
        (Kind::Text { .. }, SettingValue::Text(s)) => {
            if d.key == "model.name" && s.trim().is_empty() {
                return Err("the model name cannot be empty".into());
            }
            Ok(())
        }
        (Kind::Url, SettingValue::Text(s)) => {
            let rest = s
                .strip_prefix("http://")
                .or_else(|| s.strip_prefix("https://"));
            match rest {
                Some(r) if !r.is_empty() && !r.starts_with('/') && !r.contains(' ') => Ok(()),
                _ => bad(),
            }
        }
        (Kind::EnvVar, SettingValue::Text(s)) => {
            let ok = s.is_empty()
                || (s
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_uppercase() || c == '_')
                    && s.chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'));
            if ok {
                Ok(())
            } else {
                Err(format!(
                    "{} is not valid: use capitals, digits and _ (e.g. QBOOT_API_KEY), or leave it empty",
                    value.describe()
                ))
            }
        }
        (Kind::Integer { min, max }, SettingValue::Number(n)) => {
            if n.fract() == 0.0 && *n >= f64::from(*min) && *n <= f64::from(*max) {
                Ok(())
            } else {
                bad()
            }
        }
        (Kind::Float { min, max, .. }, SettingValue::Number(n)) => {
            if *n >= *min && *n <= *max {
                Ok(())
            } else {
                bad()
            }
        }
        (Kind::Choice { options }, v) => {
            let text = match v {
                SettingValue::Text(s) => s.clone(),
                SettingValue::Bool(b) => b.to_string(),
                SettingValue::Number(_) => return bad(),
            };
            if options.iter().any(|o| o.value == text) {
                Ok(())
            } else {
                bad()
            }
        }
        (Kind::Bool, SettingValue::Bool(_)) => Ok(()),
        _ => bad(),
    }
}

fn apply(settings: &mut Settings, d: &Descriptor, value: &SettingValue) -> Result<(), String> {
    validate(d, value)?;
    let m = &mut settings.model;
    let u = &mut settings.ui;
    let text = || match value {
        SettingValue::Text(s) => s.clone(),
        SettingValue::Bool(b) => b.to_string(),
        SettingValue::Number(n) => trim_number(*n),
    };
    let num = || match value {
        SettingValue::Number(n) => *n,
        _ => 0.0,
    };
    match d.key {
        "model.server" => m.server = ServerProfile::parse(&text()).unwrap_or_default(),
        "model.base_url" => m.base_url = text(),
        "model.name" => m.name = text(),
        "model.context_tokens" => m.context_tokens = num() as u32,
        "model.budget_ratio" => m.budget_ratio = num() as f32,
        "model.api_key_env" => m.api_key_env = text(),
        "model.first_token_timeout_s" => m.first_token_timeout_s = num() as u64,
        "model.timeout_s" => m.timeout_s = num() as u64,
        "model.max_retries" => m.max_retries = num() as u8,
        "ui.theme" => u.theme = text(),
        "ui.font_scale" => u.font_scale = num(),
        "ui.reduced_motion" => {
            u.reduced_motion = match text().as_str() {
                "true" => ReducedMotion::On,
                "false" => ReducedMotion::Off,
                _ => ReducedMotion::System,
            }
        }
        "ui.show_reasoning" => u.show_reasoning = matches!(value, SettingValue::Bool(true)),
        "ui.editor" => u.editor = text(),
        other => return Err(format!("`{other}` cannot be set here")),
    }
    Ok(())
}

/// The current value of a descriptor key.
pub fn value_of(settings: &Settings, key: &str) -> Option<SettingValue> {
    let m = &settings.model;
    let u = &settings.ui;
    let t = |s: &str| Some(SettingValue::Text(s.to_string()));
    let n = |x: f64| Some(SettingValue::Number(x));
    match key {
        "model.server" => t(m.server.as_str()),
        "model.base_url" => t(&m.base_url),
        "model.name" => t(&m.name),
        "model.context_tokens" => n(f64::from(m.context_tokens)),
        "model.budget_ratio" => n((f64::from(m.budget_ratio) * 1000.0).round() / 1000.0),
        "model.api_key_env" => t(&m.api_key_env),
        "model.first_token_timeout_s" => n(m.first_token_timeout_s as f64),
        "model.timeout_s" => n(m.timeout_s as f64),
        "model.max_retries" => n(f64::from(m.max_retries)),
        "ui.theme" => t(&u.theme),
        "ui.font_scale" => n(u.font_scale),
        "ui.reduced_motion" => t(match u.reduced_motion {
            ReducedMotion::System => "system",
            ReducedMotion::On => "true",
            ReducedMotion::Off => "false",
        }),
        "ui.show_reasoning" => Some(SettingValue::Bool(u.show_reasoning)),
        "ui.editor" => t(&u.editor),
        _ => None,
    }
}

/// One field of the Settings sheet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SettingField {
    pub key: String,
    pub section: Section,
    pub label: String,
    pub help: String,
    pub kind: Kind,
    pub value: SettingValue,
    pub source: Source,
    /// The file an edit of this field is written to.
    pub writes_to: String,
}

/// Everything the Settings sheet shows (spec/09 §5.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SettingsView {
    pub fields: Vec<SettingField>,
    pub diagnostics: Vec<Diagnostic>,
    pub ui: UiSettings,
    pub user_path: String,
    pub project_path: Option<String>,
}

impl Loaded {
    pub fn view(&self) -> SettingsView {
        let fields = DESCRIPTORS
            .iter()
            .filter_map(|d| {
                Some(SettingField {
                    key: d.key.into(),
                    section: d.section,
                    label: d.label.into(),
                    help: d.help.into(),
                    kind: (d.kind)(),
                    value: value_of(&self.settings, d.key)?,
                    source: self.sources.get(d.key).copied().unwrap_or(Source::Default),
                    writes_to: self.target_for(d.key).display().to_string(),
                })
            })
            .collect();
        SettingsView {
            fields,
            diagnostics: self.diagnostics.clone(),
            ui: self.settings.ui.clone(),
            user_path: self.paths.user.display().to_string(),
            project_path: self.paths.project.as_ref().map(|p| p.display().to_string()),
        }
    }

    /// Model and project settings go to the project's `qboot.toml` when a
    /// project is open (spec/09 §5.4); `[ui]` and the editor stay in the user
    /// `config.toml` (spec/11 §2: "usually in the user config.toml").
    pub fn target_for(&self, key: &str) -> &Path {
        match &self.paths.project {
            Some(project) if !key.starts_with("ui.") => project,
            _ => &self.paths.user,
        }
    }
}

/// Write one setting into `path` after validating it. Comments, formatting and
/// keys qboot does not know are preserved; nothing is written when invalid.
pub fn set(path: &Path, key: &str, value: &SettingValue) -> Result<(), ConfigError> {
    let d = descriptor(key).ok_or_else(|| ConfigError::UnknownKey(key.to_string()))?;
    validate(d, value).map_err(ConfigError::Invalid)?;
    let io = |e: std::io::Error| ConfigError::Io {
        path: path.display().to_string(),
        message: e.to_string(),
    };
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(io(e)),
    };
    let mut doc: toml_edit::DocumentMut =
        text.parse()
            .map_err(|e: toml_edit::TomlError| ConfigError::Parse {
                path: path.display().to_string(),
                line: e.span().map_or(1, |s| line_of(&text, s.start)),
                message: e.message().to_string(),
            })?;
    let (table, field) = key.split_once('.').unwrap_or(("", key));
    let toml_value: toml_edit::Value = match value {
        SettingValue::Bool(b) => (*b).into(),
        SettingValue::Number(n) => match (d.kind)() {
            Kind::Integer { .. } => (*n as i64).into(),
            _ => (*n).into(),
        },
        SettingValue::Text(s) if key == "ui.reduced_motion" && (s == "true" || s == "false") => {
            (s == "true").into()
        }
        SettingValue::Text(s) => s.as_str().into(),
    };
    let tbl = doc
        .entry(table)
        .or_insert_with(|| {
            let mut t = toml_edit::Table::new();
            t.set_implicit(false);
            toml_edit::Item::Table(t)
        })
        .as_table_mut()
        .ok_or_else(|| {
            ConfigError::Invalid(format!("`{table}` in {} is not a table", path.display()))
        })?;
    match tbl.get_mut(field).and_then(toml_edit::Item::as_value_mut) {
        // Keep the existing value's decor (inline comment, spacing).
        Some(existing) => {
            let decor = existing.decor().clone();
            *existing = toml_value;
            *existing.decor_mut() = decor;
        }
        None => {
            tbl.insert(field, toml_edit::Item::Value(toml_value));
        }
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(io)?;
    }
    // Atomic write (spec/01 §5).
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, doc.to_string()).map_err(io)?;
    fs::rename(&tmp, path).map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_body_and_role_temperatures_apply() {
        let dir = tempfile::tempdir().expect("tempdir");
        let user = dir.path().join("config.toml");
        let project = dir.path().join("qboot.toml");
        fs::write(
            &user,
            "[model.extra_body]\nnum_ctx = 32768\nreasoning_effort = \"high\"\n",
        )
        .expect("user");
        fs::write(
            &project,
            "[model]\nname = \"qwen\"\n\n[model.temperature]\ninterviewer = 0.4\nreviewer = 5\n\n[model.extra_body]\nreasoning_effort = \"low\"\n",
        )
        .expect("project");
        let loaded = load(&ConfigPaths {
            user,
            project: Some(project),
        });
        let m = &loaded.settings.model;
        assert_eq!(
            m.extra_body.get("reasoning_effort"),
            Some(&serde_json::json!("low"))
        );
        assert_eq!(m.extra_body.get("num_ctx"), Some(&serde_json::json!(32768)));
        assert_eq!(m.temperature.get("interviewer"), Some(&0.4));
        assert!(!m.temperature.contains_key("reviewer"));
        assert_eq!(loaded.diagnostics.len(), 1, "{:?}", loaded.diagnostics);
        assert!(loaded.diagnostics[0].message.contains("`reviewer`"));
    }
    use pretty_assertions::assert_eq;

    fn paths(dir: &Path) -> ConfigPaths {
        ConfigPaths {
            user: dir.join("config.toml"),
            project: Some(dir.join("qboot.toml")),
        }
    }

    #[test]
    fn defaults_when_no_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let loaded = load(&paths(dir.path()));
        assert_eq!(loaded.settings, Settings::default());
        assert_eq!(loaded.settings.model.server, ServerProfile::Auto);
        assert_eq!(loaded.settings.model.base_url, "http://127.0.0.1:11434/v1");
        assert!(loaded.diagnostics.is_empty());
        assert!(loaded.sources.values().all(|s| *s == Source::Default));
    }

    #[test]
    fn project_overrides_user_overrides_default() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = paths(dir.path());
        fs::write(
            &p.user,
            "[model]\nname = \"user-model\"\ncontext_tokens = 65536\n",
        )
        .expect("w");
        fs::write(
            p.project.as_ref().expect("p"),
            "[model]\nname = \"project-model\"\n",
        )
        .expect("w");
        let loaded = load(&p);
        assert_eq!(loaded.settings.model.name, "project-model");
        assert_eq!(loaded.settings.model.context_tokens, 65_536);
        assert_eq!(loaded.sources["model.name"], Source::Project);
        assert_eq!(loaded.sources["model.context_tokens"], Source::User);
        assert_eq!(loaded.sources["model.base_url"], Source::Default);
    }

    #[test]
    fn unknown_keys_warn_with_line_and_invalid_values_error_with_allowed_values() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = paths(dir.path());
        fs::write(
            &p.user,
            "# my settings\n[model]\nname = \"qwen\"\ncontex_tokens = 1\nbudget_ratio = 2.0\n\n[ui]\ntheme = \"pink\"\n[interview]\nbatch_size = 6\n",
        )
        .expect("w");
        let loaded = load(&p);
        let d: Vec<(Severity, u32, &str)> = loaded
            .diagnostics
            .iter()
            .map(|d| (d.severity, d.line, d.message.as_str()))
            .collect();
        assert_eq!(
            d,
            vec![
                (
                    Severity::Warning,
                    4,
                    "unknown key `model.contex_tokens` (ignored)"
                ),
                (
                    Severity::Error,
                    5,
                    "`model.budget_ratio`: 2 is not valid: expected a number from 0.2 to 0.9"
                ),
                (
                    Severity::Error,
                    8,
                    "`ui.theme`: \"pink\" is not valid: expected one of \"tensorbee-dark\", \"tensorbee-light\", \"high-contrast\", \"system\""
                ),
            ]
        );
        // Invalid values leave the default in effect.
        assert_eq!(loaded.settings.model.budget_ratio, 0.6);
        assert_eq!(loaded.settings.ui.theme, "tensorbee-dark");
        assert_eq!(loaded.sources["model.budget_ratio"], Source::Default);
    }

    #[test]
    fn broken_toml_reports_its_line() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = paths(dir.path());
        fs::write(&p.user, "[model]\nname = \"qwen\"\nbase_url = \n").expect("w");
        let loaded = load(&p);
        assert_eq!(loaded.diagnostics.len(), 1);
        assert_eq!(loaded.diagnostics[0].severity, Severity::Error);
        assert_eq!(loaded.diagnostics[0].line, 3);
    }

    /// M2 acceptance: edits round-trip through toml_edit preserving comments and
    /// unknown keys; invalid values are not written.
    #[test]
    fn set_preserves_comments_and_unknown_keys() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("config.toml");
        let original = "# qboot user settings\n\n[model]\n# my server\nbase_url = \"http://127.0.0.1:11434/v1\"  # local\nname = \"qwen\"\nfuture_key = 7\n\n[custom]\nkeep = true\n";
        fs::write(&file, original).expect("w");
        set(
            &file,
            "model.name",
            &SettingValue::Text("qwen3.8:27b".into()),
        )
        .expect("set");
        set(
            &file,
            "model.context_tokens",
            &SettingValue::Number(32768.0),
        )
        .expect("set");
        set(&file, "ui.theme", &SettingValue::Text("system".into())).expect("set");
        let text = fs::read_to_string(&file).expect("read");
        assert_eq!(
            text,
            "# qboot user settings\n\n[model]\n# my server\nbase_url = \"http://127.0.0.1:11434/v1\"  # local\nname = \"qwen3.8:27b\"\nfuture_key = 7\ncontext_tokens = 32768\n\n[custom]\nkeep = true\n\n[ui]\ntheme = \"system\"\n"
        );

        let before = fs::read_to_string(&file).expect("read");
        let err =
            set(&file, "model.context_tokens", &SettingValue::Number(100.0)).expect_err("invalid");
        assert_eq!(err.code(), "config.invalid");
        assert_eq!(
            err.to_string(),
            "100 is not valid: expected a whole number from 2048 to 1048576"
        );
        assert_eq!(
            fs::read_to_string(&file).expect("read"),
            before,
            "nothing written"
        );
    }

    #[test]
    fn set_creates_the_file_and_round_trips_through_load() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = ConfigPaths {
            user: dir.path().join("nested/config.toml"),
            project: None,
        };
        set(
            &p.user,
            "ui.reduced_motion",
            &SettingValue::Text("true".into()),
        )
        .expect("set");
        set(&p.user, "ui.font_scale", &SettingValue::Number(1.15)).expect("set");
        set(
            &p.user,
            "model.server",
            &SettingValue::Text("ollama".into()),
        )
        .expect("set");
        let loaded = load(&p);
        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        assert_eq!(loaded.settings.ui.reduced_motion, ReducedMotion::On);
        assert_eq!(loaded.settings.ui.font_scale, 1.15);
        assert_eq!(loaded.settings.model.server, ServerProfile::Ollama);
        assert_eq!(
            value_of(&loaded.settings, "ui.reduced_motion"),
            Some(SettingValue::Text("true".into()))
        );
    }

    #[test]
    fn validation_rules() {
        let check = |k: &str, v: SettingValue| validate(descriptor(k).expect("d"), &v).is_ok();
        assert!(check(
            "model.base_url",
            SettingValue::Text("http://127.0.0.1:11434/v1".into())
        ));
        assert!(!check(
            "model.base_url",
            SettingValue::Text("localhost:11434".into())
        ));
        assert!(!check("model.name", SettingValue::Text("  ".into())));
        assert!(check(
            "model.api_key_env",
            SettingValue::Text(String::new())
        ));
        assert!(check(
            "model.api_key_env",
            SettingValue::Text("QBOOT_KEY_1".into())
        ));
        assert!(!check(
            "model.api_key_env",
            SettingValue::Text("lower".into())
        ));
        assert!(!check("model.max_retries", SettingValue::Number(1.5)));
        assert!(check("ui.show_reasoning", SettingValue::Bool(true)));
        assert!(!check(
            "ui.show_reasoning",
            SettingValue::Text("yes".into())
        ));
        assert!(check("ui.reduced_motion", SettingValue::Bool(false)));
    }

    #[test]
    fn model_keys_go_to_the_project_and_ui_keys_to_the_user() {
        let dir = tempfile::tempdir().expect("tempdir");
        let loaded = load(&paths(dir.path()));
        assert_eq!(
            loaded.target_for("model.name"),
            dir.path().join("qboot.toml")
        );
        assert_eq!(
            loaded.target_for("ui.theme"),
            dir.path().join("config.toml")
        );
        let user_only = load(&ConfigPaths {
            user: dir.path().join("config.toml"),
            project: None,
        });
        assert_eq!(
            user_only.target_for("model.name"),
            dir.path().join("config.toml")
        );
        assert!(loaded.view().fields.iter().all(|f| !f.writes_to.is_empty()));
    }

    #[test]
    fn every_descriptor_has_a_value() {
        let s = Settings::default();
        for d in DESCRIPTORS {
            let v = value_of(&s, d.key).expect(d.key);
            assert!(
                validate(d, &v).is_ok(),
                "default of {} must be valid",
                d.key
            );
        }
    }
}
