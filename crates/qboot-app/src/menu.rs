//! Native menu bar (spec/10 §2). Only items that work exist (CLAUDE.md rule 4).

use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Runtime};

use crate::ipc::MenuAction;

pub const OPEN_DEMO: &str = "open_demo";
pub const OPEN_LOG_FOLDER: &str = "open_log_folder";
pub const OPEN_FOLDER: &str = "open_folder";
pub const NEW_PROJECT: &str = "new_project";
/// `recent:<path>` items of File › Open Recent.
pub const RECENT_PREFIX: &str = "recent:";

fn id(action: MenuAction) -> &'static str {
    match action {
        MenuAction::CommandPalette => "command_palette",
        MenuAction::ToggleSidebar => "toggle_sidebar",
        MenuAction::ToggleInspector => "toggle_inspector",
        MenuAction::ToggleTheme => "toggle_theme",
        MenuAction::ZoomIn => "zoom_in",
        MenuAction::ZoomOut => "zoom_out",
        MenuAction::ZoomReset => "zoom_reset",
        MenuAction::KeyboardShortcuts => "keyboard_shortcuts",
        MenuAction::Doctor => "doctor",
        MenuAction::Calls => "calls",
        MenuAction::ExportDiagrams => "export_diagrams",
        MenuAction::Settings => "settings",
        MenuAction::OpenInEditor => "open_in_editor",
        MenuAction::RevealInFinder => "reveal_in_finder",
        MenuAction::ReloadFiles => "reload_files",
        MenuAction::CheckGates => "check_gates",
        MenuAction::Recheck => "recheck",
        MenuAction::StartLayer => "start_layer",
        MenuAction::RunRound => "run_round",
        MenuAction::AnalyseAnswers => "analyse_answers",
        MenuAction::CloseInterview => "close_interview",
        MenuAction::Playback => "playback",
        MenuAction::Redraw => "redraw",
        MenuAction::Draft => "draft",
        MenuAction::Approve => "approve",
        MenuAction::CancelCall => "cancel_call",
        MenuAction::Quit => "quit",
        MenuAction::CloseWindow => "close_window",
    }
}

const ACTIONS: [MenuAction; 28] = [
    MenuAction::CommandPalette,
    MenuAction::ToggleSidebar,
    MenuAction::ToggleInspector,
    MenuAction::ToggleTheme,
    MenuAction::ZoomIn,
    MenuAction::ZoomOut,
    MenuAction::ZoomReset,
    MenuAction::KeyboardShortcuts,
    MenuAction::Doctor,
    MenuAction::Calls,
    MenuAction::ExportDiagrams,
    MenuAction::Settings,
    MenuAction::OpenInEditor,
    MenuAction::RevealInFinder,
    MenuAction::ReloadFiles,
    MenuAction::CheckGates,
    MenuAction::Recheck,
    MenuAction::StartLayer,
    MenuAction::RunRound,
    MenuAction::AnalyseAnswers,
    MenuAction::CloseInterview,
    MenuAction::Playback,
    MenuAction::Redraw,
    MenuAction::Draft,
    MenuAction::Approve,
    MenuAction::CancelCall,
    MenuAction::Quit,
    MenuAction::CloseWindow,
];

pub fn action_for(menu_id: &str) -> Option<MenuAction> {
    ACTIONS.into_iter().find(|&a| id(a) == menu_id)
}

pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let item = |action: MenuAction, text: &str, accel: Option<&str>| {
        MenuItem::with_id(app, id(action), text, true, accel)
    };
    let about = AboutMetadata {
        name: Some("qboot".into()),
        version: Some(env!("CARGO_PKG_VERSION").into()),
        comments: Some("Design-first bootstrapping for local models".into()),
        copyright: Some("© TensorBee".into()),
        ..AboutMetadata::default()
    };

    let app_menu = Submenu::with_items(
        app,
        "qboot",
        true,
        &[
            &PredefinedMenuItem::about(app, Some("About qboot"), Some(about))?,
            &PredefinedMenuItem::separator(app)?,
            &item(MenuAction::Settings, "Settings…", Some("CmdOrCtrl+Comma"))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &item(MenuAction::Quit, "Quit qboot", Some("CmdOrCtrl+Q"))?,
        ],
    )?;
    let recent = crate::projects::recent();
    let recent_items: Vec<MenuItem<R>> = recent
        .iter()
        .filter(|p| !p.missing)
        .map(|p| {
            MenuItem::with_id(
                app,
                format!("{RECENT_PREFIX}{}", p.path),
                format!("{} — {}", p.name, p.path),
                true,
                None::<&str>,
            )
        })
        .collect::<tauri::Result<_>>()?;
    let recent_refs: Vec<&dyn tauri::menu::IsMenuItem<R>> = recent_items
        .iter()
        .map(|i| i as &dyn tauri::menu::IsMenuItem<R>)
        .collect();
    // An empty submenu would be a dead item (CLAUDE.md rule 4): disable it.
    let open_recent =
        Submenu::with_items(app, "Open Recent", !recent_refs.is_empty(), &recent_refs)?;
    let file = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &MenuItem::with_id(app, NEW_PROJECT, "New Project…", true, Some("CmdOrCtrl+N"))?,
            &MenuItem::with_id(app, OPEN_FOLDER, "Open Folder…", true, Some("CmdOrCtrl+O"))?,
            &open_recent,
            &item(MenuAction::ExportDiagrams, "Export Diagrams…", None)?,
            &PredefinedMenuItem::separator(app)?,
            &item(MenuAction::CloseWindow, "Close Window", Some("CmdOrCtrl+W"))?,
            &PredefinedMenuItem::separator(app)?,
            &item(
                MenuAction::OpenInEditor,
                "Open in Editor",
                Some("CmdOrCtrl+E"),
            )?,
            &item(
                MenuAction::RevealInFinder,
                "Reveal in Finder",
                Some("CmdOrCtrl+Shift+E"),
            )?,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let view = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &item(
                MenuAction::CommandPalette,
                "Command Palette…",
                Some("CmdOrCtrl+K"),
            )?,
            &PredefinedMenuItem::separator(app)?,
            &item(
                MenuAction::ToggleSidebar,
                "Toggle Sidebar",
                Some("CmdOrCtrl+Backslash"),
            )?,
            &item(
                MenuAction::ToggleInspector,
                "Toggle Inspector",
                Some("CmdOrCtrl+I"),
            )?,
            &item(
                MenuAction::ToggleTheme,
                "Toggle Theme",
                Some("CmdOrCtrl+Shift+T"),
            )?,
            &PredefinedMenuItem::separator(app)?,
            &item(MenuAction::ZoomIn, "Zoom In", Some("CmdOrCtrl+Equal"))?,
            &item(MenuAction::ZoomOut, "Zoom Out", Some("CmdOrCtrl+Minus"))?,
            &item(MenuAction::ZoomReset, "Actual Size", Some("CmdOrCtrl+0"))?,
            &PredefinedMenuItem::separator(app)?,
            &item(
                MenuAction::ReloadFiles,
                "Reload Files",
                Some("CmdOrCtrl+Shift+R"),
            )?,
        ],
    )?;
    // ⌘⏎ is each screen's primary action (analyse, draft, approve), so the
    // window handles it rather than one fixed menu item.
    let layer = Submenu::with_items(
        app,
        "Layer",
        true,
        &[
            &item(MenuAction::StartLayer, "Start Layer", None)?,
            &item(MenuAction::RunRound, "Run Round", None)?,
            &item(MenuAction::AnalyseAnswers, "Analyse Answers", None)?,
            &item(MenuAction::CloseInterview, "Close Interview…", None)?,
            &PredefinedMenuItem::separator(app)?,
            &item(MenuAction::Playback, "Playback", None)?,
            &item(MenuAction::Redraw, "Redraw", None)?,
            &item(MenuAction::Draft, "Draft", None)?,
            &item(MenuAction::Approve, "Approve…", None)?,
            &PredefinedMenuItem::separator(app)?,
            &item(MenuAction::Recheck, "Recheck", None)?,
            &item(MenuAction::CheckGates, "Check Gates", None)?,
        ],
    )?;
    let model = Submenu::with_items(
        app,
        "Model",
        true,
        &[
            &item(MenuAction::Doctor, "Doctor", Some("CmdOrCtrl+D"))?,
            &item(MenuAction::Calls, "Calls", Some("CmdOrCtrl+Shift+L"))?,
            &item(
                MenuAction::CancelCall,
                "Cancel Call",
                Some("CmdOrCtrl+Period"),
            )?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, Some("Zoom"))?,
        ],
    )?;
    let help = Submenu::with_items(
        app,
        "Help",
        true,
        &[
            &item(MenuAction::KeyboardShortcuts, "Keyboard Shortcuts", None)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, OPEN_DEMO, "Open Demo Project", true, None::<&str>)?,
            &MenuItem::with_id(app, OPEN_LOG_FOLDER, "Open Log Folder", true, None::<&str>)?,
        ],
    )?;
    Menu::with_items(
        app,
        &[
            &app_menu, &file, &edit, &view, &layer, &model, &window, &help,
        ],
    )
}

/// Rebuild the menu bar (Open Recent changed).
pub fn refresh(app: &AppHandle) {
    match build(app) {
        Ok(menu) => {
            if let Err(e) = app.set_menu(menu) {
                tracing::warn!("menu: {e}");
            }
        }
        Err(e) => tracing::warn!("menu: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_ids_round_trip() {
        for action in ACTIONS {
            assert_eq!(action_for(id(action)), Some(action));
        }
        assert_eq!(action_for("nope"), None);
    }
}
