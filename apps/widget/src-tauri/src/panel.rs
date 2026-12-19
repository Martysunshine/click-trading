//! Where the panel lives on screen: pinned or a tray pop-up, and the pinned position.
//! Kept in its own file (`widget-panel.json`) because the window code owns it, not the worker.

use serde::{Deserialize, Serialize};

use crate::config::data_dir;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelPrefs {
    /// Stays on screen where you put it, instead of hiding when you click elsewhere.
    pub pinned: bool,
    /// Top-left corner in physical pixels, remembered while pinned.
    pub x: Option<i32>,
    pub y: Option<i32>,
}

fn path() -> std::path::PathBuf {
    data_dir().join("widget-panel.json")
}

impl PanelPrefs {
    pub fn load() -> Self {
        std::fs::read_to_string(path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(data_dir());
        let _ = std::fs::write(
            path(),
            serde_json::to_string_pretty(self).unwrap_or_default(),
        );
    }
}
