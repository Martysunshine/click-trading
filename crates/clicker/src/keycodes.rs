//! HID keyboard usage names (USB HID Usage Tables, page 0x07), modifier bits, and the vendor's
//! media list ("按键数据" sheet, `key_media`).

pub const MOD_LCTRL: u8 = 0x01;
pub const MOD_LSHIFT: u8 = 0x02;
pub const MOD_LALT: u8 = 0x04;
pub const MOD_LGUI: u8 = 0x08;
pub const MOD_RCTRL: u8 = 0x10;
pub const MOD_RSHIFT: u8 = 0x20;
pub const MOD_RALT: u8 = 0x40;
pub const MOD_RGUI: u8 = 0x80;

pub const F13: u8 = 0x68;
pub const F14: u8 = 0x69;
pub const F15: u8 = 0x6A;

const NAMED: &[(u8, &str)] = &[
    (0x28, "Enter"),
    (0x29, "Esc"),
    (0x2A, "Backspace"),
    (0x2B, "Tab"),
    (0x2C, "Space"),
    (0x2D, "-"),
    (0x2E, "="),
    (0x2F, "["),
    (0x30, "]"),
    (0x31, "\\"),
    (0x33, ";"),
    (0x34, "'"),
    (0x35, "`"),
    (0x36, ","),
    (0x37, "."),
    (0x38, "/"),
    (0x39, "CapsLock"),
    (0x46, "PrintScreen"),
    (0x47, "ScrollLock"),
    (0x48, "Pause"),
    (0x49, "Insert"),
    (0x4A, "Home"),
    (0x4B, "PageUp"),
    (0x4C, "Delete"),
    (0x4D, "End"),
    (0x4E, "PageDown"),
    (0x4F, "Right"),
    (0x50, "Left"),
    (0x51, "Down"),
    (0x52, "Up"),
    (0x53, "NumLock"),
    (0x54, "Num/"),
    (0x55, "Num*"),
    (0x56, "Num-"),
    (0x57, "Num+"),
    (0x58, "NumEnter"),
    (0x63, "Num."),
    (0x65, "Menu"),
];

/// Name of a key usage code, e.g. `0x06` → `"C"`, `0x68` → `"F13"`.
pub fn key_name(code: u8) -> String {
    match code {
        0x00 => String::new(),
        0x04..=0x1D => ((b'A' + (code - 0x04)) as char).to_string(),
        0x1E..=0x26 => ((b'1' + (code - 0x1E)) as char).to_string(),
        0x27 => "0".into(),
        0x3A..=0x45 => format!("F{}", code - 0x3A + 1),
        0x59..=0x61 => format!("Num{}", code - 0x59 + 1),
        0x62 => "Num0".into(),
        0x68..=0x73 => format!("F{}", code - 0x68 + 13),
        _ => NAMED
            .iter()
            .find(|(c, _)| *c == code)
            .map(|(_, n)| (*n).to_string())
            .unwrap_or_else(|| format!("key 0x{code:02X}")),
    }
}

/// Parse a key name back to its usage code (case-insensitive).
pub fn key_code(name: &str) -> Option<u8> {
    let n = name.trim();
    if n.len() == 1 {
        let c = n.chars().next()?.to_ascii_uppercase();
        if c.is_ascii_uppercase() {
            return Some(0x04 + (c as u8 - b'A'));
        }
        if c == '0' {
            return Some(0x27);
        }
        if c.is_ascii_digit() {
            return Some(0x1E + (c as u8 - b'1'));
        }
    }
    let upper = n.to_ascii_uppercase();
    if let Some(num) = upper.strip_prefix('F').and_then(|d| d.parse::<u8>().ok()) {
        return match num {
            1..=12 => Some(0x3A + num - 1),
            13..=24 => Some(0x68 + num - 13),
            _ => None,
        };
    }
    NAMED
        .iter()
        .find(|(_, nm)| nm.eq_ignore_ascii_case(n))
        .map(|(c, _)| *c)
}

pub fn modifier_names(m: u8) -> Vec<&'static str> {
    let mut v = Vec::new();
    if m & (MOD_LCTRL | MOD_RCTRL) != 0 {
        v.push("Ctrl");
    }
    if m & (MOD_LSHIFT | MOD_RSHIFT) != 0 {
        v.push("Shift");
    }
    if m & (MOD_LALT | MOD_RALT) != 0 {
        v.push("Alt");
    }
    if m & (MOD_LGUI | MOD_RGUI) != 0 {
        v.push("Win");
    }
    v
}

/// "Ctrl+Shift+C"-style description of a modifier byte plus key codes.
pub fn chord(modifiers: u8, keys: &[u8]) -> String {
    let mut parts: Vec<String> = modifier_names(modifiers)
        .into_iter()
        .map(String::from)
        .collect();
    parts.extend(keys.iter().filter(|&&k| k != 0).map(|&k| key_name(k)));
    if parts.is_empty() {
        "nothing".into()
    } else {
        parts.join("+")
    }
}

/// Parse "Ctrl+Shift+C" or "F13" into (modifier byte, up to three key codes).
pub fn parse_chord(s: &str) -> Option<(u8, Vec<u8>)> {
    let mut m = 0u8;
    let mut keys = Vec::new();
    for part in s.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => m |= MOD_LCTRL,
            "shift" => m |= MOD_LSHIFT,
            "alt" => m |= MOD_LALT,
            "win" | "gui" | "meta" | "super" => m |= MOD_LGUI,
            _ => keys.push(key_code(part)?),
        }
    }
    if keys.len() > 3 || (m == 0 && keys.is_empty()) {
        return None;
    }
    Some((m, keys))
}

/// Vendor media codes for key mode 0x03.
pub const MEDIA: &[(u8, &str)] = &[
    (0x01, "Screen brightness up"),
    (0x02, "Screen brightness down"),
    (0x03, "Camera toggle"),
    (0x04, "Record screen"),
    (0x05, "Game bar"),
    (0x06, "Screenshot"),
    (0x07, "Start streaming"),
    (0x08, "Mute"),
    (0x09, "Bass"),
    (0x0A, "Volume up"),
    (0x0B, "Volume down"),
    (0x0C, "Play / pause"),
    (0x0D, "Stop"),
    (0x0E, "Previous track"),
    (0x0F, "Next track"),
    (0x10, "Bass up"),
    (0x11, "Bass down"),
    (0x12, "Treble up"),
    (0x13, "Treble down"),
    (0x14, "Media select"),
    (0x15, "Mail"),
    (0x16, "Calculator"),
    (0x17, "My computer"),
    (0x18, "Web search"),
    (0x19, "Web home"),
    (0x1A, "Web back"),
    (0x1B, "Web forward"),
    (0x1C, "Web stop"),
    (0x1D, "Web refresh"),
    (0x1E, "Web favourites"),
];

pub fn media_name(code: u8) -> String {
    MEDIA
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, n)| (*n).to_string())
        .unwrap_or_else(|| format!("media 0x{code:02X}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for code in (0x04..=0x27)
            .chain(0x3A..=0x45)
            .chain(0x68..=0x73)
            .chain([0x28, 0x2C, 0x4F, 0x65])
        {
            let n = key_name(code);
            assert_eq!(key_code(&n), Some(code), "{n}");
        }
        assert_eq!(key_name(F13), "F13");
        assert_eq!(key_name(0x73), "F24");
    }

    #[test]
    fn chords() {
        assert_eq!(chord(MOD_LCTRL, &[0x06]), "Ctrl+C");
        assert_eq!(chord(0, &[0, 0, 0]), "nothing");
        assert_eq!(parse_chord("ctrl + v"), Some((MOD_LCTRL, vec![0x19])));
        assert_eq!(parse_chord("F13"), Some((0, vec![F13])));
        assert_eq!(
            parse_chord("Ctrl+Shift+Alt+Win+Esc"),
            Some((0x0F, vec![0x29]))
        );
        assert_eq!(parse_chord("Ctrl+Bogus"), None);
        assert_eq!(parse_chord("A+B+C+D"), None);
        assert_eq!(parse_chord(""), None);
    }
}
