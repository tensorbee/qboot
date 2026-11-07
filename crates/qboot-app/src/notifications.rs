//! Native completion notices. Permission is checked only when a background
//! operation needs a notice; click payloads route back to that exact window.
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicI32, Ordering};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::{NotificationExt, PermissionState};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum NotificationScreen {
    Home,
    Vision,
    Architecture,
    Contracts,
    Backlog,
    Sprint0,
    Calls,
    Init,
}

impl From<qboot_core::Layer> for NotificationScreen {
    fn from(layer: qboot_core::Layer) -> Self {
        match layer {
            qboot_core::Layer::Vision => Self::Vision,
            qboot_core::Layer::Architecture => Self::Architecture,
            qboot_core::Layer::Contracts => Self::Contracts,
            qboot_core::Layer::Backlog => Self::Backlog,
        }
    }
}

pub fn setup(app: &AppHandle) -> tauri_plugin_notification::Result<()> {
    let handle = app.clone();
    app.notification().on_action(move |action| {
        if action.action_id() != "tap" {
            return;
        }
        let Some(notification) = action.notification() else {
            return;
        };
        let extra = notification.extra();
        let Some(label) = extra.get("window").and_then(serde_json::Value::as_str) else {
            return;
        };
        let Some(screen) = extra
            .get("screen")
            .and_then(|v| serde_json::from_value::<NotificationScreen>(v.clone()).ok())
        else {
            return;
        };
        if let Some(window) = handle.get_webview_window(label) {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
            let _ = window.emit("notification_screen", screen);
        }
    })
}

fn should_post(enabled: bool, focused: bool) -> bool {
    enabled && !focused
}

pub fn post(app: &AppHandle, label: &str, screen: NotificationScreen, title: &str, body: &str) {
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    if !should_post(
        crate::model::load_for(app, label).settings.ui.notifications,
        window.is_focused().unwrap_or(true),
    ) {
        return;
    }
    // The desktop plugin reports Granted; the OS presents its native permission
    // flow on first delivery where required. Mobile uses request_permission here.
    let notification = app.notification();
    let permission = notification.permission_state().and_then(|p| {
        if p == PermissionState::Prompt {
            notification.request_permission()
        } else {
            Ok(p)
        }
    });
    if !matches!(permission, Ok(PermissionState::Granted)) {
        return;
    }
    static NEXT: AtomicI32 = AtomicI32::new(1);
    if let Err(error) = notification
        .builder()
        .id(NEXT.fetch_add(1, Ordering::Relaxed))
        .title(title)
        .body(body)
        .extra("window", label)
        .extra("screen", screen)
        .show()
    {
        tracing::warn!(%error,"native notification could not be delivered");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn notices_respect_focus_and_the_users_setting() {
        assert!(super::should_post(true, false));
        assert!(!super::should_post(true, true));
        assert!(!super::should_post(false, false));
        assert!(!super::should_post(false, true));
    }
}
