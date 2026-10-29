//! `Init` (spec/03 §5, spec/11 §4): create a project's files from the intake
//! answers. Stores and views go through the M3 store layer; template files are
//! rendered with `{{var}}` substitution and never overwrite existing files.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::assets;
use crate::error::CoreError;
use crate::formats::stores::{self, Assumptions, Questions, Requirements};
use crate::formats::views;
use crate::fsio::write_atomic;
use crate::hash::{ASSUMPTIONS, REQUIREMENTS};
use crate::ids::Ids;
use crate::intake::Intake;
use crate::project::{CONFIG, IDS, QUESTIONS, STATE, is_project};
use crate::state::StateFile;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct GitOutcome {
    /// `git init` ran.
    pub initialised: bool,
    /// The "qboot init" commit was made.
    pub committed: bool,
    /// Why git was skipped or failed, when it was.
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InitReport {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub root: PathBuf,
    /// Files written, relative to the root.
    pub written: Vec<String>,
    /// Template files that already existed and were left as they were.
    pub kept: Vec<String>,
    pub git: GitOutcome,
}

#[derive(Debug, Clone, Default)]
pub struct InitOptions {
    /// Run `git init` when the folder is not a repository (the wizard asks).
    pub git_init: bool,
    /// Doctor's results for this server, copied to `.qboot/capabilities.toml`.
    pub capabilities: Option<PathBuf>,
}

/// Is `root` inside a git work tree?
pub fn is_git_repo(root: &Path) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--is-inside-work-tree"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Template variables (assets/templates/README.md).
fn vars(intake: &Intake) -> Vec<(&'static str, String)> {
    vec![
        ("{{name}}", intake.name.clone()),
        ("{{crate}}", intake.name.replace('-', "_")),
        ("{{purpose}}", intake.purpose.clone()),
        ("{{build}}", intake.checks.build.clone()),
        ("{{test}}", intake.checks.test.clone()),
        ("{{lint}}", intake.checks.lint.clone()),
        ("{{fmt}}", intake.checks.fmt.clone()),
    ]
}

fn render(text: &str, vars: &[(&str, String)]) -> String {
    vars.iter()
        .fold(text.to_string(), |acc, (k, v)| acc.replace(k, v))
}

/// The `qboot.toml` for a new project (spec/11 §2).
pub fn config_toml(intake: &Intake) -> String {
    let mut t = toml::Table::new();
    t.insert("schema_version".into(), 1.into());
    t.insert("intake".into(), intake.table().into());
    let mut model = toml::Table::new();
    model.insert("server".into(), "auto".into());
    model.insert("base_url".into(), intake.base_url.clone().into());
    model.insert("name".into(), intake.model.clone().into());
    model.insert(
        "context_tokens".into(),
        i64::from(intake.context_tokens).into(),
    );
    t.insert("model".into(), model.into());
    let mut interview = toml::Table::new();
    interview.insert("batch_size".into(), i64::from(intake.batch_size).into());
    t.insert("interview".into(), interview.into());
    let mut planning = toml::Table::new();
    planning.insert(
        "max_task_lines".into(),
        i64::from(intake.max_task_lines).into(),
    );
    planning.insert("sprint_tasks".into(), i64::from(intake.sprint_tasks).into());
    t.insert("planning".into(), planning.into());
    let mut checks = toml::Table::new();
    checks.insert("build".into(), intake.checks.build.clone().into());
    checks.insert("test".into(), intake.checks.test.clone().into());
    checks.insert("lint".into(), intake.checks.lint.clone().into());
    checks.insert("fmt".into(), intake.checks.fmt.clone().into());
    checks.insert("timeout_s".into(), 600.into());
    t.insert("checks".into(), checks.into());
    format!(
        "# qboot project configuration (spec/11 §2). Settings edits keep comments.\n{}",
        toml::to_string(&t).unwrap_or_default()
    )
}

/// Create the project. Refused when `root` already is one.
pub fn init(root: &Path, intake: &Intake, options: &InitOptions) -> Result<InitReport, CoreError> {
    if is_project(root) {
        return Err(CoreError::AlreadyInitialised(root.display().to_string()));
    }
    fs::create_dir_all(root).map_err(|e| CoreError::io(root, &e))?;
    let mut written = Vec::new();
    let mut kept = Vec::new();
    let put = |rel: &str, text: &str, written: &mut Vec<String>| -> Result<(), CoreError> {
        write_atomic(&root.join(rel), text.as_bytes(), None)?;
        written.push(rel.to_string());
        Ok(())
    };

    // Templates: common, then the language; a language file replaces a common
    // file at the same path (assets/templates/README.md).
    let vars = vars(intake);
    let mut files: std::collections::BTreeMap<&str, &str> = std::collections::BTreeMap::new();
    for (path, text) in assets::template("common")
        .into_iter()
        .chain(assets::template(&intake.template))
    {
        files.insert(path, text);
    }
    for (path, text) in files {
        let rel = render(path, &vars);
        let body = render(text, &vars);
        if rel == "gitignore" {
            let existing = fs::read_to_string(root.join(".gitignore")).unwrap_or_default();
            let missing: Vec<&str> = body
                .lines()
                .filter(|l| !l.trim().is_empty() && !existing.lines().any(|e| e.trim() == l.trim()))
                .collect();
            if !missing.is_empty() {
                let mut out = existing.clone();
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(&missing.join("\n"));
                out.push('\n');
                put(".gitignore", &out, &mut written)?;
            }
            continue;
        }
        if root.join(&rel).exists() {
            kept.push(rel);
            continue;
        }
        put(&rel, &body, &mut written)?;
        if rel.ends_with(".sh") {
            make_executable(&root.join(&rel))?;
        }
    }

    // Configuration, stores and views through the store layer (spec/04).
    put(CONFIG, &config_toml(intake), &mut written)?;
    put(
        "docs/intake.md",
        &views::intake(&intake.table()),
        &mut written,
    )?;
    let requirements = Requirements::default();
    put(REQUIREMENTS, &stores::write(&requirements), &mut written)?;
    put(
        "docs/requirements.md",
        &views::requirements(&requirements),
        &mut written,
    )?;
    let assumptions = Assumptions {
        items: intake.assumptions(),
        ..Assumptions::default()
    };
    put(ASSUMPTIONS, &stores::write(&assumptions), &mut written)?;
    put(
        "docs/assumptions.md",
        &views::assumptions(&assumptions),
        &mut written,
    )?;
    let questions = Questions::default();
    put(QUESTIONS, &stores::write(&questions), &mut written)?;
    put(
        "docs/questions.md",
        &views::questions(&questions),
        &mut written,
    )?;

    // .qboot/: state, ids, prompt pack, schemas, capabilities (spec/04 §1).
    let mut state = StateFile::default();
    state.refresh_phase();
    put(STATE, &state.write(), &mut written)?;
    put(IDS, &Ids::default().write(), &mut written)?;
    for (name, text) in assets::PROMPTS {
        put(&format!(".qboot/prompts/{name}"), text, &mut written)?;
    }
    for (name, text) in qboot_model::schema::BUILTIN {
        put(
            &format!(".qboot/schemas/{name}.schema.json"),
            text,
            &mut written,
        )?;
    }
    if let Some(caps) = options
        .capabilities
        .as_ref()
        .and_then(|p| fs::read_to_string(p).ok())
    {
        put(".qboot/capabilities.toml", &caps, &mut written)?;
    }

    let git = git_setup(root, options.git_init);
    Ok(InitReport {
        root: root.to_path_buf(),
        written,
        kept,
        git,
    })
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), CoreError> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
        .map_err(|e| CoreError::io(path, &e))
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> Result<(), CoreError> {
    Ok(())
}

fn git_ok(root: &Path, args: &[&str]) -> Result<(), String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git is not available: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// `git init` when asked and needed, then one commit "qboot init" when git
/// exists (spec/11 §4). Failures are reported, not fatal.
fn git_setup(root: &Path, git_init: bool) -> GitOutcome {
    let mut outcome = GitOutcome {
        initialised: false,
        committed: false,
        note: None,
    };
    if !is_git_repo(root) {
        if !git_init {
            outcome.note = Some("not a git repository; git init was declined".into());
            return outcome;
        }
        if let Err(e) = git_ok(root, &["init", "-q"]) {
            outcome.note = Some(e);
            return outcome;
        }
        outcome.initialised = true;
    }
    let result = git_ok(root, &["add", "-A"])
        .and_then(|()| git_ok(root, &["commit", "-q", "-m", "qboot init"]));
    match result {
        Ok(()) => outcome.committed = true,
        Err(e) => {
            outcome.note = Some(
                if e.contains("user.email") || e.contains("Author identity") {
                    "git has no user.name/user.email; set them and commit yourself".into()
                } else {
                    format!("the commit failed: {e}")
                },
            );
        }
    }
    outcome
}
