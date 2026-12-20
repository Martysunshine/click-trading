//! Desk settings, persisted as JSON in `trading.json` in the user's config folder:
//! `%APPDATA%\click-trading` on Windows, `~/Library/Application Support/click-trading` on macOS,
//! `~/.config/click-trading` (or `$XDG_CONFIG_HOME/click-trading`) on Linux. The journal and
//! exports live there too.

use std::path::PathBuf;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::actions::{Action, RiskConfig, Size, SizeMode};

pub fn data_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("click-trading")
}

pub fn exports_dir() -> PathBuf {
    data_dir().join("exports")
}

fn path() -> PathBuf {
    data_dir().join("trading.json")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Venue {
    Simulator,
    Alpaca,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeskSettings {
    pub venue: Venue,
    pub symbol: String,
    pub watchlist: Vec<String>,
    pub size: Size,
    pub unit_presets: Vec<String>,
    pub notional_presets: Vec<String>,
    pub keymap: [Action; 3],
    /// Colour per physical key as "#rrggbb"; `None` uses the action's colour.
    pub key_colors: [Option<String>; 3],
    pub risk: RiskConfig,
    pub timeframe: String,
    pub theme: String,
    /// Hand the pad's keys back to the widget while Click Trading is not focused.
    pub release_pad_when_unfocused: bool,
    pub stockbot_path: Option<String>,
}

impl Default for DeskSettings {
    fn default() -> Self {
        Self {
            venue: Venue::Simulator,
            symbol: "AAPL".into(),
            watchlist: [
                "AAPL", "NVDA", "TSLA", "MSFT", "SPY", "QQQ", "BTC/USD", "ETH/USD",
            ]
            .map(String::from)
            .to_vec(),
            size: Size {
                mode: SizeMode::Units,
                value: Decimal::from(1),
            },
            unit_presets: ["1", "5", "10", "25", "100"].map(String::from).to_vec(),
            notional_presets: ["100", "500", "1000", "2500", "5000"]
                .map(String::from)
                .to_vec(),
            keymap: [Action::Buy, Action::Sell, Action::Flatten],
            key_colors: [None, None, None],
            risk: RiskConfig::default(),
            timeframe: "1Min".into(),
            theme: "dark".into(),
            release_pad_when_unfocused: false,
            stockbot_path: None,
        }
    }
}

impl DeskSettings {
    pub fn load() -> Self {
        std::fs::read_to_string(path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(data_dir())?;
        let tmp = path().with_extension("json.tmp");
        std::fs::write(
            &tmp,
            serde_json::to_string_pretty(self).expect("settings serialise"),
        )?;
        std::fs::rename(tmp, path())
    }
}
