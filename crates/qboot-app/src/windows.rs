//! Window creation and geometry persistence (spec/09 §3.1, spec/10 §1).

use std::sync::atomic::{AtomicU64, Ordering};

use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder, Window,
};

use crate::ipc::WindowKind;
use crate::prefs::{self, Geometry};

pub const WELCOME: &str = "main";

pub const MIN_SIZE: (f64, f64) = (960.0, 600.0);
const WELCOME_SIZE: (f64, f64) = (960.0, 640.0);
const PROJECT_SIZE: (f64, f64) = (1440.0, 900.0);

pub fn kind(label: &str) -> WindowKind {
    if label.starts_with("project-") {
        WindowKind::Project
    } else {
        WindowKind::Welcome
    }
}

pub fn open_welcome(app: &AppHandle) -> tauri::Result<()> {
    open(app, WELCOME, "qboot", WELCOME_SIZE)
}

pub fn open_project_window(app: &AppHandle, label: &str, title: &str) -> tauri::Result<()> {
    open(app, label, title, PROJECT_SIZE)
}

pub fn focus(app: &AppHandle, label: &str) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window(label) {
        w.unminimize()?;
        w.show()?;
        w.set_focus()?;
    }
    Ok(())
}

/// Create the window, or focus it if it is already open (one window per
/// project, spec/10 §1). Windows start hidden and are shown by the front end's
/// first frame so there is no flash of an empty webview.
fn open(app: &AppHandle, label: &str, title: &str, size: (f64, f64)) -> tauri::Result<()> {
    if let Some(existing) = app.get_webview_window(label) {
        existing.unminimize()?;
        existing.show()?;
        return existing.set_focus();
    }
    let saved = prefs::load().windows.get(label).copied();
    let (w, h) = saved.map_or(size, |g| (f64::from(g.width), f64::from(g.height)));
    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(w.max(MIN_SIZE.0), h.max(MIN_SIZE.1))
        .min_inner_size(MIN_SIZE.0, MIN_SIZE.1)
        .background_color(tauri::window::Color(0x0F, 0x0F, 0x11, 0xFF))
        .visible(false);
    match saved {
        Some(g) => builder = builder.position(f64::from(g.x), f64::from(g.y)),
        None => builder = builder.center(),
    }
    #[cfg(target_os = "macos")]
    {
        builder = builder
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true)
            .traffic_light_position(LogicalPosition::new(18.0, 26.0));
    }
    let window = builder.build()?;
    if saved.is_some_and(|g| g.maximized) {
        window.maximize()?;
    }
    // Safety net: show the window even if the front end never reports a frame.
    let fallback = window.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        if !fallback.is_visible().unwrap_or(true) {
            tracing::warn!(
                "{}: no first frame after 3 s; showing anyway",
                fallback.label()
            );
            let _ = fallback.show();
        }
    });
    Ok(())
}

/// Logical geometry of a window, for `ui.toml`.
pub fn geometry(window: &Window) -> Option<Geometry> {
    let scale = window.scale_factor().ok()?;
    let pos: LogicalPosition<f64> = window.outer_position().ok()?.to_logical(scale);
    let size: LogicalSize<f64> = window.inner_size().ok()?.to_logical(scale);
    Some(Geometry {
        x: pos.x.round() as i32,
        y: pos.y.round() as i32,
        width: size.width.round() as u32,
        height: size.height.round() as u32,
        maximized: window.is_maximized().unwrap_or(false),
    })
}

/// Save geometry 500 ms after the last move/resize, so a crash or kill keeps
/// the layout without writing on every frame of a drag.
pub fn save_geometry_soon(window: &Window) {
    static GENERATION: AtomicU64 = AtomicU64::new(0);
    let generation = GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
    let window = window.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        if GENERATION.load(Ordering::Relaxed) == generation {
            save_geometry(&window);
        }
    });
}

pub fn save_geometry(window: &Window) {
    let Some(g) = geometry(window) else { return };
    let label = window.label().to_string();
    if let Err(e) = prefs::update(|p| {
        // Keep the restored size when maximised so un-maximising goes back to it.
        let entry = p.windows.entry(label).or_insert(g);
        if g.maximized {
            entry.maximized = true;
        } else {
            *entry = g;
        }
    }) {
        tracing::warn!("saving window geometry: {e}");
    }
}
