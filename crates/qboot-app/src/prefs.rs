//! `~/.config/qboot/ui.toml` (spec/11 §1): pane widths and window geometry.
//! qboot owns this file; tables it does not know are preserved.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::ipc::PaneWidths;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Geometry {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub maximized: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct UiPrefs {
    pub panes: PaneWidths,
    /// Keyed by window label ("main", "project-<hash>").
    pub windows: BTreeMap<String, Geometry>,
    /// Recently opened project folders, newest first.
    pub recent: Vec<String>,
}

pub use qboot_core::config::config_dir;

fn path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("ui.toml"))
}

// One writer at a time within the process.
static LOCK: Mutex<()> = Mutex::new(());

pub fn load() -> UiPrefs {
    path().map(|p| load_from(&p)).unwrap_or_default()
}

pub fn update(f: impl FnOnce(&mut UiPrefs)) -> io::Result<()> {
    let Some(path) = path() else {
        return Ok(());
    };
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut prefs = load_from(&path);
    f(&mut prefs);
    save_to(&path, &prefs)
}

pub fn load_from(path: &Path) -> UiPrefs {
    let Some(table) = read_table(path) else {
        return UiPrefs::default();
    };
    let default = PaneWidths::default();
    let pane = |key: &str, fallback: u16| {
        table
            .get("panes")
            .and_then(|p| p.get(key))
            .and_then(toml::Value::as_integer)
            .and_then(|v| u16::try_from(v).ok())
            .unwrap_or(fallback)
    };
    let windows = table
        .get("windows")
        .and_then(|w| w.clone().try_into::<BTreeMap<String, Geometry>>().ok())
        .unwrap_or_default();
    let recent = table
        .get("recent")
        .and_then(|r| r.get("projects"))
        .and_then(|p| p.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    UiPrefs {
        recent,
        panes: PaneWidths {
            sidebar: pane("sidebar", default.sidebar),
            inspector: pane("inspector", default.inspector),
        }
        .clamped(),
        windows,
    }
}

fn read_table(path: &Path) -> Option<toml::Table> {
    let text = fs::read_to_string(path).ok()?;
    match text.parse() {
        Ok(t) => Some(t),
        Err(e) => {
            tracing::warn!("{}: {e}", path.display());
            None
        }
    }
}

pub fn save_to(path: &Path, prefs: &UiPrefs) -> io::Result<()> {
    let mut table = read_table(path).unwrap_or_default();
    let mut panes = toml::Table::new();
    panes.insert("sidebar".into(), i64::from(prefs.panes.sidebar).into());
    panes.insert("inspector".into(), i64::from(prefs.panes.inspector).into());
    table.insert("panes".into(), panes.into());
    let windows = toml::Value::try_from(&prefs.windows).map_err(io::Error::other)?;
    table.insert("windows".into(), windows);
    let mut recent = toml::Table::new();
    recent.insert(
        "projects".into(),
        toml::Value::Array(prefs.recent.iter().map(|p| p.clone().into()).collect()),
    );
    table.insert("recent".into(), recent.into());
    let text = toml::to_string(&table).map_err(io::Error::other)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    // Atomic write: temp file in the same directory, then rename (spec/01 §5).
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_preserves_unknown_tables() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("ui.toml");
        fs::write(&path, "[future]\nkey = [\"a\"]\n").expect("write");
        let mut prefs = UiPrefs {
            recent: vec!["/work/p".into()],
            panes: PaneWidths {
                sidebar: 300,
                inspector: 400,
            },
            ..UiPrefs::default()
        };
        prefs.windows.insert(
            "demo".into(),
            Geometry {
                x: 10,
                y: 20,
                width: 1440,
                height: 900,
                maximized: false,
            },
        );
        save_to(&path, &prefs).expect("save");
        assert_eq!(load_from(&path), prefs);
        assert!(
            fs::read_to_string(&path)
                .expect("read")
                .contains("[future]")
        );
    }

    #[test]
    fn invalid_or_out_of_range_values_fall_back() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("ui.toml");
        assert_eq!(load_from(&path), UiPrefs::default());
        fs::write(&path, "not toml [").expect("write");
        assert_eq!(load_from(&path), UiPrefs::default());
        fs::write(&path, "[panes]\nsidebar = 9999\n").expect("write");
        assert_eq!(load_from(&path).panes.sidebar, PaneWidths::SIDEBAR.1);
    }
}
