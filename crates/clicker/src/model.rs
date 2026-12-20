//! Typed views of API v2 payloads. Every type keeps the bytes it was parsed from, so writing a
//! slot back changes only the fields that were edited (reserved bytes are preserved).

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::keycodes;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ParseError {
    #[error("{what}: {got} bytes, need at least {need}")]
    Short {
        what: &'static str,
        got: usize,
        need: usize,
    },
    #[error("{what}: {len} bytes after the header is not a whole number of {unit}-byte layers")]
    Ragged {
        what: &'static str,
        len: usize,
        unit: usize,
    },
}

fn need(what: &'static str, b: &[u8], n: usize) -> Result<(), ParseError> {
    if b.len() < n {
        Err(ParseError::Short {
            what,
            got: b.len(),
            need: n,
        })
    } else {
        Ok(())
    }
}

fn u16le(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

// ---------------------------------------------------------------------------------------------
// CMD 0x00 device info

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub model_code: u16,
    pub firmware: u16,
    pub battery: u8,
    /// Active key layer. The only writable field of this command.
    pub key_fn: u8,
    /// Commands this firmware implements.
    pub api_list: Vec<u8>,
    #[serde(with = "hex_bytes")]
    pub raw: Vec<u8>,
}

impl DeviceInfo {
    const FIXED: usize = 12;
    const KEY_FN_AT: usize = 9;

    pub fn parse(b: &[u8]) -> Result<Self, ParseError> {
        need("device info", b, Self::FIXED)?;
        Ok(Self {
            model_code: u16le(b, 0),
            firmware: u16le(b, 2),
            battery: b[8],
            key_fn: b[Self::KEY_FN_AT],
            // The list is zero-padded to the report boundary; command 0x00 itself is listed
            // first, so drop zeros only after the first entry.
            api_list: {
                let list = &b[Self::FIXED..];
                let mut v: Vec<u8> = Vec::new();
                for (i, &c) in list.iter().enumerate() {
                    if c == 0 && i > 0 {
                        break;
                    }
                    v.push(c);
                }
                v
            },
            raw: b.to_vec(),
        })
    }

    pub fn supports(&self, cmd: u8) -> bool {
        self.api_list.contains(&cmd)
    }

    /// Payload that selects a different key layer: the whole struct as read, with `key_fn`
    /// changed (firmware 2202 answers "length too short" to anything shorter; the device
    /// ignores every other field).
    pub fn with_key_fn(&self, layer: u8) -> Vec<u8> {
        let mut b = self.raw.clone();
        b[Self::KEY_FN_AT] = layer;
        b
    }
}

// ---------------------------------------------------------------------------------------------
// CMD 0x02 system info (read only here)

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemInfo {
    pub lcd_width: u16,
    pub lcd_height: u16,
    /// Non-zero if the pad supports profiles: low nibble = current, high nibble = count.
    pub cfg_select: u8,
    pub uptime_s: u32,
    pub vid: u16,
    pub pid: u16,
    #[serde(with = "hex_bytes")]
    pub raw: Vec<u8>,
}

impl SystemInfo {
    pub fn parse(b: &[u8]) -> Result<Self, ParseError> {
        need("system info", b, 16)?;
        Ok(Self {
            lcd_width: u16le(b, 0),
            lcd_height: u16le(b, 2),
            cfg_select: b[5],
            uptime_s: u32::from_le_bytes([b[8], b[9], b[10], b[11]]),
            vid: u16le(b, 12),
            pid: u16le(b, 14),
            raw: b.to_vec(),
        })
    }

    pub fn profiles(&self) -> Option<(u8, u8)> {
        (self.cfg_select != 0).then_some((self.cfg_select & 0x0F, self.cfg_select >> 4))
    }
}

// ---------------------------------------------------------------------------------------------
// Slot geometry shared by keys (0x10) and LEDs (0x11): a 16-byte header, then 8 bytes per layer.

const SLOT_HEADER: usize = 16;
const LAYER: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotHeader {
    pub valid: u8,
    pub class: u8,
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    #[serde(with = "hex_bytes")]
    pub raw: Vec<u8>,
}

impl SlotHeader {
    fn parse(b: &[u8]) -> Self {
        Self {
            valid: b[0],
            class: b[1],
            x: u16le(b, 4),
            y: u16le(b, 6),
            width: u16le(b, 8),
            height: u16le(b, 10),
            raw: b[..SLOT_HEADER].to_vec(),
        }
    }
}

fn layers<'a>(
    what: &'static str,
    b: &'a [u8],
) -> Result<std::slice::ChunksExact<'a, u8>, ParseError> {
    need(what, b, SLOT_HEADER)?;
    let rest = &b[SLOT_HEADER..];
    if rest.len() % LAYER != 0 {
        return Err(ParseError::Ragged {
            what,
            len: rest.len(),
            unit: LAYER,
        });
    }
    Ok(rest.chunks_exact(LAYER))
}

// ---------------------------------------------------------------------------------------------
// CMD 0x10 key data

/// One layer of a key's behaviour (`API_KEY_DATA`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyAction {
    pub mode: u8,
    pub reserved: [u8; 3],
    pub val: [u8; 4],
}

impl KeyAction {
    pub const MODE_DEFAULT: u8 = 0x00;
    /// Plain keyboard: modifier + up to three keys, with no added delays (best for trading).
    pub const MODE_KEYBOARD: u8 = 0x01;
    pub const MODE_MOUSE: u8 = 0x02;
    pub const MODE_MEDIA: u8 = 0x03;
    pub const MODE_TAP_HOLD: u8 = 0x04;
    pub const MODE_CONTROL: u8 = 0x3F;
    pub const MODE_FN: u8 = 0x80;
    pub const MODE_SW: u8 = 0x81;

    /// Control-option operations the pad performs itself ("按键数据" sheet, mode 0x3F).
    pub const OP_LIGHTS_ON: u8 = 0x01;
    pub const OP_LIGHTS_OFF: u8 = 0x02;
    pub const OP_LIGHTS_TOGGLE: u8 = 0x03;
    pub const OP_BRIGHTNESS_DOWN: u8 = 0x10;
    pub const OP_BRIGHTNESS_UP: u8 = 0x11;
    pub const OP_SPEED_DOWN: u8 = 0x12;
    pub const OP_SPEED_UP: u8 = 0x13;
    pub const OP_EFFECT_NEXT: u8 = 0x14;

    fn parse(b: &[u8]) -> Self {
        Self {
            mode: b[0],
            reserved: [b[1], b[2], b[3]],
            val: [b[4], b[5], b[6], b[7]],
        }
    }

    fn to_bytes(self) -> [u8; LAYER] {
        let mut o = [0u8; LAYER];
        o[0] = self.mode;
        o[1..4].copy_from_slice(&self.reserved);
        o[4..8].copy_from_slice(&self.val);
        o
    }

    /// Keyboard-mode action: one modifier byte and up to three key codes.
    pub fn keyboard(modifiers: u8, keys: &[u8]) -> Self {
        let mut val = [modifiers, 0, 0, 0];
        for (slot, &k) in val[1..].iter_mut().zip(keys.iter().take(3)) {
            *slot = k;
        }
        Self {
            mode: Self::MODE_KEYBOARD,
            reserved: [0; 3],
            val,
        }
    }

    pub fn media(usage: u8) -> Self {
        Self {
            mode: Self::MODE_MEDIA,
            reserved: [0; 3],
            val: [usage, 0, 0, 0],
        }
    }

    /// A control operation the pad performs itself (brightness, lights on/off).
    pub fn control(op: u8) -> Self {
        Self {
            mode: Self::MODE_CONTROL,
            reserved: [0; 3],
            val: [op, 0, 0, 0],
        }
    }

    pub fn control_name(op: u8) -> String {
        match op {
            0x00 => "Restart pad".into(),
            Self::OP_LIGHTS_ON => "Lights on".into(),
            Self::OP_LIGHTS_OFF => "Lights off".into(),
            Self::OP_LIGHTS_TOGGLE => "Lights on/off".into(),
            Self::OP_BRIGHTNESS_DOWN => "Brightness down".into(),
            Self::OP_BRIGHTNESS_UP => "Brightness up".into(),
            Self::OP_SPEED_DOWN => "Effect speed down".into(),
            Self::OP_SPEED_UP => "Effect speed up".into(),
            Self::OP_EFFECT_NEXT => "Next light effect".into(),
            0xF0..=0xF7 => format!("Profile {}", op - 0xF0 + 1),
            o => format!("control op 0x{o:02X}"),
        }
    }

    /// Does nothing when pressed (mode 0 with no modifier and no key).
    pub fn none() -> Self {
        Self {
            mode: Self::MODE_DEFAULT,
            reserved: [0; 3],
            val: [0; 4],
        }
    }

    pub fn describe(&self) -> String {
        let v = self.val;
        match self.mode {
            Self::MODE_DEFAULT => keycodes::chord(v[0], &v[1..2]),
            Self::MODE_KEYBOARD => keycodes::chord(v[0], &v[1..4]),
            Self::MODE_MOUSE => format!(
                "mouse buttons 0x{:02X} dx {} dy {} wheel {}",
                v[0], v[1] as i8, v[2] as i8, v[3] as i8
            ),
            Self::MODE_MEDIA => format!("media: {}", keycodes::media_name(v[0])),
            Self::MODE_TAP_HOLD => format!(
                "tap {} / hold {}",
                keycodes::chord(v[0], &v[1..2]),
                keycodes::chord(v[2], &v[3..4])
            ),
            Self::MODE_CONTROL => Self::control_name(v[0]),
            Self::MODE_FN => format!("FN layer {}", v[0]),
            Self::MODE_SW => format!("switch to layer {}", v[0]),
            m => format!(
                "mode 0x{m:02X} [{:02X} {:02X} {:02X} {:02X}]",
                v[0], v[1], v[2], v[3]
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeySlot {
    pub index: u8,
    pub header: SlotHeader,
    /// One action per layer; layer 0 is the default.
    pub layers: Vec<KeyAction>,
}

impl KeySlot {
    pub fn parse(index: u8, b: &[u8]) -> Result<Self, ParseError> {
        let layers = layers("key slot", b)?.map(KeyAction::parse).collect();
        Ok(Self {
            index,
            header: SlotHeader::parse(b),
            layers,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut o = self.header.raw.clone();
        for l in &self.layers {
            o.extend_from_slice(&l.to_bytes());
        }
        o
    }

    pub fn is_present(&self) -> bool {
        self.header.valid != 0
    }
}

// ---------------------------------------------------------------------------------------------
// CMD 0x11 LED data

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const OFF: Rgb = Rgb { r: 0, g: 0, b: 0 };
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
    pub fn parse_hex(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('#');
        if s.len() != 6 {
            return None;
        }
        let v = u32::from_str_radix(s, 16).ok()?;
        Some(Self::new((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }
    pub fn scaled(self, pct: u8) -> Self {
        let f = |c: u8| ((c as u16 * pct.min(100) as u16) / 100) as u8;
        Self::new(f(self.r), f(self.g), f(self.b))
    }
}

/// Lighting effect for one LED layer (`API_LED_DATA`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedAction {
    /// bits 0-3 effect, bits 4-5 colour source, bits 6-7 speed. See [`LedEffect`] helpers.
    pub mode: u8,
    /// What a key press does to this LED (0 = nothing, 1 = lit while held, 2 = dark while held, ...).
    pub event: u8,
    /// On / off durations in 8 ms units.
    pub on_time: u8,
    pub off_time: u8,
    pub color: Rgb,
    pub color_table: u8,
}

impl LedAction {
    fn parse(b: &[u8]) -> Self {
        Self {
            mode: b[0],
            event: b[1],
            on_time: b[2],
            off_time: b[3],
            color: Rgb::new(b[4], b[5], b[6]),
            color_table: b[7],
        }
    }

    fn to_bytes(self) -> [u8; LAYER] {
        [
            self.mode,
            self.event,
            self.on_time,
            self.off_time,
            self.color.r,
            self.color.g,
            self.color.b,
            self.color_table,
        ]
    }

    pub fn effect(&self) -> LedEffect {
        LedEffect::from_bits(self.mode & 0x0F)
    }
    pub fn color_source(&self) -> u8 {
        (self.mode >> 4) & 0x03
    }
    /// 0 = fastest (8x) .. 3 = slowest (1x).
    pub fn speed(&self) -> u8 {
        self.mode >> 6
    }

    pub fn set(&mut self, effect: LedEffect, speed: u8) {
        self.mode = (self.mode & 0x30) | effect.bits() | ((speed & 0x03) << 6);
    }

    pub fn describe(&self) -> String {
        format!(
            "{} {} speed {} on-press {}",
            self.effect().name(),
            match self.color_source() {
                0 => self.color.hex(),
                1 => format!("color table {} (loop)", self.color_table),
                2 => format!("color table {} (random)", self.color_table),
                _ => "random colour".into(),
            },
            self.speed(),
            led_event_name(self.event)
        )
    }
}

pub fn led_event_name(e: u8) -> &'static str {
    match e {
        0 => "none",
        1 => "light while held",
        2 => "dark while held",
        3 => "fade out while held",
        4 => "fade in while held",
        5 => "run effect on press",
        6 => "run effect on release",
        7 => "lit while script runs",
        8 => "dark while script runs",
        _ => "other",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LedEffect {
    Static,
    Indicator,
    Breathing,
    BreatheOnce,
    Gradient,
    Switch,
    SwitchOnce,
    Blink,
    BlinkOnce,
    FadeOut,
    FadeIn,
    Other(u8),
}

impl LedEffect {
    pub fn from_bits(b: u8) -> Self {
        match b {
            0x0 => Self::Static,
            0x1 => Self::Indicator,
            0x2 => Self::Breathing,
            0x3 => Self::BreatheOnce,
            0x4 => Self::Gradient,
            0x6 => Self::Switch,
            0x7 => Self::SwitchOnce,
            0x8 => Self::Blink,
            0x9 => Self::BlinkOnce,
            0xE => Self::FadeOut,
            0xF => Self::FadeIn,
            o => Self::Other(o),
        }
    }
    pub fn bits(self) -> u8 {
        match self {
            Self::Static => 0x0,
            Self::Indicator => 0x1,
            Self::Breathing => 0x2,
            Self::BreatheOnce => 0x3,
            Self::Gradient => 0x4,
            Self::Switch => 0x6,
            Self::SwitchOnce => 0x7,
            Self::Blink => 0x8,
            Self::BlinkOnce => 0x9,
            Self::FadeOut => 0xE,
            Self::FadeIn => 0xF,
            Self::Other(o) => o & 0x0F,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::Indicator => "indicator",
            Self::Breathing => "breathing",
            Self::BreatheOnce => "breathe once",
            Self::Gradient => "gradient",
            Self::Switch => "switch",
            Self::SwitchOnce => "switch once",
            Self::Blink => "blink",
            Self::BlinkOnce => "blink once",
            Self::FadeOut => "fade out",
            Self::FadeIn => "fade in",
            Self::Other(_) => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedSlot {
    pub index: u8,
    pub header: SlotHeader,
    pub layers: Vec<LedAction>,
}

impl LedSlot {
    pub fn parse(index: u8, b: &[u8]) -> Result<Self, ParseError> {
        let layers = layers("LED slot", b)?.map(LedAction::parse).collect();
        Ok(Self {
            index,
            header: SlotHeader::parse(b),
            layers,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut o = self.header.raw.clone();
        for l in &self.layers {
            o.extend_from_slice(&l.to_bytes());
        }
        o
    }

    pub fn is_present(&self) -> bool {
        self.header.valid != 0
    }
}

/// Serde helper: bytes as a lowercase hex string, so backups stay readable and diffable.
pub mod hex_bytes {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(b: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&hex::encode(b))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let s = String::deserialize(d)?;
        hex::decode(s).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_bytes(layers: &[[u8; 8]]) -> Vec<u8> {
        let mut b = vec![
            1, 0, 0xAB, 0xCD, 10, 0, 20, 0, 30, 0, 40, 0, 5, 0, 0xEE, 0xFF,
        ];
        for l in layers {
            b.extend_from_slice(l);
        }
        b
    }

    #[test]
    fn key_slot_round_trips_and_keeps_reserved_bytes() {
        let raw = key_bytes(&[
            [0, 9, 9, 9, 0x01, 0x06, 0, 0],
            [0x01, 0, 0, 0, 0, 0x68, 0, 0],
        ]);
        let slot = KeySlot::parse(0, &raw).unwrap();
        assert_eq!(slot.layers.len(), 2);
        assert_eq!(slot.layers[0].describe(), "Ctrl+C");
        assert_eq!(slot.layers[1].describe(), "F13");
        assert_eq!(slot.to_bytes(), raw);
    }

    #[test]
    fn editing_one_layer_changes_only_those_bytes() {
        let raw = key_bytes(&[[0, 0, 0, 0, 0x01, 0x19, 0, 0]]);
        let mut slot = KeySlot::parse(1, &raw).unwrap();
        slot.layers[0] = KeyAction::keyboard(0, &[0x69]);
        let out = slot.to_bytes();
        assert_eq!(&out[..16], &raw[..16]);
        assert_eq!(&out[16..], &[0x01, 0, 0, 0, 0, 0x69, 0, 0]);
    }

    #[test]
    fn ragged_slots_are_rejected() {
        assert!(matches!(
            KeySlot::parse(0, &[0u8; 20]),
            Err(ParseError::Ragged { .. })
        ));
        assert!(matches!(
            LedSlot::parse(0, &[0u8; 10]),
            Err(ParseError::Short { .. })
        ));
    }

    #[test]
    fn led_mode_bits() {
        let mut a = LedAction {
            mode: 0x10 | 0x02 | 0x80,
            event: 1,
            on_time: 0,
            off_time: 0,
            color: Rgb::new(1, 2, 3),
            color_table: 0,
        };
        assert_eq!(a.effect(), LedEffect::Breathing);
        assert_eq!(a.color_source(), 1);
        assert_eq!(a.speed(), 2);
        a.set(LedEffect::Blink, 3);
        assert_eq!(a.mode, 0x10 | 0x08 | 0xC0);
        let mut raw = key_bytes(&[]);
        raw.extend_from_slice(&a.to_bytes());
        assert_eq!(LedSlot::parse(0, &raw).unwrap().to_bytes(), raw);
    }

    #[test]
    fn device_info_layout() {
        let mut b = vec![7, 0, 0x9A, 0x08, 0, 50, 0, 0, 0, 1, 3, 4];
        b.extend_from_slice(&[0x00, 0x01, 0x02, 0x10, 0x11, 0x27, 0, 0, 0]);
        let i = DeviceInfo::parse(&b).unwrap();
        assert_eq!(i.model_code, 7);
        assert_eq!(i.firmware, 0x089A);
        assert_eq!(i.key_fn, 1);
        assert_eq!(i.api_list, vec![0x00, 0x01, 0x02, 0x10, 0x11, 0x27]);
        assert!(i.supports(0x27));
        assert_eq!(i.with_key_fn(0)[9], 0);
        assert_eq!(i.with_key_fn(0).len(), b.len());
    }

    #[test]
    fn rgb_hex() {
        assert_eq!(Rgb::parse_hex("#00ff88"), Some(Rgb::new(0, 255, 136)));
        assert_eq!(Rgb::new(255, 0, 16).hex(), "#ff0010");
        assert_eq!(Rgb::new(200, 100, 0).scaled(50), Rgb::new(100, 50, 0));
        assert_eq!(Rgb::parse_hex("nope"), None);
    }
}
