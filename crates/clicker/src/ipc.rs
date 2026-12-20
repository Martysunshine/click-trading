//! Local protocol between Click Widget (owns the pad) and Click Trading.
//!
//! Transport: a Windows named pipe `\\.\pipe\click-widget` (a Unix socket elsewhere), carrying
//! one JSON object per line. The widget is the server; the trading app connects, says
//! [`ToWidget::Hello`], and may [`ToWidget::Claim`] the keys. While claimed, presses arrive as
//! [`ToTrading::Key`] and lights follow [`ToWidget::Lights`]. When the connection drops for any
//! reason the widget restores the user's normal key mapping, so a crashed trading app can never
//! leave the pad stuck in trading mode.

use serde::{Deserialize, Serialize};

use crate::model::Rgb;

/// Pipe name (without the `\\.\pipe\` prefix).
pub const PIPE_NAME: &str = "click-widget";
pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToWidget {
    Hello {
        app: String,
        version: String,
        protocol: u32,
    },
    /// Take over the three keys. `labels` are shown in the widget while claimed.
    Claim {
        labels: [String; 3],
    },
    /// Give the keys back to the user's normal mapping.
    Release,
    /// Set the pad's lights (only honoured while claimed).
    Lights {
        frame: LightFrame,
    },
    Ping,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToTrading {
    Welcome {
        version: String,
        protocol: u32,
        device: Option<DeviceSummary>,
    },
    /// The pad was plugged in or removed.
    Device {
        device: Option<DeviceSummary>,
    },
    /// Keys are now routed to the trading app.
    Claimed,
    /// Keys are back on the user's mapping (requested, or the pad was replugged).
    Released {
        reason: String,
    },
    /// A physical key changed state. `key` is 0, 1 or 2 counting from the left.
    Key {
        key: u8,
        pressed: bool,
    },
    /// The pad was locked (keys and lights off) or unlocked with the quick-lock gesture or from
    /// the widget. While locked no [`ToTrading::Key`] arrives and lights are not shown. Older
    /// trading apps ignore this message.
    Locked {
        locked: bool,
    },
    Error {
        message: String,
    },
    Pong,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSummary {
    pub name: String,
    pub model_code: u16,
    pub firmware: u16,
    pub keys: u8,
    /// Host-driven live lighting (CMD 0x27) available.
    pub live_lights: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LightPattern {
    Solid,
    /// Slow breathing: an order is working.
    Pulse,
    /// One bright flash then solid: a fill.
    Flash,
    /// Fast blink: a reject or an error.
    Blink,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightFrame {
    pub colors: [Rgb; 3],
    pub pattern: LightPattern,
}

impl LightFrame {
    pub fn solid(c: Rgb) -> Self {
        Self {
            colors: [c; 3],
            pattern: LightPattern::Solid,
        }
    }
    pub fn off() -> Self {
        Self {
            colors: [Rgb::OFF; 3],
            pattern: LightPattern::Off,
        }
    }
}

/// Serialise one message as a JSON line.
pub fn to_line<T: Serialize>(msg: &T) -> String {
    let mut s = serde_json::to_string(msg).expect("ipc messages always serialise");
    s.push('\n');
    s
}

pub fn from_line<'a, T: Deserialize<'a>>(line: &'a str) -> Result<T, serde_json::Error> {
    serde_json::from_str(line.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_round_trip() {
        let m = ToWidget::Claim {
            labels: ["Buy".into(), "Sell".into(), "Flat".into()],
        };
        let line = to_line(&m);
        assert!(line.ends_with('\n') && !line[..line.len() - 1].contains('\n'));
        assert_eq!(from_line::<ToWidget>(&line).unwrap(), m);

        let k = ToTrading::Key {
            key: 2,
            pressed: true,
        };
        assert_eq!(
            to_line(&k),
            "{\"type\":\"key\",\"key\":2,\"pressed\":true}\n"
        );

        let l = ToTrading::Locked { locked: true };
        assert_eq!(to_line(&l), "{\"type\":\"locked\",\"locked\":true}\n");
        assert_eq!(from_line::<ToTrading>(&to_line(&l)).unwrap(), l);
    }

    #[test]
    fn light_frames() {
        let f = LightFrame::solid(Rgb::new(0, 255, 0));
        let m = ToWidget::Lights { frame: f };
        assert_eq!(from_line::<ToWidget>(&to_line(&m)).unwrap(), m);
        assert_eq!(LightFrame::off().pattern, LightPattern::Off);
    }
}
