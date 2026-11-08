//! Project windows (spec/01 §3.2, §5): one window and one `Engine` per
//! project. Handlers call the engine and forward its events; no domain logic.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use qboot_core::engine::{Command, Engine, Event, Outcome};
use qboot_core::project::{FileView, ProjectPeek, editor_argv, peek, safe_join};
use qboot_core::{ProjectSnapshot, ProjectView};
use serde::{Deserialize, Serialize};
use tauri::menu::{ContextMenu, Menu, MenuItem};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow, Window};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tokio::sync::broadcast::error::RecvError;
use ts_rs::TS;

use crate::ipc::IpcError;
use crate::{model, prefs, windows};

pub const EVENT_ENGINE: &str = "engine";
pub const EVENT_SNAPSHOT: &str = "snapshot";
pub const EVENT_COPY: &str = "copy_text";
pub const EVENT_SOURCE_SERVICE: &str = "source_service_changed";
const RECENT_MAX: usize = 10;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod source_job_tests {
    use super::*;
    #[test]
    fn source_jobs_are_window_scoped_cancelled_on_close_and_cleared_only_by_their_owner() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        qboot_testkit::sprint0::write_project(a.path()).unwrap();
        qboot_testkit::sprint0::write_project(b.path()).unwrap();
        let projects = Projects::default();
        for (label, root) in [("a", a.path()), ("b", b.path())] {
            projects.lock().insert(
                label.into(),
                ProjectWindow {
                    engine: Engine::open(root, true).unwrap(),
                    demo: false,
                    source_job: None,
                },
            );
        }
        let (_, id, token_a) = projects.begin_source_job("a").unwrap();
        let (_, _, token_b) = projects.begin_source_job("b").unwrap();
        assert!(projects.begin_source_job("a").is_err());
        projects.cancel_source_job("a").unwrap();
        assert!(token_a.is_cancelled());
        assert!(!token_b.is_cancelled());
        projects.finish_source_job("a", "another job");
        assert!(projects.source_job_running("a"));
        projects.finish_source_job("a", &id);
        assert!(!projects.source_job_running("a"));
        projects.remove("b");
        assert!(token_b.is_cancelled());
        assert!(!projects.source_job_running("b"));
        assert!(projects.begin_source_job("b").is_err());
        assert!(projects.cancel_source_job("unknown").is_err());
    }
}

pub struct ProjectWindow {
    pub engine: Engine,
    pub demo: bool,
    source_job: Option<(String, tokio_util::sync::CancellationToken)>,
}

#[derive(Default)]
pub struct Projects {
    windows: Mutex<HashMap<String, ProjectWindow>>,
}

impl Projects {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, ProjectWindow>> {
        self.windows.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn engine(&self, label: &str) -> Option<Engine> {
        self.lock().get(label).map(|w| w.engine.clone())
    }

    pub fn is_demo(&self, label: &str) -> bool {
        self.lock().get(label).is_some_and(|w| w.demo)
    }

    pub fn remove(&self, label: &str) {
        if let Some(window) = self.lock().remove(label)
            && let Some((_, token)) = window.source_job
        {
            token.cancel();
        }
    }

    fn begin_source_job(
        &self,
        label: &str,
    ) -> Result<(Engine, String, tokio_util::sync::CancellationToken), IpcError> {
        let mut windows = self.lock();
        let window = windows
            .get_mut(label)
            .ok_or_else(|| IpcError::new("app.no_project", "this window has no project"))?;
        if window.source_job.is_some() {
            return Err(IpcError::new(
                "app.source_busy",
                "another document extraction is running",
            ));
        }
        let id = qboot_model::CallId::new().0;
        let token = tokio_util::sync::CancellationToken::new();
        window.source_job = Some((id.clone(), token.clone()));
        Ok((window.engine.clone(), id, token))
    }
    fn finish_source_job(&self, label: &str, id: &str) {
        if let Some(window) = self.lock().get_mut(label)
            && window
                .source_job
                .as_ref()
                .is_some_and(|(current, _)| current == id)
        {
            window.source_job = None;
        }
    }
    fn cancel_source_job(&self, label: &str) -> Result<(), IpcError> {
        let windows = self.lock();
        let window = windows
            .get(label)
            .ok_or_else(|| IpcError::new("app.no_project", "this window has no project"))?;
        if let Some((_, token)) = &window.source_job {
            token.cancel();
        }
        Ok(())
    }
    fn source_job_running(&self, label: &str) -> bool {
        self.lock()
            .get(label)
            .is_some_and(|window| window.source_job.is_some())
    }

    /// The window already showing `root`, if any.
    fn label_of(&self, root: &Path) -> Option<String> {
        self.lock()
            .iter()
            .find(|(_, w)| w.engine.root() == root)
            .map(|(l, _)| l.clone())
    }
}

/// Window label for a project: stable per path, so geometry is restored per
/// project (spec/09 §3.1).
pub fn label_for(root: &Path) -> String {
    let h = qboot_core::hash::sha256_hex(root.to_string_lossy().as_bytes());
    format!("project-{}", &h[..12])
}

fn err(e: qboot_core::error::CoreError) -> IpcError {
    IpcError::new(e.code(), &e)
}

/// Open `path` in its own window, or focus the window already showing it.
pub fn open_project(app: &AppHandle, path: &Path, demo: bool) -> Result<(), IpcError> {
    let root = path
        .canonicalize()
        .map_err(|e| IpcError::new("store.io", format!("{}: {e}", path.display())))?;
    let projects = app.state::<Projects>();
    if let Some(label) = projects.label_of(&root) {
        return windows::focus(app, &label).map_err(|e| IpcError::new("app.window", e));
    }
    if !demo && !qboot_core::project::is_project(&root) {
        // "Create a project here" (spec/09 §5.1): the Welcome window offers init.
        let _ = app.emit_to(windows::WELCOME, "offer_init", root.display().to_string());
        let _ = windows::open_welcome(app);
        return Err(IpcError::new(
            "store.not_a_project",
            format!("{} is not a qboot project", root.display()),
        ));
    }
    let engine = Engine::open(&root, demo).map_err(err)?;
    if let Err(e) = engine.watch() {
        tracing::warn!("watching {}: {e}", root.display());
    }
    let label = label_for(&root);
    let name = engine.snapshot().name;
    projects.lock().insert(
        label.clone(),
        ProjectWindow {
            engine: engine.clone(),
            demo,
            source_job: None,
        },
    );
    let title = if demo {
        format!("{name} — qboot demo")
    } else if engine.read_only() {
        format!("{name} — read-only — qboot")
    } else {
        format!("{name} — qboot")
    };
    model::refresh_client(app, &label);
    if let Err(e) = windows::open_project_window(app, &label, &title) {
        projects.remove(&label);
        return Err(IpcError::new("app.window", e));
    }
    forward(app.clone(), label, &engine);
    if !demo {
        add_recent(&root);
        crate::menu::refresh(app);
    }
    tracing::info!(root = %root.display(), read_only = engine.read_only(), "project opened");
    Ok(())
}

/// Forward engine events to the window, followed by a fresh snapshot once a
/// burst of events has been drained (spec/01 §3.2).
fn forward(app: AppHandle, label: String, engine: &Engine) {
    let mut rx = engine.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            let first = rx.recv().await;
            let mut batch = Vec::new();
            match first {
                Ok(e) => batch.push(e),
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return,
            }
            // Coalesce whatever arrives in the next 16 ms into one snapshot.
            tokio::time::sleep(std::time::Duration::from_millis(16)).await;
            while let Ok(e) = rx.try_recv() {
                batch.push(e);
            }
            let Some(engine) = app.state::<Projects>().engine(&label) else {
                return;
            };
            let Some(window) = app.get_webview_window(&label) else {
                return;
            };
            let mut settings_touched = false;
            for e in &batch {
                if let Event::Model {
                    activity: qboot_core::conduct::ModelActivity::Finished { elapsed_ms, .. },
                } = e
                    && *elapsed_ms > 10_000
                {
                    let snapshot = engine.snapshot();
                    let screen = snapshot
                        .current_layer()
                        .map(crate::notifications::NotificationScreen::from)
                        .unwrap_or(crate::notifications::NotificationScreen::Sprint0);
                    crate::notifications::post(
                        &app,
                        &label,
                        screen,
                        "Model call finished",
                        &format!("{} · open qboot to inspect the result", snapshot.name),
                    );
                }
                match e {
                    Event::StateChanged { layer, from, to } => {
                        tracing::info!(window = %label, %layer, ?from, ?to, "layer moved");
                    }
                    Event::FileChanged { path, origin } => {
                        tracing::info!(window = %label, %path, ?origin, "file changed");
                    }
                    _ => {}
                }
                if let Event::FileChanged { path, .. } = e
                    && path == qboot_core::project::CONFIG
                {
                    settings_touched = true;
                }
                if let Err(err) = window.emit(EVENT_ENGINE, e) {
                    tracing::warn!("engine event: {err}");
                }
            }
            let view = ProjectView::from(engine.snapshot());
            if let Err(err) = window.emit(EVENT_SNAPSHOT, &view) {
                tracing::warn!("snapshot event: {err}");
            }
            if settings_touched {
                model::settings_changed_for(&app, &label);
            }
        }
    });
}

fn add_recent(root: &Path) {
    let path = root.display().to_string();
    if let Err(e) = prefs::update(|p| {
        p.recent.retain(|r| *r != path);
        p.recent.insert(0, path.clone());
        p.recent.truncate(RECENT_MAX);
    }) {
        tracing::warn!("saving recent projects: {e}");
    }
}

pub fn recent() -> Vec<ProjectPeek> {
    prefs::load()
        .recent
        .iter()
        .map(|p| peek(&PathBuf::from(p)))
        .collect()
}

/// Write the demo project to a fresh temp folder and open it read-only.
pub fn open_demo(app: &AppHandle) -> Result<(), IpcError> {
    let dir = std::env::temp_dir()
        .join(format!("qboot-demo-{}", env!("CARGO_PKG_VERSION")))
        .join(qboot_testkit::demo::NAME);
    if let Some(label) = app
        .state::<Projects>()
        .label_of(&dir.canonicalize().unwrap_or(dir.clone()))
    {
        return windows::focus(app, &label).map_err(|e| IpcError::new("app.window", e));
    }
    qboot_testkit::demo::write_demo(&dir).map_err(|e| IpcError::new("store.io", e))?;
    open_project(app, &dir, true)
}

pub fn snapshot_for(app: &AppHandle, label: &str) -> Option<(ProjectSnapshot, bool, bool)> {
    let projects = app.state::<Projects>();
    let engine = projects.engine(label)?;
    Some((
        engine.snapshot(),
        engine.read_only(),
        projects.is_demo(label),
    ))
}

fn engine_for(projects: &Projects, window: &str) -> Result<Engine, IpcError> {
    projects
        .engine(window)
        .ok_or_else(|| IpcError::new("app.no_project", "this window has no project"))
}

// ── commands ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SourceServiceView {
    pub sources: qboot_core::engine::source_views::DocumentSources,
    pub worker_available: bool,
    pub worker_problem: Option<String>,
    pub extraction_running: bool,
}

#[tauri::command]
pub async fn project_sources(
    window: Window,
    projects: State<'_, Projects>,
    extractor: State<'_, crate::extractor::State>,
    cursor: Option<qboot_core::engine::source_views::SourceCursor>,
) -> Result<SourceServiceView, IpcError> {
    let engine = engine_for(&projects, window.label())?;
    let worker_problem = extractor.worker().err().map(|e| e.to_string());
    let sources = tokio::task::spawn_blocking(move || engine.document_sources(cursor))
        .await
        .map_err(|e| IpcError::new("app.sources", e))?
        .map_err(err)?;
    Ok(SourceServiceView {
        sources,
        worker_available: worker_problem.is_none(),
        worker_problem,
        extraction_running: projects.source_job_running(window.label()),
    })
}

#[tauri::command]
pub async fn project_source(
    window: Window,
    projects: State<'_, Projects>,
    selection: qboot_core::engine::source_views::SourceSelection,
    before: Option<u64>,
) -> Result<qboot_core::engine::source_views::DocumentSource, IpcError> {
    let engine = engine_for(&projects, window.label())?;
    tokio::task::spawn_blocking(move || engine.document_source(selection, before))
        .await
        .map_err(|e| IpcError::new("app.sources", e))?
        .map_err(err)
}

#[tauri::command]
pub async fn project_source_path(
    window: Window,
    projects: State<'_, Projects>,
    path: String,
) -> Result<qboot_core::engine::source_views::DocumentSource, IpcError> {
    let engine = engine_for(&projects, window.label())?;
    tokio::task::spawn_blocking(move || engine.document_source_path(&path))
        .await
        .map_err(|e| IpcError::new("app.sources", e))?
        .map_err(err)
}

#[tauri::command]
pub async fn project_refresh_sources(
    window: Window,
    projects: State<'_, Projects>,
) -> Result<(), IpcError> {
    let engine = engine_for(&projects, window.label())?;
    tokio::task::spawn_blocking(move || engine.refresh_document_inventory().map(|_| ()))
        .await
        .map_err(|e| IpcError::new("app.sources", e))?
        .map_err(err)
}

struct SourceJobGuard {
    app: AppHandle,
    label: String,
    id: String,
    token: tokio_util::sync::CancellationToken,
}
impl Drop for SourceJobGuard {
    fn drop(&mut self) {
        self.token.cancel();
        self.app
            .state::<Projects>()
            .finish_source_job(&self.label, &self.id);
        let _ = self.app.emit_to(&self.label, EVENT_SOURCE_SERVICE, ());
    }
}

#[tauri::command]
pub async fn project_extract_source(
    app: AppHandle,
    window: Window,
    projects: State<'_, Projects>,
    selection: qboot_core::engine::source_views::SourceSelection,
) -> Result<(), IpcError> {
    let (engine, id, token) = projects.begin_source_job(window.label())?;
    let _guard = SourceJobGuard {
        app: app.clone(),
        label: window.label().into(),
        id,
        token: token.clone(),
    };
    let _ = app.emit_to(window.label(), EVENT_SOURCE_SERVICE, ());
    let worker = app
        .state::<crate::extractor::State>()
        .worker()
        .map_err(err)?;
    engine
        .extract_selected_document(
            &selection,
            &worker,
            &qboot_core::knowledge::extractor::Policy::default(),
            token,
        )
        .await
        .map(|_| ())
        .map_err(err)
}

#[tauri::command]
pub fn project_cancel_source_extraction(
    window: Window,
    projects: State<'_, Projects>,
) -> Result<(), IpcError> {
    projects.cancel_source_job(window.label())
}

#[tauri::command]
pub fn project_calls(
    window: Window,
    projects: State<'_, Projects>,
) -> Result<qboot_core::calls::CallList, IpcError> {
    engine_for(&projects, window.label())?.calls().map_err(err)
}

#[tauri::command]
pub fn project_call(
    window: Window,
    projects: State<'_, Projects>,
    file: String,
) -> Result<qboot_core::calls::CallDetail, IpcError> {
    engine_for(&projects, window.label())?
        .call(&file)
        .map_err(err)
}

#[tauri::command]
pub async fn project_export_call(
    app: AppHandle,
    window: Window,
    projects: State<'_, Projects>,
    file: String,
) -> Result<Option<String>, IpcError> {
    let engine = engine_for(&projects, window.label())?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Export call as a test scenario")
        .pick_folder(move |folder| {
            let _ = tx.send(folder.and_then(|f| f.into_path().ok()));
        });
    let destination = rx.await.map_err(|e| IpcError::new("app.dialog", e))?;
    let Some(destination) = destination else {
        return Ok(None);
    };
    tokio::task::spawn_blocking(move || {
        engine
            .export_call(&file, &destination)
            .map(Some)
            .map_err(err)
    })
    .await
    .map_err(|e| IpcError::new("app.export", e))?
}

#[tauri::command]
pub async fn project_run(
    app: AppHandle,
    window: Window,
    projects: State<'_, Projects>,
    command: Command,
) -> Result<Outcome, IpcError> {
    let engine = engine_for(&projects, window.label())?;
    let result = engine.run(command).await.map_err(err);
    if let Ok(outcome) = &result {
        let reports = match outcome {
            Outcome::Checked { reports, .. } | Outcome::ApprovalCheck { reports, .. } => {
                Some(reports)
            }
            _ => None,
        };
        if let Some(reports) = reports {
            let passed = reports.iter().all(|r| r.passed);
            crate::notifications::post(
                &app,
                window.label(),
                crate::notifications::NotificationScreen::Home,
                "Checks finished",
                if passed {
                    "All required checks passed."
                } else {
                    "Some checks need attention. Open qboot to inspect the gate report."
                },
            );
        }
    }
    result
}

#[tauri::command]
pub async fn project_export_diagrams(
    app: AppHandle,
    window: Window,
    projects: State<'_, Projects>,
) -> Result<Option<qboot_core::export::DiagramExport>, IpcError> {
    let engine = engine_for(&projects, window.label())?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Export diagrams as text, DOT and Mermaid")
        .pick_folder(move |folder| {
            let _ = tx.send(folder.and_then(|f| f.into_path().ok()));
        });
    let destination = rx.await.map_err(|e| IpcError::new("app.dialog", e))?;
    let Some(destination) = destination else {
        return Ok(None);
    };
    tokio::task::spawn_blocking(move || engine.export_diagrams(&destination).map(Some).map_err(err))
        .await
        .map_err(|e| IpcError::new("app.export", e))?
}

#[tauri::command]
pub fn project_diagram(
    window: Window,
    projects: State<'_, Projects>,
    layer: qboot_core::Layer,
    name: String,
) -> Result<qboot_core::playback::DiagramView, IpcError> {
    engine_for(&projects, window.label())?
        .diagram(layer, &name)
        .map_err(err)
}

#[tauri::command]
pub fn project_document(
    window: Window,
    projects: State<'_, Projects>,
    path: String,
) -> Result<qboot_core::drafting::DocumentView, IpcError> {
    engine_for(&projects, window.label())?
        .document(&path)
        .map_err(err)
}

#[tauri::command]
pub fn project_view(
    window: Window,
    projects: State<'_, Projects>,
    path: String,
) -> Result<FileView, IpcError> {
    engine_for(&projects, window.label())?
        .view(&path)
        .map_err(err)
}

/// Open a project file in the user's editor (spec/10 §4): `[ui].editor` when
/// set, else the OS default application.
#[tauri::command]
pub fn project_open_in_editor(
    app: AppHandle,
    window: Window,
    projects: State<'_, Projects>,
    path: String,
    line: Option<u32>,
) -> Result<(), IpcError> {
    let engine = engine_for(&projects, window.label())?;
    let abs = safe_join(engine.root(), &path).map_err(err)?;
    open_in_editor(&app, &abs, line.unwrap_or(1))
}

pub fn open_in_editor(app: &AppHandle, abs: &Path, line: u32) -> Result<(), IpcError> {
    let template = model::load().settings.ui.editor;
    let file = abs.display().to_string();
    match editor_argv(&template, &file, line) {
        Some(argv) => {
            let (program, args) = argv
                .split_first()
                .ok_or_else(|| IpcError::new("app.editor", "empty editor command"))?;
            std::process::Command::new(program)
                .args(args)
                .spawn()
                .map(|_| ())
                .map_err(|e| {
                    IpcError::new(
                        "app.editor",
                        format!("could not run `{program}`: {e}. Check Settings › Editor."),
                    )
                })
        }
        None => app
            .opener()
            .open_path(file, None::<&str>)
            .map_err(|e| IpcError::new("app.opener", e)),
    }
}

/// Reveal a project file (or the project folder) in Finder / the file manager.
#[tauri::command]
pub fn project_reveal(
    app: AppHandle,
    window: Window,
    projects: State<'_, Projects>,
    path: Option<String>,
) -> Result<(), IpcError> {
    let engine = engine_for(&projects, window.label())?;
    let abs = match path {
        Some(p) => safe_join(engine.root(), &p).map_err(err)?,
        None => engine.root().to_path_buf(),
    };
    app.opener()
        .reveal_item_in_dir(abs)
        .map_err(|e| IpcError::new("app.opener", e))
}

#[tauri::command]
pub fn open_project_path(app: AppHandle, path: String) -> Result<(), IpcError> {
    open_project(&app, Path::new(&path), false)
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RestorationSelection {
    pub path: String,
    pub preview: qboot_core::restoration::Preview,
}

#[tauri::command]
pub fn restoration_supported() -> bool {
    qboot_core::restoration::supported()
}

#[tauri::command]
pub async fn choose_restoration(app: AppHandle) -> Result<Option<RestorationSelection>, IpcError> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Restore a copied qboot project")
        .pick_folder(move |folder| {
            let _ = tx.send(folder.and_then(|f| f.into_path().ok()));
        });
    let Some(path) = rx.await.map_err(|e| IpcError::new("app.dialog", e))? else {
        return Ok(None);
    };
    tokio::task::spawn_blocking(move || {
        let path = path
            .canonicalize()
            .map_err(|e| IpcError::new("app.path", e))?;
        let preview = Engine::preview_restoration(&path).map_err(err)?;
        Ok(Some(RestorationSelection {
            path: path.to_string_lossy().into_owned(),
            preview,
        }))
    })
    .await
    .map_err(|e| IpcError::new("app.restoration", e))?
}

#[tauri::command]
pub async fn refresh_restoration(path: String) -> Result<RestorationSelection, IpcError> {
    tokio::task::spawn_blocking(move || {
        let path = PathBuf::from(path)
            .canonicalize()
            .map_err(|e| IpcError::new("app.path", e))?;
        let preview = Engine::preview_restoration(&path).map_err(err)?;
        Ok(RestorationSelection {
            path: path.to_string_lossy().into_owned(),
            preview,
        })
    })
    .await
    .map_err(|e| IpcError::new("app.restoration", e))?
}

#[tauri::command]
pub async fn apply_restoration(path: String, preview_id: String) -> Result<(), IpcError> {
    tokio::task::spawn_blocking(move || {
        Engine::apply_restoration(Path::new(&path), &preview_id).map_err(err)
    })
    .await
    .map_err(|e| IpcError::new("app.restoration", e))?
}

/// File › Open Folder… (⌘O): native folder picker, then open.
#[tauri::command]
pub fn open_folder(app: AppHandle) {
    pick_and_open(&app);
}

pub fn pick_and_open(app: &AppHandle) {
    let handle = app.clone();
    app.dialog()
        .file()
        .set_title("Open a qboot project")
        .pick_folder(move |folder| {
            let Some(folder) = folder.and_then(|f| f.into_path().ok()) else {
                return;
            };
            if let Err(e) = open_project(&handle, &folder, false) {
                notify_error(&handle, &e);
            }
        });
}

/// Show an error in the focused window as a toast.
pub fn notify_error(app: &AppHandle, e: &IpcError) {
    let target = app
        .webview_windows()
        .into_values()
        .find(|w| w.is_focused().unwrap_or(false))
        .or_else(|| app.get_webview_window(windows::WELCOME));
    if let Some(w) = target {
        let _ = w.emit("app_error", e);
    }
}

#[tauri::command]
pub fn recent_projects() -> Vec<ProjectPeek> {
    recent()
}

#[tauri::command]
pub fn remove_recent(app: AppHandle, path: String) -> Result<Vec<ProjectPeek>, IpcError> {
    prefs::update(|p| p.recent.retain(|r| *r != path))
        .map_err(|e| IpcError::new("app.prefs", e))?;
    crate::menu::refresh(&app);
    let _ = app.emit("recent_changed", recent());
    Ok(recent())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ContextTarget {
    /// A row of the Welcome window's recent list (absolute path).
    Recent,
    /// A file in the Files sidebar (project-relative path).
    File,
}

/// Native context menu (spec/09 §6) for a recent project or a project file.
#[tauri::command]
pub fn show_context_menu(
    app: AppHandle,
    window: WebviewWindow,
    target: ContextTarget,
    path: String,
) -> Result<(), IpcError> {
    let w = |e: tauri::Error| IpcError::new("app.menu", e);
    let enc = |action: &str| format!("ctx:{action}:{path}");
    let menu = match target {
        ContextTarget::Recent => Menu::with_items(
            &app,
            &[
                &MenuItem::with_id(&app, enc("open"), "Open", true, None::<&str>).map_err(w)?,
                &MenuItem::with_id(&app, enc("reveal"), "Reveal in Finder", true, None::<&str>)
                    .map_err(w)?,
                &MenuItem::with_id(&app, enc("forget"), "Remove from List", true, None::<&str>)
                    .map_err(w)?,
            ],
        ),
        ContextTarget::File => Menu::with_items(
            &app,
            &[
                &MenuItem::with_id(&app, enc("edit"), "Open in Editor", true, None::<&str>)
                    .map_err(w)?,
                &MenuItem::with_id(
                    &app,
                    enc("reveal-file"),
                    "Reveal in Finder",
                    true,
                    None::<&str>,
                )
                .map_err(w)?,
                &MenuItem::with_id(&app, enc("copy"), "Copy Path", true, None::<&str>)
                    .map_err(w)?,
            ],
        ),
    }
    .map_err(w)?;
    menu.popup(window.as_ref().window()).map_err(w)
}

/// Handle a `ctx:<action>:<path>` menu id. Returns false if not ours.
pub fn on_context_menu(app: &AppHandle, id: &str) -> bool {
    let Some(rest) = id.strip_prefix("ctx:") else {
        return false;
    };
    let Some((action, path)) = rest.split_once(':') else {
        return true;
    };
    let focused = app
        .webview_windows()
        .into_values()
        .find(|w| w.is_focused().unwrap_or(false));
    let result = match action {
        "open" => open_project(app, Path::new(path), false),
        "reveal" => app
            .opener()
            .reveal_item_in_dir(path)
            .map_err(|e| IpcError::new("app.opener", e)),
        "forget" => remove_recent(app.clone(), path.to_string()).map(|_| ()),
        "edit" | "reveal-file" | "copy" => {
            let Some(window) = focused else { return true };
            let Some(engine) = app.state::<Projects>().engine(window.label()) else {
                return true;
            };
            match (action, safe_join(engine.root(), path)) {
                (_, Err(e)) => Err(err(e)),
                ("edit", Ok(abs)) => open_in_editor(app, &abs, 1),
                ("reveal-file", Ok(abs)) => app
                    .opener()
                    .reveal_item_in_dir(abs)
                    .map_err(|e| IpcError::new("app.opener", e)),
                (_, Ok(abs)) => window
                    .emit(EVENT_COPY, abs.display().to_string())
                    .map_err(|e| IpcError::new("app.window", e)),
            }
        }
        _ => Ok(()),
    };
    if let Err(e) = result {
        notify_error(app, &e);
    }
    true
}

#[tauri::command]
pub fn project_story(
    window: Window,
    projects: State<'_, Projects>,
    id: String,
) -> Result<qboot_core::planning::StoryView, IpcError> {
    engine_for(&projects, window.label())?
        .story(&id)
        .map_err(err)
}
