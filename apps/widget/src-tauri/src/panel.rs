//! Where the panel lives on screen: pinned or a tray pop-up, the pinned position, and its size.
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
    /// Size after the user resized the panel, in logical pixels (independent of display scaling).
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// The panel's default and smallest sizes, in logical pixels. Keep `tauri.conf.json` in step.
pub const DEFAULT_SIZE: (u32, u32) = (400, 680);
pub const MIN_SIZE: (u32, u32) = (360, 460);
pub const MAX_WIDTH: u32 = 640;

/// A size that fits the screen: at least the minimum, and never taller or wider than the
/// monitor's usable area (`screen`, logical pixels, taskbar excluded), so a panel sized on a
/// big screen still fits a small one.
pub fn fit(wanted: (u32, u32), screen: (u32, u32)) -> (u32, u32) {
    let max_w = MAX_WIDTH.min(screen.0.saturating_sub(16)).max(MIN_SIZE.0);
    let max_h = screen.1.saturating_sub(16).max(MIN_SIZE.1);
    (
        wanted.0.clamp(MIN_SIZE.0, max_w),
        wanted.1.clamp(MIN_SIZE.1, max_h),
    )
}

/// A rectangle in physical pixels: x, y, width, height.
pub type Area = (i32, i32, i32, i32);

/// Move a panel the least distance so all of it lies inside `area` (a monitor's usable area,
/// taskbar excluded). A panel bigger than the area keeps its top-left corner inside.
pub fn keep_inside(pos: (i32, i32), size: (i32, i32), area: Area) -> (i32, i32) {
    let (ax, ay, aw, ah) = area;
    (
        pos.0.min(ax + aw - size.0).max(ax),
        pos.1.min(ay + ah - size.1).max(ay),
    )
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_always_fits_the_screen() {
        // This laptop: 1440x852 usable. The wanted size is kept.
        assert_eq!(fit((400, 680), (1440, 852)), (400, 680));
        // Short screen: the height shrinks, never below the minimum.
        assert_eq!(fit((400, 680), (1280, 560)), (400, 544));
        assert_eq!(fit((400, 680), (800, 400)), (400, 460));
        // Nonsense from an edited file is pulled back into range.
        assert_eq!(fit((50, 5000), (1440, 852)), (360, 836));
        assert_eq!(fit((5000, 700), (1440, 852)), (640, 700));
    }

    #[test]
    fn a_pinned_panel_stays_entirely_on_screen() {
        let laptop = (0, 0, 1440, 852);
        // Pinned low, then the panel grew taller: it moves up just enough.
        assert_eq!(keep_inside((1000, 300), (400, 680), laptop), (1000, 172));
        // Pinned past the left or top edge: pulled back in.
        assert_eq!(keep_inside((-50, -20), (400, 680), laptop), (0, 0));
        // Fits already: untouched.
        assert_eq!(keep_inside((20, 30), (400, 680), laptop), (20, 30));
        // Bigger than the screen: the top-left corner (header, pin button) stays visible.
        assert_eq!(keep_inside((10, 10), (400, 1000), laptop), (10, 0));
        // A second screen to the right, with a taskbar at its top.
        assert_eq!(
            keep_inside((3000, 1200), (400, 680), (1440, 40, 1920, 1040)),
            (2960, 400)
        );
    }

    #[test]
    fn older_panel_files_still_load() {
        let p: PanelPrefs = serde_json::from_str(r#"{"pinned":true,"x":10,"y":20}"#).unwrap();
        assert!(p.pinned && p.width.is_none() && p.height.is_none());
    }
}
