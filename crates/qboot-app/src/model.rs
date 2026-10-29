//! Settings, Doctor and the model status poller (spec/12 M2). Thin: the work is
//! in `qboot_core::{config, doctor}`; this module owns the app-wide state and
//! pushes events to windows. Each window uses its own effective configuration:
//! a project window adds the project's `qboot.toml` (spec/11 §1).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use qboot_core::config::{self, ConfigPaths, Loaded, SettingValue, SettingsView};
use qboot_core::doctor::{self, DoctorCheck, DoctorReport, Health, ModelStatus};
use qboot_model::{RetryPolicy, SchemaStore};
use tauri::{AppHandle, Emitter, Manager, State, Window};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use crate::ipc::IpcError;
use crate::projects::Projects;

pub const EVENT_STATUS: &str = "model_status";
pub const EVENT_SETTINGS: &str = "settings_changed";
pub const EVENT_DOCTOR_CHECK: &str = "doctor_check";

pub struct ModelState {
    /// Last status pushed to each window.
    status: Mutex<HashMap<String, ModelStatus>>,
    /// Wakes the poller early (settings changed, Doctor finished).
    wake: Notify,
    /// The running Doctor: its run number and cancel token.
    doctor: Mutex<Option<(u64, String, CancellationToken)>>,
    runs: AtomicU64,
    schemas: Option<Arc<SchemaStore>>,
    /// Keeps the user `config.toml` watcher alive.
    config_watch: Mutex<Option<Box<dyn std::any::Any + Send>>>,
}

impl ModelState {
    pub fn new() -> ModelState {
        let schemas = match SchemaStore::builtin() {
            Ok(s) => Some(Arc::new(s)),
            Err(e) => {
                tracing::error!("built-in schemas: {e}");
                None
            }
        };
        ModelState {
            status: Mutex::new(HashMap::new()),
            wake: Notify::new(),
            doctor: Mutex::new(None),
            runs: AtomicU64::new(0),
            schemas,
            config_watch: Mutex::new(None),
        }
    }

    fn doctor_window(&self) -> Option<String> {
        lock(&self.doctor).as_ref().map(|(_, l, _)| l.clone())
    }
}

impl Default for ModelState {
    fn default() -> Self {
        ModelState::new()
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn user_path() -> PathBuf {
    config::user_config_path().unwrap_or_else(|| "config.toml".into())
}

/// The user file only (Welcome window, app-level settings).
pub fn load() -> Loaded {
    config::load(&ConfigPaths {
        user: user_path(),
        project: None,
    })
}

fn project_root(app: &AppHandle, label: &str) -> Option<PathBuf> {
    app.state::<Projects>()
        .engine(label)
        .map(|e| e.root().to_path_buf())
}

/// Effective configuration for a window.
pub fn load_for(app: &AppHandle, label: &str) -> Loaded {
    config::load(&ConfigPaths {
        user: user_path(),
        project: project_root(app, label).map(|r| r.join(qboot_core::project::CONFIG)),
    })
}

/// Doctor results: `.qboot/capabilities.toml` in a writable project, else the
/// user capabilities folder (spec/11 §1).
fn caps_path(app: &AppHandle, label: &str, loaded: &Loaded) -> Option<PathBuf> {
    let projects = app.state::<Projects>();
    match projects.engine(label) {
        Some(e) if !e.read_only() => Some(e.root().join(".qboot/capabilities.toml")),
        _ => config::config_dir().map(|d| doctor::caps_path(&d, &loaded.settings.model)),
    }
}

/// The status a window renders first; `Unknown` until its first poll.
pub fn current_status(app: &AppHandle, label: &str) -> ModelStatus {
    let state = app.state::<ModelState>();
    let found = lock(&state.status).get(label).cloned();
    found.unwrap_or_else(|| ModelStatus::unknown(&load_for(app, label).settings.model))
}

fn publish(app: &AppHandle, label: &str, status: ModelStatus) {
    let state = app.state::<ModelState>();
    let changed = {
        let mut map = lock(&state.status);
        let changed = map.get(label) != Some(&status);
        map.insert(label.to_string(), status.clone());
        changed
    };
    if changed {
        tracing::info!(window = label, health = ?status.health, "model status: {}", status.detail);
        if let Err(e) = app.emit_to(label, EVENT_STATUS, &status) {
            tracing::warn!("model status event: {e}");
        }
    }
}

/// Poll `/models` every 15 s while idle, and at once when woken; one request
/// per distinct server and model across open windows.
pub fn start_poller(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            let state = app.state::<ModelState>();
            let busy = state.doctor_window();
            let labels: Vec<String> = app.webview_windows().into_keys().collect();
            let mut done: HashMap<(String, String), ModelStatus> = HashMap::new();
            for label in labels {
                if busy.as_deref() == Some(label.as_str()) {
                    continue;
                }
                let loaded = load_for(&app, &label);
                let cfg = &loaded.settings.model;
                let key = (cfg.base_url.clone(), cfg.name.clone());
                let status = match done.get(&key) {
                    Some(s) => s.clone(),
                    None => {
                        let s =
                            doctor::poll(cfg, caps_path(&app, &label, &loaded).as_deref()).await;
                        done.insert(key, s.clone());
                        s
                    }
                };
                if state.doctor_window().as_deref() != Some(label.as_str()) {
                    publish(&app, &label, status);
                }
            }
            tokio::select! {
                () = tokio::time::sleep(doctor::POLL_INTERVAL) => {}
                () = state.wake.notified() => {}
            }
        }
    });
}

/// Watch the user `config.toml`: external edits reach every window's Settings
/// (merge dialog when a field is being edited) and the poller.
pub fn watch_user_config(app: &AppHandle) {
    let handle = app.clone();
    match qboot_core::fsio::watch_files(vec![user_path()], move |_| {
        broadcast_settings(&handle);
        handle.state::<ModelState>().wake.notify_one();
    }) {
        Ok(w) => *lock(&app.state::<ModelState>().config_watch) = Some(w),
        Err(e) => tracing::warn!("watching the user config: {e}"),
    }
}

/// Send each window its own settings view.
pub fn broadcast_settings(app: &AppHandle) {
    for label in app.webview_windows().into_keys() {
        settings_changed_for(app, &label);
    }
}

/// Give a project window's engine a model client built from its effective
/// configuration and Doctor's results (profile defaults until Doctor runs).
pub fn refresh_client(app: &AppHandle, label: &str) {
    let Some(engine) = app.state::<Projects>().engine(label) else {
        return;
    };
    let Some(schemas) = app.state::<ModelState>().schemas.clone() else {
        return;
    };
    let loaded = load_for(app, label);
    let cfg = loaded.settings.model.clone();
    let caps = caps_path(app, label, &loaded)
        .and_then(|p| qboot_core::capabilities::load(&p))
        .unwrap_or_else(|| qboot_model::Capabilities::for_profile(cfg.server));
    match qboot_model::Client::new(cfg, caps, schemas) {
        Ok(client) => {
            let client = if engine.read_only() {
                client
            } else {
                client.with_log_dir(engine.root().join(".qboot/log/calls"))
            };
            engine.set_model(Some(Arc::new(client)));
        }
        Err(e) => {
            tracing::warn!("model client for {label}: {e}");
            engine.set_model(None);
        }
    }
}

pub fn settings_changed_for(app: &AppHandle, label: &str) {
    refresh_client(app, label);
    let view = load_for(app, label).view();
    if let Err(e) = app.emit_to(label, EVENT_SETTINGS, &view) {
        tracing::warn!("settings event: {e}");
    }
    // The pill depends on the model settings too.
    app.state::<ModelState>().wake.notify_one();
}

#[tauri::command]
pub fn model_status(app: AppHandle, window: Window) -> ModelStatus {
    current_status(&app, window.label())
}

#[tauri::command]
pub fn settings_get(app: AppHandle, window: Window) -> SettingsView {
    load_for(&app, window.label()).view()
}

/// Validate and write one setting to the file that holds it for this window.
/// Nothing is written when invalid; the error lists the allowed values.
#[tauri::command]
pub fn settings_set(
    app: AppHandle,
    window: Window,
    key: String,
    value: SettingValue,
) -> Result<SettingsView, IpcError> {
    let loaded = load_for(&app, window.label());
    let target = loaded.target_for(&key).to_path_buf();
    let read_only = app
        .state::<Projects>()
        .engine(window.label())
        .is_some_and(|e| e.read_only());
    if read_only && !key.starts_with("ui.") {
        return Err(IpcError::new(
            "store.read_only",
            "this project is open read-only; its settings cannot be changed here",
        ));
    }
    config::set(&target, &key, &value).map_err(|e| IpcError::new(e.code(), e))?;
    broadcast_settings(&app);
    Ok(load_for(&app, window.label()).view())
}

/// Run Doctor, streaming each check to the calling window. A second run
/// cancels the first.
#[tauri::command]
pub async fn doctor_run(
    app: AppHandle,
    window: Window,
    state: State<'_, ModelState>,
) -> Result<DoctorReport, IpcError> {
    let label = window.label().to_string();
    let schemas = state
        .schemas
        .clone()
        .ok_or_else(|| IpcError::new("model.schema_load", "built-in schemas failed to load"))?;
    let cancel = CancellationToken::new();
    let run = state.runs.fetch_add(1, Ordering::Relaxed);
    if let Some((_, _, previous)) =
        lock(&state.doctor).replace((run, label.clone(), cancel.clone()))
    {
        previous.cancel();
    }
    let loaded = load_for(&app, &label);
    let cfg = loaded.settings.model.clone();
    let path = caps_path(&app, &label, &loaded)
        .ok_or_else(|| IpcError::new("config.io", "no home directory for capabilities"))?;
    publish(
        &app,
        &label,
        ModelStatus {
            health: Health::Busy,
            detail: "Doctor is running".into(),
            ..current_status(&app, &label)
        },
    );
    let progress = |check: DoctorCheck| {
        if let Err(e) = window.emit(EVENT_DOCTOR_CHECK, &check) {
            tracing::warn!("doctor event: {e}");
        }
    };
    let report = doctor::run(
        &cfg,
        &path,
        schemas,
        RetryPolicy::default(),
        &progress,
        cancel.clone(),
    )
    .await;
    {
        let mut slot = lock(&state.doctor);
        if slot.as_ref().is_some_and(|(id, _, _)| *id == run) {
            *slot = None;
        }
    }
    tracing::info!(passed = report.passed, server = %report.server, "doctor finished");
    refresh_client(&app, &label);
    state.wake.notify_one();
    if cancel.is_cancelled() {
        return Err(IpcError::new("model.cancelled", "Doctor was cancelled"));
    }
    Ok(report)
}

#[tauri::command]
pub fn doctor_cancel(state: State<'_, ModelState>) {
    if let Some((_, _, token)) = lock(&state.doctor).take() {
        token.cancel();
    }
    state.wake.notify_one();
}
