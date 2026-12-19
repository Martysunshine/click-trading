//! Widget settings and key/light profiles, stored host-side as JSON in the user's app-data folder.

use std::path::PathBuf;

use clicker::model::{KeyAction, LedAction};
use serde::{Deserialize, Serialize};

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
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lights_follow_layer: true,
            trading_brightness: 100,
            theme: "dark".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub keys: Vec<KeyAction>,
    pub leds: Vec<LedAction>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub settings: Settings,
    pub profiles: Vec<Profile>,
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
