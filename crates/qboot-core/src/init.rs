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
mod plan;
pub mod receipt;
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
    init_inner(root, intake, options, false)
}

// An isolated generation fixture must have actual initialization evidence.
// Production activation waits for every question producer and typed intake.
#[cfg(all(test, unix))]
pub(crate) fn init_generation_fixture(
    root: &Path,
    intake: &Intake,
) -> Result<InitReport, CoreError> {
    init_inner(root, intake, &InitOptions::default(), true)
}

fn init_inner(
    root: &Path,
    intake: &Intake,
    options: &InitOptions,
    generation: bool,
) -> Result<InitReport, CoreError> {
    if is_project(root) {
        return Err(CoreError::AlreadyInitialised(root.display().to_string()));
    }
    fs::create_dir_all(root).map_err(|e| CoreError::io(root, &e))?;
    let mut plan = plan::Plan::new(root)?;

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
        plan.template(&rel, &body)?;
    }

    // Configuration, stores and views through the store layer (spec/04).
    plan.required(CONFIG, &config_toml(intake))?;
    plan.required("docs/intake.md", &views::intake(&intake.table()))?;
    let requirements = Requirements::default();
    plan.required(REQUIREMENTS, &stores::write(&requirements))?;
    plan.required("docs/requirements.md", &views::requirements(&requirements))?;
    let assumptions = Assumptions {
        items: intake.assumptions(),
        ..Assumptions::default()
    };
    plan.required(ASSUMPTIONS, &stores::write(&assumptions))?;
    plan.required("docs/assumptions.md", &views::assumptions(&assumptions))?;
    let questions = Questions::default();
    plan.required(QUESTIONS, &stores::write(&questions))?;
    plan.required("docs/questions.md", &views::questions(&questions))?;

    // .qboot/: state, ids, prompt pack, schemas, capabilities (spec/04 §1).
    let mut state = StateFile::default();
    state.project.catalogue_version = Some(1);
    state.project.knowledge_version = Some(1);
    if generation {
        state
            .project
            .extra
            .insert("question_generation_version".into(), 1.into());
        state
            .project
            .extra
            .insert("question_generation_sequence".into(), 0.into());
        #[cfg(unix)]
        {
            use crate::knowledge::store::generations;
            plan.required(generations::CHECKPOINT, &generations::initial()?)?;
            plan.required(generations::JOURNAL, "")?;
        }
    }
    state.refresh_phase();
    plan.required(STATE, &state.write())?;
    plan.required(IDS, &Ids::default().write())?;
    plan.required(
        crate::knowledge::store::checkpoint::PATH,
        &crate::knowledge::store::checkpoint::initial()?,
    )?;
    for (name, text) in assets::PROMPTS {
        plan.required(&format!(".qboot/prompts/{name}"), text)?;
    }
    for (name, text) in qboot_model::schema::BUILTIN {
        plan.required(&format!(".qboot/schemas/{name}.schema.json"), text)?;
    }
    if let Some(path) = &options.capabilities {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| CoreError::Refused("invalid capabilities file name".into()))?;
        if let Some(bytes) = crate::fsio::read_project(parent, name, receipt::LIMIT)? {
            let caps = String::from_utf8(bytes)
                .map_err(|_| CoreError::Refused("capabilities file is not UTF-8".into()))?;
            plan.required(".qboot/capabilities.toml", &caps)?;
        }
    }

    let (written, kept) = plan.publish()?;
    let git = git_setup(root, options.git_init);
    Ok(InitReport {
        root: root.to_path_buf(),
        written,
        kept,
        git,
    })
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
