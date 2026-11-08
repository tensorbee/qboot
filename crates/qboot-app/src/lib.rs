//! qboot desktop app: a thin Tauri v2 shell over the qboot engine (spec/01 §1).
//! Windows, menus and IPC live here; domain logic lives in `qboot-core`.

pub mod extractor;
pub mod init;
pub mod ipc;
pub mod menu;
pub mod model;
pub mod notifications;
pub mod prefs;
pub mod projects;
pub mod windows;

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Instant;

use tauri::{AppHandle, Manager, RunEvent, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_plugin_opener::OpenerExt;

static APP: OnceLock<AppHandle> = OnceLock::new();
static LOG_GUARD: OnceLock<tracing_appender::non_blocking::WorkerGuard> = OnceLock::new();

pub fn run() {
    let _ = ipc::STARTED.set(Instant::now());
    init_logging();
    install_panic_hook();
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "qboot starting");

    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // A second launch focuses this process instead (spec/01 §5).
            let target = app
                .webview_windows()
                .into_values()
                .find(|w| w.is_focused().unwrap_or(false))
                .or_else(|| app.get_webview_window(windows::WELCOME))
                .or_else(|| app.webview_windows().into_values().next());
            match target {
                Some(w) => {
                    let _ = w.unminimize();
                    let _ = w.show();
                    let _ = w.set_focus();
                }
                None => log_err(windows::open_welcome(app)),
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .menu(menu::build)
        .on_menu_event(|app, event| match event.id().as_ref() {
            menu::OPEN_DEMO => {
                if let Err(e) = projects::open_demo(app) {
                    projects::notify_error(app, &e);
                }
            }
            menu::OPEN_LOG_FOLDER => log_err(open_log_folder(app)),
            menu::OPEN_FOLDER => projects::pick_and_open(app),
            menu::NEW_PROJECT => init::pick_and_start(app),
            other => {
                if let Some(path) = other.strip_prefix(menu::RECENT_PREFIX) {
                    if let Err(e) = projects::open_project(app, std::path::Path::new(path), false) {
                        projects::notify_error(app, &e);
                    }
                } else if projects::on_context_menu(app, other) {
                } else if let Some(action) = menu::action_for(other) {
                    ipc::emit_menu(app, action);
                }
            }
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { .. } => windows::save_geometry(window),
            WindowEvent::Destroyed => {
                // Dropping the engine stops its watcher and releases the lock.
                window
                    .app_handle()
                    .state::<projects::Projects>()
                    .remove(window.label());
            }
            WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
                // Dropping a folder onto a window opens it (spec/09 §5.1).
                let app = window.app_handle();
                if let Some(dir) = paths.iter().find(|p| p.is_dir())
                    && let Err(e) = projects::open_project(app, dir, false)
                {
                    projects::notify_error(app, &e);
                }
            }
            WindowEvent::Moved(_) | WindowEvent::Resized(_) => windows::save_geometry_soon(window),
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            ipc::boot,
            ipc::frontend_ready,
            ipc::open_demo,
            ipc::set_pane_widths,
            ipc::set_zoom,
            ipc::close_window,
            ipc::quit_app,
            ipc::open_log_folder,
            ipc::log_frontend,
            model::model_status,
            model::settings_get,
            model::settings_set,
            model::doctor_run,
            model::doctor_cancel,
            projects::project_run,
            projects::project_sources,
            projects::project_source,
            projects::project_source_path,
            projects::project_refresh_sources,
            projects::project_extract_source,
            projects::project_cancel_source_extraction,
            projects::project_calls,
            projects::project_call,
            projects::project_export_call,
            projects::project_export_diagrams,
            projects::project_view,
            projects::project_diagram,
            projects::project_document,
            projects::project_story,
            projects::project_open_in_editor,
            projects::project_reveal,
            projects::open_project_path,
            projects::open_folder,
            projects::choose_restoration,
            projects::restoration_supported,
            projects::refresh_restoration,
            projects::apply_restoration,
            projects::recent_projects,
            projects::remove_recent,
            projects::show_context_menu,
            init::new_project,
            init::init_start,
            init::intake_validate,
            init::init_project,
            init::init_check,
            init::init_check_cancel,
        ])
        .manage(extractor::State::load())
        .manage(model::ModelState::new())
        .manage(projects::Projects::default())
        .manage(init::InitState::default())
        .setup(|app| {
            let _ = APP.set(app.handle().clone());
            notifications::setup(app.handle())?;
            windows::open_welcome(app.handle())?;
            model::start_poller(app.handle().clone());
            model::watch_user_config(app.handle());
            test_hooks(app.handle());
            Ok(())
        })
        .build(tauri::generate_context!());

    let app = match result {
        Ok(app) => app,
        Err(e) => {
            tracing::error!("starting the app failed: {e}");
            eprintln!("qboot: {e}");
            std::process::exit(1);
        }
    };
    app.run(|app, event| match event {
        RunEvent::ExitRequested { code, api, .. } => {
            for w in app.webview_windows().values() {
                windows::save_geometry(&w.as_ref().window());
            }
            // macOS apps stay running when their last window closes (spec/10 §1).
            if cfg!(target_os = "macos") && code.is_none() {
                api.prevent_exit();
            }
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen {
            has_visible_windows: false,
            ..
        } => log_err(windows::open_welcome(app)),
        _ => {}
    });
}

fn log_err<E: std::fmt::Display>(r: Result<(), E>) {
    if let Err(e) = r {
        tracing::error!("{e}");
    }
}

pub fn log_dir() -> Option<PathBuf> {
    prefs::config_dir().map(|d| d.join("log"))
}

pub fn open_log_folder(app: &AppHandle) -> anyhow::Result<()> {
    let dir = log_dir().ok_or_else(|| anyhow::anyhow!("no home directory"))?;
    std::fs::create_dir_all(&dir)?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| anyhow::anyhow!("{e}"))
}

/// App-level log in `~/.config/qboot/log/` (spec/01 §7): daily files, 7 kept.
/// Project logs move to `.qboot/log/` when projects open (M3).
fn init_logging() {
    let Some(dir) = log_dir() else { return };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let Ok(appender) = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("qboot")
        .filename_suffix("log")
        .max_log_files(7)
        .build(&dir)
    else {
        return;
    };
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let _ = LOG_GUARD.set(guard);
    let filter = tracing_subscriber::EnvFilter::try_from_env("QBOOT_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(writer)
        .with_ansi(false)
        .try_init();
}

/// Log every panic with a backtrace and tell the user in a native dialog; the
/// windows stay open (spec/01 §4).
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        tracing::error!("panic: {info}\n{backtrace}");
        previous(info);
        if let Some(app) = APP.get() {
            let log = log_dir().map_or_else(String::new, |d| d.display().to_string());
            app.dialog()
                .message(format!(
                    "qboot hit an internal error. Your files are unchanged.\n\n{info}\n\nDetails are in the log: {log}"
                ))
                .title("qboot error")
                .kind(MessageDialogKind::Error)
                .show(|_| {});
            tracing::info!("panic dialog shown");
        }
    }));
}

/// Test hooks (debug builds only):
/// - `QBOOT_TEST_PANIC=1` panics in a background task shortly after start, to
///   check the hook logs it and the window survives;
/// - `QBOOT_TEST_OPEN_DEMO=1` opens the demo window at launch, to exercise the
///   real IPC path without clicking;
/// - `QBOOT_TEST_OPEN_PROJECT=<path>` opens a project at launch.
fn test_hooks(app: &AppHandle) {
    #[cfg(debug_assertions)]
    if std::env::var_os("QBOOT_TEST_OPEN_DEMO").is_some()
        && let Err(e) = projects::open_demo(app)
    {
        tracing::error!("{e:?}");
    }
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("QBOOT_TEST_OPEN_PROJECT")
        && let Err(e) = projects::open_project(app, std::path::Path::new(&path), false)
    {
        tracing::error!("{e:?}");
    }
    #[cfg(not(debug_assertions))]
    let _ = app;
    #[cfg(debug_assertions)]
    if std::env::var_os("QBOOT_TEST_PANIC").is_some() {
        tauri::async_runtime::spawn(async {
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            panic!("injected test panic (QBOOT_TEST_PANIC)");
        });
    }
}
