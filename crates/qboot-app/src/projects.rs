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
const RECENT_MAX: usize = 10;

pub struct ProjectWindow {
    pub engine: Engine,
    pub demo: bool,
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
        self.lock().remove(label);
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

#[tauri::command]
pub async fn project_run(
    window: Window,
    projects: State<'_, Projects>,
    command: Command,
) -> Result<Outcome, IpcError> {
    let engine = engine_for(&projects, window.label())?;
    engine.run(command).await.map_err(err)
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
