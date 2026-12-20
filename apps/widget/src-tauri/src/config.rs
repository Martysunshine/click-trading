//! Widget settings, per-pad preferences and key/light profiles, stored host-side as JSON in the
//! user's app-data folder. Window placement (pinning) lives separately in `panel.rs`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use clicker::model::{KeyAction, LedAction, Rgb};
use serde::{Deserialize, Serialize};

use crate::hostactions::PcAction;

/// `%APPDATA%\click-trading` on Windows (the platform config dir elsewhere).
pub fn data_dir() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("click-trading")
}

pub fn backups_dir() -> PathBuf {
    data_dir().join("backups")
}

fn config_path() -> PathBuf {
    data_dir().join("widget.json")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Trading lights are written to the trading layer's LED slots (the pad shows the active
    /// layer's lights). Turn off if the pad keeps showing layer-0 lights in trading mode.
    pub lights_follow_layer: bool,
    /// Brightness applied to trading lights, 5-100 %.
    pub trading_brightness: u8,
    pub theme: String,
    /// Show the panel when a pad is plugged in (off: Click Widget only appears in the tray).
    pub show_on_plug: bool,
    /// Open Click Widget whenever the clicker is plugged in, even after Quit, and at sign-in when
    /// it is already connected: a small helper waits for the pad (see `watch.rs`).
    pub open_on_plug: bool,
    /// Press all three keys together twice to lock the pad (keys and lights off) or unlock it.
    /// Click Widget then reads every press itself, so the gesture never types anything.
    pub quick_lock: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lights_follow_layer: true,
            trading_brightness: 100,
            theme: "dark".into(),
            show_on_plug: true,
            open_on_plug: true,
            quick_lock: true,
        }
    }
}

/// Two or three keys pressed together. `keys` are 0-based key numbers, sorted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Combo {
    pub keys: Vec<u8>,
    pub action: PcAction,
}

impl Combo {
    pub fn mask(&self) -> u8 {
        self.keys.iter().fold(0, |m, &k| m | (1 << k))
    }
}

/// What Click Widget remembers about one pad (by serial).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PadPrefs {
    /// Light brightness, 0-100 %. The pad stores colours scaled by this.
    pub brightness: u8,
    /// The colours as chosen (full brightness), per key; `None` = take the pad's colour.
    pub base_colors: Vec<Option<Rgb>>,
    /// Actions Click Widget performs instead of the pad's own, per key.
    pub pc_actions: Vec<Option<PcAction>>,
    pub combos: Vec<Combo>,
}

impl Default for PadPrefs {
    fn default() -> Self {
        Self {
            brightness: 100,
            base_colors: vec![],
            pc_actions: vec![],
            combos: vec![],
        }
    }
}

impl PadPrefs {
    pub fn pc_action(&self, key: usize) -> Option<&PcAction> {
        self.pc_actions.get(key).and_then(Option::as_ref)
    }

    pub fn set_pc_action(&mut self, key: usize, a: Option<PcAction>) {
        if self.pc_actions.len() <= key {
            self.pc_actions.resize(key + 1, None);
        }
        self.pc_actions[key] = a;
    }

    pub fn base_color(&self, key: usize) -> Option<Rgb> {
        self.base_colors.get(key).copied().flatten()
    }

    pub fn set_base_color(&mut self, key: usize, c: Rgb) {
        if self.base_colors.len() <= key {
            self.base_colors.resize(key + 1, None);
        }
        self.base_colors[key] = Some(c);
    }

    /// Click Widget must handle the keys itself when anything needs the PC.
    pub fn needs_widget(&self) -> bool {
        self.pc_actions.iter().any(Option::is_some) || !self.combos.is_empty()
    }

    pub fn combo(&self, mask: u8) -> Option<&Combo> {
        self.combos.iter().find(|c| c.mask() == mask)
    }

    pub fn set_combo(&mut self, mut keys: Vec<u8>, action: Option<PcAction>) {
        keys.sort_unstable();
        keys.dedup();
        let mask = keys.iter().fold(0u8, |m, &k| m | (1 << k));
        self.combos.retain(|c| c.mask() != mask);
        if let Some(action) = action {
            self.combos.push(Combo { keys, action });
            self.combos.sort_by_key(|c| (c.keys.len(), c.mask()));
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub keys: Vec<KeyAction>,
    pub leds: Vec<LedAction>,
    #[serde(default)]
    pub pc_actions: Vec<Option<PcAction>>,
    #[serde(default)]
    pub combos: Vec<Combo>,
    #[serde(default)]
    pub brightness: Option<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub settings: Settings,
    pub profiles: Vec<Profile>,
    /// Per pad, keyed by the start of its serial number.
    pub pads: BTreeMap<String, PadPrefs>,
}

impl Config {
    pub fn load() -> Self {
        std::fs::read_to_string(config_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(data_dir())?;
        let tmp = config_path().with_extension("json.tmp");
        std::fs::write(
            &tmp,
            serde_json::to_string_pretty(self).expect("config serialises"),
        )?;
        std::fs::rename(tmp, config_path())
    }

    pub fn upsert_profile(&mut self, p: Profile) {
        match self.profiles.iter_mut().find(|x| x.name == p.name) {
            Some(slot) => *slot = p,
            None => self.profiles.push(p),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combos_are_keyed_by_their_key_set() {
        let mut p = PadPrefs::default();
        assert!(!p.needs_widget());
        p.set_combo(
            vec![1, 0],
            Some(PcAction::Dev {
                id: "terminal".into(),
            }),
        );
        assert!(p.needs_widget());
        assert_eq!(p.combo(0b011).map(|c| c.keys.clone()), Some(vec![0, 1]));
        // Setting the same pair again replaces it; None removes it.
        p.set_combo(vec![0, 1], Some(PcAction::Dev { id: "cmd".into() }));
        assert_eq!(p.combos.len(), 1);
        p.set_combo(vec![0, 1], None);
        assert!(p.combos.is_empty() && !p.needs_widget());
    }

    #[test]
    fn pc_actions_and_colours_grow_as_needed() {
        let mut p = PadPrefs::default();
        p.set_pc_action(
            2,
            Some(PcAction::Dev {
                id: "task_manager".into(),
            }),
        );
        assert_eq!(p.pc_actions.len(), 3);
        assert!(p.pc_action(0).is_none() && p.pc_action(2).is_some());
        p.set_base_color(1, Rgb::new(1, 2, 3));
        assert_eq!(p.base_color(1), Some(Rgb::new(1, 2, 3)));
        assert_eq!(p.base_color(0), None);
    }

    #[test]
    fn old_config_files_still_load() {
        let old = r#"{"settings":{"lights_follow_layer":true,"trading_brightness":80,"theme":"dark"},"profiles":[{"name":"a","keys":[],"leds":[]}]}"#;
        let c: Config = serde_json::from_str(old).unwrap();
        assert!(c.settings.show_on_plug);
        assert!(c.settings.open_on_plug);
        assert!(c.settings.quick_lock);
        assert_eq!(c.profiles[0].brightness, None);
        assert!(c.pads.is_empty());
    }
}
