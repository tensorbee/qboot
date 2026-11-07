//! New Project and "Create a project here" (spec/12 M4): the init wizard's
//! commands. The work is in `qboot_core::{intake, init, gates}`.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use qboot_core::gates::{self, GateReport};
use qboot_core::init::{self, InitOptions, InitReport};
use qboot_core::intake::{self, IntakeAnswers, IntakeDefaults, IntakeError, IntakeQuestion};
use qboot_core::project::is_project;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State, Window};
use tauri_plugin_dialog::DialogExt;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use crate::ipc::IpcError;
use crate::{model, projects, windows};

pub const EVENT_START: &str = "init_start";
pub const EVENT_OUTPUT: &str = "init_output";

/// What the wizard needs to start (spec/09 §5.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InitStart {
    pub path: String,
    pub questions: Vec<IntakeQuestion>,
    pub defaults: IntakeDefaults,
    /// The folder is already in a git repository (no `git init` question).
    pub git_repo: bool,
    /// The folder has files already (init keeps them).
    pub non_empty: bool,
}

/// A G12 output line for the wizard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InitOutput {
    pub stream: qboot_core::runner::process::Stream,
    pub line: String,
}

#[derive(Default)]
pub struct InitState {
    check: Mutex<Option<CancellationToken>>,
}

/// Defaults: the folder name, the user config's model, the first `qwen*`
/// model the server lists when the configured one is not listed, and the
/// served context from Doctor's last results (spec/11 §3 I12–I13).
async fn defaults_for(path: &Path) -> IntakeDefaults {
    let folder = path
        .file_name()
        .map_or_else(|| "project".into(), |n| n.to_string_lossy().to_string());
    let mut d = IntakeDefaults::for_folder(&folder);
    let cfg = model::load().settings.model;
    d.base_url = cfg.base_url.clone();
    d.model = cfg.name.clone();
    d.context_tokens = cfg.context_tokens;
    if let Some(dir) = qboot_core::config::config_dir() {
        let caps = qboot_core::capabilities::load(&qboot_core::doctor::caps_path(&dir, &cfg));
        if let Some(served) = caps.and_then(|c| c.context_served) {
            d.context_tokens = served;
        }
    }
    let status = qboot_core::doctor::poll(&cfg, None).await;
    if status.health != qboot_core::doctor::Health::Online
        && let Some(first) = qboot_core::doctor::listed_models(&cfg)
            .await
            .into_iter()
            .find(|m| m.to_lowercase().starts_with("qwen"))
    {
        d.model = first;
    }
    d
}

fn non_empty(path: &Path) -> bool {
    std::fs::read_dir(path).is_ok_and(|mut rd| {
        rd.any(|e| e.is_ok_and(|e| !e.file_name().to_string_lossy().starts_with('.')))
    })
}

/// Ask the Welcome window to start the wizard for `path`, or to offer opening
/// it when it already is a project.
pub fn offer(app: &AppHandle, path: PathBuf) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = windows::open_welcome(&handle) {
            tracing::warn!("welcome window: {e}");
        }
        let start = InitStart {
            path: path.display().to_string(),
            questions: intake::questions(),
            defaults: defaults_for(&path).await,
            git_repo: init::is_git_repo(&path),
            non_empty: non_empty(&path),
        };
        if let Err(e) = handle.emit_to(windows::WELCOME, EVENT_START, &start) {
            tracing::warn!("init start: {e}");
        }
    });
}

/// File › New Project… (⌘N): pick or create a folder, then the wizard.
pub fn pick_and_start(app: &AppHandle) {
    let handle = app.clone();
    app.dialog()
        .file()
        .set_title("Choose a folder for the new project")
        .pick_folder(move |folder| {
            let Some(folder) = folder.and_then(|f| f.into_path().ok()) else {
                return;
            };
            if is_project(&folder) {
                projects::notify_error(
                    &handle,
                    &IpcError::new(
                        "store.already_initialised",
                        format!("{} is already a qboot project", folder.display()),
                    ),
                );
                let _ =
                    handle.emit_to(windows::WELCOME, "offer_open", folder.display().to_string());
                return;
            }
            offer(&handle, folder);
        });
}

#[tauri::command]
pub fn new_project(app: AppHandle) {
    pick_and_start(&app);
}

#[tauri::command]
pub async fn init_start(path: String) -> Result<InitStart, IpcError> {
    let p = PathBuf::from(&path);
    if is_project(&p) {
        return Err(IpcError::new(
            "store.already_initialised",
            format!("{path} is already a qboot project"),
        ));
    }
    Ok(InitStart {
        questions: intake::questions(),
        defaults: defaults_for(&p).await,
        git_repo: init::is_git_repo(&p),
        non_empty: non_empty(&p),
        path,
    })
}

/// The wizard's view of its answers so far: problems, the template the
/// languages select (for the command placeholders) and, when valid, the
/// resolved intake for the summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct IntakeCheck {
    pub errors: Vec<IntakeError>,
    pub template: String,
    pub intake: Option<intake::Intake>,
}

/// Validate answers (the wizard calls this as answers change and on Finish).
#[tauri::command]
pub fn intake_validate(answers: IntakeAnswers, defaults: IntakeDefaults) -> IntakeCheck {
    let languages = if answers.languages.iter().any(|l| !l.trim().is_empty()) {
        answers.languages.clone()
    } else {
        defaults.languages.clone()
    };
    let template = intake::template_for(&languages).to_string();
    match intake::resolve(&answers, &defaults) {
        Ok(i) => IntakeCheck {
            errors: Vec::new(),
            template,
            intake: Some(i),
        },
        Err(errors) => IntakeCheck {
            errors,
            template,
            intake: None,
        },
    }
}

#[tauri::command]
pub async fn init_project(
    path: String,
    answers: IntakeAnswers,
    defaults: IntakeDefaults,
    git_init: bool,
) -> Result<InitReport, IpcError> {
    let intake = intake::resolve(&answers, &defaults).map_err(|errs| {
        IpcError::new(
            "intake.invalid",
            errs.iter()
                .map(|e| format!("{}: {}", e.id, e.message))
                .collect::<Vec<_>>()
                .join("; "),
        )
    })?;
    let caps = qboot_core::config::config_dir().map(|d| {
        let cfg = qboot_model::ModelConfig {
            base_url: intake.base_url.clone(),
            name: intake.model.clone(),
            ..qboot_model::ModelConfig::default()
        };
        qboot_core::doctor::caps_path(&d, &cfg)
    });
    let root = PathBuf::from(&path);
    tauri::async_runtime::spawn_blocking(move || {
        init::init(
            &root,
            &intake,
            &InitOptions {
                git_init,
                capabilities: caps,
            },
        )
    })
    .await
    .map_err(|e| IpcError::new("app.init", e))?
    .map_err(|e| IpcError::new(e.code(), &e))
}

/// Run G12 for a freshly created project, streaming lines to the window.
#[tauri::command]
pub async fn init_check(
    app: AppHandle,
    window: Window,
    state: State<'_, InitState>,
    path: String,
) -> Result<GateReport, IpcError> {
    let cancel = CancellationToken::new();
    if let Some(previous) = state
        .check
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .replace(cancel.clone())
    {
        previous.cancel();
    }
    let root = PathBuf::from(&path);
    let timeout = Duration::from_secs(
        qboot_core::project::Project::load(&root)
            .map(|p| p.checks_timeout_s())
            .unwrap_or(600),
    );
    let label = window.label().to_string();
    let report = tauri::async_runtime::spawn_blocking(move || {
        gates::g12(&root, timeout, &cancel, &mut |stream, line| {
            let _ = window.emit(
                EVENT_OUTPUT,
                InitOutput {
                    stream,
                    line: line.to_string(),
                },
            );
        })
        .0
    })
    .await
    .map_err(|e| IpcError::new("app.init", e))?;
    crate::notifications::post(
        &app,
        &label,
        crate::notifications::NotificationScreen::Init,
        "Project build check finished",
        &report.summary,
    );
    Ok(report)
}

#[tauri::command]
pub fn init_check_cancel(state: State<'_, InitState>) {
    if let Some(token) = state.check.lock().unwrap_or_else(|e| e.into_inner()).take() {
        token.cancel();
    }
}
