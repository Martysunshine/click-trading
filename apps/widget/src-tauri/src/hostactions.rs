//! Actions Click Widget performs on this PC (the pad's firmware cannot): typing a shortcut,
//! pressing a media key, launching tools (optionally as administrator), running a command,
//! opening a program, folder or link.
//!
//! These need Click Widget running. Anything the pad can do by itself stays on the pad, so it
//! also works on other computers.

use std::sync::Mutex;

use clicker::keycodes;
use clicker::model::{KeyAction, LedAction, LedEffect};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PcAction {
    /// A keyboard shortcut, typed by Click Widget.
    Keys { modifiers: u8, keys: Vec<u8> },
    /// A media key (the vendor's media codes, see `keycodes::MEDIA`).
    Media { code: u8 },
    /// One of the built-in developer and system tools (see [`catalog`]).
    Dev { id: String },
    /// Your own command line, run through `cmd`.
    Run {
        command: String,
        #[serde(default)]
        admin: bool,
        #[serde(default)]
        keep_open: bool,
    },
    /// A program, file, folder or web link.
    Open { target: String },
    /// Make the pad's lights brighter (+) or dimmer (−), in percent.
    Brightness { step: i8 },
    /// One of the pad's own light controls (`KeyAction::OP_*`: brightness, lights on/off, next
    /// effect, effect speed), done by Click Widget while it handles the keys.
    PadControl { op: u8 },
}

/// What performing an action needs from the caller.
pub enum Outcome {
    Done,
    /// The worker owns the pad, so it applies brightness changes itself.
    Brightness(i8),
    /// A pad light control (`KeyAction::OP_*`), likewise applied by the worker.
    Pad(u8),
}

/// The pad's light controls Click Widget can do itself (the rest, like restarting the pad or
/// switching its profile, only make sense done by the pad).
const PAD_CONTROLS: &[u8] = &[
    KeyAction::OP_LIGHTS_ON,
    KeyAction::OP_LIGHTS_OFF,
    KeyAction::OP_LIGHTS_TOGGLE,
    KeyAction::OP_BRIGHTNESS_DOWN,
    KeyAction::OP_BRIGHTNESS_UP,
    KeyAction::OP_SPEED_DOWN,
    KeyAction::OP_SPEED_UP,
    KeyAction::OP_EFFECT_NEXT,
];

#[derive(Debug, Clone, Serialize)]
pub struct DevPreset {
    pub id: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub detail: &'static str,
    /// Asks Windows for administrator rights (a UAC prompt).
    pub admin: bool,
}

struct Launch {
    file: &'static str,
    params: &'static str,
    admin: bool,
    show: bool,
    /// Tried if `file` cannot be started (e.g. Windows Terminal not installed).
    fallback: Option<(&'static str, &'static str)>,
}

const fn l(file: &'static str, params: &'static str, admin: bool) -> Launch {
    Launch {
        file,
        params,
        admin,
        show: true,
        fallback: None,
    }
}

const PRESETS: &[(DevPreset, Launch)] = &[
    (
        DevPreset {
            id: "terminal",
            group: "Terminals",
            label: "Terminal",
            detail: "Windows Terminal",
            admin: false,
        },
        Launch {
            fallback: Some(("powershell.exe", "-NoExit")),
            ..l("wt.exe", "", false)
        },
    ),
    (
        DevPreset {
            id: "terminal_admin",
            group: "Terminals",
            label: "Terminal (Admin)",
            detail: "Windows Terminal as administrator",
            admin: true,
        },
        Launch {
            fallback: Some(("powershell.exe", "-NoExit")),
            ..l("wt.exe", "", true)
        },
    ),
    (
        DevPreset {
            id: "powershell",
            group: "Terminals",
            label: "PowerShell",
            detail: "A new PowerShell window",
            admin: false,
        },
        l("powershell.exe", "-NoExit", false),
    ),
    (
        DevPreset {
            id: "powershell_admin",
            group: "Terminals",
            label: "PowerShell (Admin)",
            detail: "PowerShell as administrator",
            admin: true,
        },
        l("powershell.exe", "-NoExit", true),
    ),
    (
        DevPreset {
            id: "cmd",
            group: "Terminals",
            label: "Command Prompt",
            detail: "cmd.exe",
            admin: false,
        },
        l("cmd.exe", "", false),
    ),
    (
        DevPreset {
            id: "cmd_admin",
            group: "Terminals",
            label: "Command Prompt (Admin)",
            detail: "cmd.exe as administrator",
            admin: true,
        },
        l("cmd.exe", "", true),
    ),
    (
        DevPreset {
            id: "claude",
            group: "Terminals",
            label: "Claude Code",
            detail: "A terminal running claude",
            admin: false,
        },
        Launch {
            fallback: Some(("powershell.exe", "-NoExit -Command claude")),
            ..l(
                "wt.exe",
                "new-tab powershell -NoExit -Command claude",
                false,
            )
        },
    ),
    (
        DevPreset {
            id: "task_manager",
            group: "System",
            label: "Task Manager",
            detail: "taskmgr",
            admin: false,
        },
        l("taskmgr.exe", "", false),
    ),
    (
        DevPreset {
            id: "resource_monitor",
            group: "System",
            label: "Resource Monitor",
            detail: "resmon",
            admin: false,
        },
        l("resmon.exe", "", false),
    ),
    (
        DevPreset {
            id: "device_manager",
            group: "System",
            label: "Device Manager",
            detail: "devmgmt.msc",
            admin: false,
        },
        l("devmgmt.msc", "", false),
    ),
    (
        DevPreset {
            id: "services",
            group: "System",
            label: "Services",
            detail: "services.msc",
            admin: false,
        },
        l("services.msc", "", false),
    ),
    (
        DevPreset {
            id: "event_viewer",
            group: "System",
            label: "Event Viewer",
            detail: "eventvwr.msc",
            admin: false,
        },
        l("eventvwr.msc", "", false),
    ),
    (
        DevPreset {
            id: "env_vars",
            group: "System",
            label: "Environment Variables",
            detail: "Edit user environment variables",
            admin: false,
        },
        l("rundll32.exe", "sysdm.cpl,EditEnvironmentVariables", false),
    ),
    (
        DevPreset {
            id: "registry",
            group: "System",
            label: "Registry Editor",
            detail: "regedit (asks for admin)",
            admin: true,
        },
        l("regedit.exe", "", false),
    ),
    (
        DevPreset {
            id: "control_panel",
            group: "System",
            label: "Control Panel",
            detail: "control",
            admin: false,
        },
        l("control.exe", "", false),
    ),
    (
        DevPreset {
            id: "hosts_admin",
            group: "Network",
            label: "Edit hosts file",
            detail: "Notepad as administrator on the hosts file",
            admin: true,
        },
        l(
            "notepad.exe",
            r"C:\Windows\System32\drivers\etc\hosts",
            true,
        ),
    ),
    (
        DevPreset {
            id: "flush_dns",
            group: "Network",
            label: "Flush DNS",
            detail: "ipconfig /flushdns as administrator",
            admin: true,
        },
        l("cmd.exe", "/k ipconfig /flushdns", true),
    ),
    (
        DevPreset {
            id: "ipconfig",
            group: "Network",
            label: "IP configuration",
            detail: "ipconfig /all",
            admin: false,
        },
        l("cmd.exe", "/k ipconfig /all", false),
    ),
    (
        DevPreset {
            id: "vscode",
            group: "Tools",
            label: "VS Code",
            detail: "code (VS Code on PATH)",
            admin: false,
        },
        Launch {
            show: false,
            ..l("cmd.exe", "/c start \"\" code", false)
        },
    ),
    (
        DevPreset {
            id: "restart_explorer",
            group: "Tools",
            label: "Restart Explorer",
            detail: "Restart the Windows shell (taskbar, desktop)",
            admin: false,
        },
        Launch {
            show: false,
            ..l(
                "cmd.exe",
                "/c taskkill /f /im explorer.exe & start explorer.exe",
                false,
            )
        },
    ),
];

pub fn catalog() -> Vec<DevPreset> {
    PRESETS.iter().map(|(p, _)| p.clone()).collect()
}

pub fn describe(a: &PcAction) -> String {
    match a {
        PcAction::Keys { modifiers, keys } => keycodes::chord(*modifiers, keys),
        PcAction::Media { code } => keycodes::media_name(*code),
        PcAction::Dev { id } => PRESETS
            .iter()
            .find(|(p, _)| p.id == id)
            .map(|(p, _)| p.label.to_string())
            .unwrap_or_else(|| format!("unknown tool {id}")),
        PcAction::Run { command, admin, .. } => {
            format!("{}{}", if *admin { "Admin: " } else { "Run: " }, command)
        }
        PcAction::Open { target } => format!("Open {target}"),
        PcAction::Brightness { step } => {
            if *step >= 0 {
                "Brightness up".into()
            } else {
                "Brightness down".into()
            }
        }
        PcAction::PadControl { op } => KeyAction::control_name(*op),
    }
}

/// What a pad-native key action means when Click Widget has to perform it itself.
pub fn from_key_action(k: &KeyAction) -> Option<PcAction> {
    let v = k.val;
    match k.mode {
        KeyAction::MODE_DEFAULT if v[0] == 0 && v[1] == 0 => None,
        KeyAction::MODE_DEFAULT => Some(PcAction::Keys {
            modifiers: v[0],
            keys: vec![v[1]].into_iter().filter(|&c| c != 0).collect(),
        }),
        KeyAction::MODE_KEYBOARD => Some(PcAction::Keys {
            modifiers: v[0],
            keys: v[1..].iter().copied().filter(|&c| c != 0).collect(),
        }),
        KeyAction::MODE_MEDIA => Some(PcAction::Media { code: v[0] }),
        KeyAction::MODE_CONTROL if PAD_CONTROLS.contains(&v[0]) => {
            Some(PcAction::PadControl { op: v[0] })
        }
        _ => None,
    }
}

/// Can this PC reproduce the key's own pad action exactly (typing it, pressing the media key,
/// changing the lights)? Those keys go silent on the pad while Click Widget handles the keys,
/// and Click Widget performs them, so they can join combos and the quick-lock gesture.
/// Doing nothing counts as yes.
pub fn emulates(k: &KeyAction) -> bool {
    if *k == KeyAction::none() {
        return true;
    }
    match from_key_action(k) {
        Some(PcAction::Keys { keys, .. }) => keys.iter().all(|&u| usage_to_vk(u).is_some()),
        Some(PcAction::Media { code }) => media_fallback(code).is_some(),
        Some(_) => true,
        None => false,
    }
}

/// Keys that switch the pad's layer. They cannot work while Click Widget handles the keys,
/// because the pad must stay on Click Widget's layer.
pub fn is_layer_key(k: &KeyAction) -> bool {
    matches!(k.mode, KeyAction::MODE_FN | KeyAction::MODE_SW)
}

/// Does the key keep working while Click Widget handles the keys? Everything but layer keys:
/// what this PC cannot reproduce (screen brightness, mouse buttons, tap/hold, ...) stays on
/// the pad and the pad does it itself.
pub fn widget_can_do(k: &KeyAction) -> bool {
    !is_layer_key(k)
}

/// What the key does on Click Widget's layer: nothing if Click Widget performs it (a PC
/// action, or a pad action this PC can reproduce), otherwise the pad's own action, so the pad
/// keeps doing what only the pad can do.
pub fn widget_layer_action(own: &KeyAction, has_pc_action: bool) -> KeyAction {
    if has_pc_action || emulates(own) || is_layer_key(own) {
        KeyAction::none()
    } else {
        *own
    }
}

/// The light effects the pad's "next light effect" control cycles through.
pub fn next_effect(e: LedEffect) -> LedEffect {
    match e {
        LedEffect::Static => LedEffect::Breathing,
        LedEffect::Breathing => LedEffect::Blink,
        _ => LedEffect::Static,
    }
}

/// A light with another effect, keeping its colour, speed and press behaviour. Timing matches
/// what the panel sets for each effect.
pub fn with_effect(mut a: LedAction, e: LedEffect) -> LedAction {
    let speed = a.speed();
    a.set(e, speed);
    match e {
        LedEffect::Breathing => (a.on_time, a.off_time) = (60, 60),
        LedEffect::Blink => (a.on_time, a.off_time) = (15, 15),
        _ => {}
    }
    a
}

/// A light one speed step faster or slower (the firmware stores 0 = fastest .. 3 = slowest).
pub fn with_speed_step(mut a: LedAction, faster: bool) -> LedAction {
    let speed = a.speed();
    let next = if faster {
        speed.saturating_sub(1)
    } else {
        (speed + 1).min(3)
    };
    a.set(a.effect(), next);
    a
}

/// Does holding the key repeat this action, as it would on a keyboard? Typing does (except
/// Windows-key shortcuts, which are system commands), volume and brightness steps do; anything
/// that opens or runs something never repeats.
pub fn repeats(a: &PcAction) -> bool {
    match a {
        PcAction::Keys { modifiers, keys } => {
            !keys.is_empty() && modifiers & (keycodes::MOD_LGUI | keycodes::MOD_RGUI) == 0
        }
        PcAction::Media { code } => matches!(code, 0x0A | 0x0B), // volume up / down
        PcAction::Brightness { step } => *step != 0,
        PcAction::PadControl { op } => matches!(
            *op,
            KeyAction::OP_BRIGHTNESS_UP
                | KeyAction::OP_BRIGHTNESS_DOWN
                | KeyAction::OP_SPEED_UP
                | KeyAction::OP_SPEED_DOWN
        ),
        PcAction::Dev { .. } | PcAction::Run { .. } | PcAction::Open { .. } => false,
    }
}

/// Launches happen on their own thread; a failure is left here for the worker to show.
static LAUNCH_ERROR: Mutex<Option<String>> = Mutex::new(None);

pub fn take_launch_error() -> Option<String> {
    LAUNCH_ERROR.lock().ok()?.take()
}

/// Why Windows did not start something, in plain words. `None`: nothing worth reporting
/// (code 5 on an administrator launch is the user answering "No" to the Windows prompt).
fn launch_problem(file: &str, code: isize, admin: bool) -> Option<String> {
    match code {
        5 if admin => None,
        2 | 3 => Some(format!(
            "Windows cannot find \"{file}\". Check the name or path."
        )),
        5 => Some(format!("Windows refused to start \"{file}\".")),
        31 => Some(format!("No program is set up to open \"{file}\".")),
        n => Some(format!("Windows could not start \"{file}\" (code {n}).")),
    }
}

/// Perform an action. Launches run on their own thread so a UAC prompt never stalls the pad.
pub fn perform(a: &PcAction) -> Result<Outcome, String> {
    match a {
        PcAction::Brightness { step } => Ok(Outcome::Brightness(*step)),
        PcAction::PadControl { op } => Ok(Outcome::Pad(*op)),
        PcAction::Keys { modifiers, keys } => {
            win::send_chord(*modifiers, keys)?;
            Ok(Outcome::Done)
        }
        PcAction::Media { code } => {
            match media_fallback(*code) {
                Some(MediaKey::Vk(vk)) => win::tap_vk(vk)?,
                Some(MediaKey::Chord(m, k)) => win::send_chord(m, &k)?,
                None => {
                    return Err(format!(
                        "{} cannot be performed by this PC",
                        keycodes::media_name(*code)
                    ))
                }
            }
            Ok(Outcome::Done)
        }
        PcAction::Dev { id } => {
            let (_, launch) = PRESETS
                .iter()
                .find(|(p, _)| p.id == id)
                .ok_or_else(|| format!("unknown tool {id}"))?;
            spawn_launch(
                launch.file.to_string(),
                launch.params.to_string(),
                launch.admin,
                launch.show,
                launch.fallback.map(|(f, p)| (f.to_string(), p.to_string())),
            );
            Ok(Outcome::Done)
        }
        PcAction::Run {
            command,
            admin,
            keep_open,
        } => {
            let command = command.trim();
            if command.is_empty() {
                return Err("The command is empty".into());
            }
            let params = format!("{} {command}", if *keep_open { "/k" } else { "/c" });
            spawn_launch("cmd.exe".into(), params, *admin, *keep_open, None);
            Ok(Outcome::Done)
        }
        PcAction::Open { target } => {
            let target = target.trim();
            if target.is_empty() {
                return Err("Nothing to open".into());
            }
            spawn_launch(target.to_string(), String::new(), false, true, None);
            Ok(Outcome::Done)
        }
    }
}

fn spawn_launch(
    file: String,
    params: String,
    admin: bool,
    show: bool,
    fallback: Option<(String, String)>,
) {
    std::thread::spawn(move || {
        let mut result = win::shell_execute(&file, &params, admin, show);
        if result.is_err() {
            if let Some((f, p)) = fallback {
                result = win::shell_execute(&f, &p, admin, show);
            }
        }
        if let Err(code) = result {
            if let Some(problem) = launch_problem(&file, code, admin) {
                if let Ok(mut slot) = LAUNCH_ERROR.lock() {
                    *slot = Some(problem);
                }
            }
        }
    });
}

enum MediaKey {
    Vk(u16),
    Chord(u8, Vec<u8>),
}

/// Vendor media codes → Windows virtual keys (or an equivalent shortcut).
fn media_fallback(code: u8) -> Option<MediaKey> {
    use keycodes::{MOD_LGUI, MOD_LSHIFT};
    Some(match code {
        0x05 => MediaKey::Chord(MOD_LGUI, vec![0x0A]), // Game bar: Win+G
        0x06 => MediaKey::Chord(MOD_LGUI | MOD_LSHIFT, vec![0x16]), // Screenshot: Win+Shift+S
        0x08 => MediaKey::Vk(0xAD),                    // mute
        0x0A => MediaKey::Vk(0xAF),                    // volume up
        0x0B => MediaKey::Vk(0xAE),                    // volume down
        0x0C => MediaKey::Vk(0xB3),                    // play / pause
        0x0D => MediaKey::Vk(0xB2),                    // stop
        0x0E => MediaKey::Vk(0xB1),                    // previous
        0x0F => MediaKey::Vk(0xB0),                    // next
        0x14 => MediaKey::Vk(0xB5),                    // media select
        0x15 => MediaKey::Vk(0xB4),                    // mail
        0x16 => MediaKey::Vk(0xB7),                    // calculator (launch app 2)
        0x17 => MediaKey::Vk(0xB6),                    // my computer (launch app 1)
        0x18 => MediaKey::Vk(0xAA),                    // browser search
        0x19 => MediaKey::Vk(0xAC),                    // browser home
        0x1A => MediaKey::Vk(0xA6),                    // browser back
        0x1B => MediaKey::Vk(0xA7),                    // browser forward
        0x1C => MediaKey::Vk(0xA9),                    // browser stop
        0x1D => MediaKey::Vk(0xA8),                    // browser refresh
        0x1E => MediaKey::Vk(0xAB),                    // browser favourites
        _ => return None,
    })
}

/// HID keyboard usage → Windows virtual key, and whether it is an "extended" key.
pub fn usage_to_vk(u: u8) -> Option<(u16, bool)> {
    Some(match u {
        0x04..=0x1D => (0x41 + (u - 0x04) as u16, false), // A-Z
        0x1E..=0x26 => (0x31 + (u - 0x1E) as u16, false), // 1-9
        0x27 => (0x30, false),                            // 0
        0x28 => (0x0D, false),                            // Enter
        0x29 => (0x1B, false),                            // Esc
        0x2A => (0x08, false),                            // Backspace
        0x2B => (0x09, false),                            // Tab
        0x2C => (0x20, false),                            // Space
        0x2D => (0xBD, false),                            // -
        0x2E => (0xBB, false),                            // =
        0x2F => (0xDB, false),                            // [
        0x30 => (0xDD, false),                            // ]
        0x31 => (0xDC, false),                            // \
        0x33 => (0xBA, false),                            // ;
        0x34 => (0xDE, false),                            // '
        0x35 => (0xC0, false),                            // `
        0x36 => (0xBC, false),                            // ,
        0x37 => (0xBE, false),                            // .
        0x38 => (0xBF, false),                            // /
        0x39 => (0x14, false),                            // Caps Lock
        0x3A..=0x45 => (0x70 + (u - 0x3A) as u16, false), // F1-F12
        0x46 => (0x2C, false),                            // Print Screen
        0x47 => (0x91, false),                            // Scroll Lock
        0x48 => (0x13, false),                            // Pause
        0x49 => (0x2D, true),                             // Insert
        0x4A => (0x24, true),                             // Home
        0x4B => (0x21, true),                             // Page Up
        0x4C => (0x2E, true),                             // Delete
        0x4D => (0x23, true),                             // End
        0x4E => (0x22, true),                             // Page Down
        0x4F => (0x27, true),                             // Right
        0x50 => (0x25, true),                             // Left
        0x51 => (0x28, true),                             // Down
        0x52 => (0x26, true),                             // Up
        0x53 => (0x90, true),                             // Num Lock
        0x54 => (0x6F, true),                             // keypad /
        0x55 => (0x6A, false),                            // keypad *
        0x56 => (0x6D, false),                            // keypad -
        0x57 => (0x6B, false),                            // keypad +
        0x58 => (0x0D, true),                             // keypad Enter
        0x59..=0x61 => (0x61 + (u - 0x59) as u16, false), // keypad 1-9
        0x62 => (0x60, false),                            // keypad 0
        0x63 => (0x6E, false),                            // keypad .
        0x32 | 0x64 => (0xE2, false),                     // the extra key on non-US keyboards
        0x65 => (0x5D, true),                             // Menu
        0x68..=0x73 => (0x7C + (u - 0x68) as u16, false), // F13-F24
        _ => return None,
    })
}

/// Modifier bits → virtual keys, in press order.
pub fn modifier_vks(m: u8) -> Vec<(u16, bool)> {
    let mut v = Vec::new();
    if m & (keycodes::MOD_LCTRL | keycodes::MOD_RCTRL) != 0 {
        v.push((0x11, false));
    }
    if m & (keycodes::MOD_LSHIFT | keycodes::MOD_RSHIFT) != 0 {
        v.push((0x10, false));
    }
    if m & (keycodes::MOD_LALT | keycodes::MOD_RALT) != 0 {
        v.push((0x12, false));
    }
    if m & (keycodes::MOD_LGUI | keycodes::MOD_RGUI) != 0 {
        v.push((0x5B, true));
    }
    v
}

#[cfg(windows)]
mod win {
    use super::{modifier_vks, usage_to_vk};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
        KEYEVENTF_KEYUP,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

    fn key(vk: u16, extended: bool, up: bool) -> INPUT {
        let mut flags = 0;
        if extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn send(inputs: &[INPUT]) -> Result<(), String> {
        let n = unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            )
        };
        if n as usize == inputs.len() {
            Ok(())
        } else {
            Err("Windows refused the simulated key press".into())
        }
    }

    pub fn send_chord(modifiers: u8, keys: &[u8]) -> Result<(), String> {
        let mods = modifier_vks(modifiers);
        // Never type half a shortcut: a key this PC cannot simulate is a failure, not a skip.
        let main: Vec<(u16, bool)> = keys
            .iter()
            .map(|&u| usage_to_vk(u).ok_or(u))
            .collect::<Result<_, u8>>()
            .map_err(|u| format!("Click Widget cannot type key code 0x{u:02X} on this PC"))?;
        if mods.is_empty() && main.is_empty() {
            return Ok(());
        }
        let mut seq = Vec::new();
        seq.extend(mods.iter().map(|&(vk, e)| key(vk, e, false)));
        seq.extend(main.iter().map(|&(vk, e)| key(vk, e, false)));
        seq.extend(main.iter().rev().map(|&(vk, e)| key(vk, e, true)));
        seq.extend(mods.iter().rev().map(|&(vk, e)| key(vk, e, true)));
        send(&seq)
    }

    pub fn tap_vk(vk: u16) -> Result<(), String> {
        send(&[key(vk, true, false), key(vk, true, true)])
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// `ShellExecuteW`: the "runas" verb shows the UAC prompt for administrator rights.
    /// The error is Windows' code: 2/3 not found, 5 refused (or the UAC prompt declined), 31 no
    /// program for this file type.
    pub fn shell_execute(file: &str, params: &str, admin: bool, show: bool) -> Result<(), isize> {
        let verb = wide(if admin { "runas" } else { "open" });
        let file_w = wide(file);
        let params_w = wide(params);
        let r = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file_w.as_ptr(),
                if params.is_empty() {
                    std::ptr::null()
                } else {
                    params_w.as_ptr()
                },
                std::ptr::null(),
                if show { SW_SHOWNORMAL } else { SW_HIDE },
            )
        };
        // Values above 32 mean success; below is an error code (5 = refused, 2 = not found).
        if r as isize > 32 {
            Ok(())
        } else {
            Err(r as isize)
        }
    }
}

#[cfg(not(windows))]
mod win {
    pub fn send_chord(_m: u8, _k: &[u8]) -> Result<(), String> {
        Err("only on Windows".into())
    }
    pub fn tap_vk(_vk: u16) -> Result<(), String> {
        Err("only on Windows".into())
    }
    pub fn shell_execute(_f: &str, _p: &str, _a: bool, _s: bool) -> Result<(), isize> {
        Err(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_has_a_unique_id_and_describes_itself() {
        let ids: Vec<&str> = PRESETS.iter().map(|(p, _)| p.id).collect();
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(ids.len(), sorted.len());
        for id in ids {
            assert!(!describe(&PcAction::Dev { id: id.into() }).starts_with("unknown"));
        }
        assert!(catalog()
            .iter()
            .any(|p| p.id == "terminal_admin" && p.admin));
    }

    #[test]
    fn pad_actions_translate_for_emulation() {
        let copy = KeyAction::keyboard(keycodes::MOD_LCTRL, &[0x06]);
        assert_eq!(
            from_key_action(&copy),
            Some(PcAction::Keys {
                modifiers: keycodes::MOD_LCTRL,
                keys: vec![0x06]
            })
        );
        assert_eq!(from_key_action(&KeyAction::none()), None);
        assert_eq!(
            from_key_action(&KeyAction::media(0x0A)),
            Some(PcAction::Media { code: 0x0A })
        );
        // Every light control the panel offers is done by Click Widget too.
        for op in [
            KeyAction::OP_BRIGHTNESS_UP,
            KeyAction::OP_BRIGHTNESS_DOWN,
            KeyAction::OP_LIGHTS_TOGGLE,
            KeyAction::OP_EFFECT_NEXT,
        ] {
            assert_eq!(
                from_key_action(&KeyAction::control(op)),
                Some(PcAction::PadControl { op })
            );
        }
        // Restarting the pad is left to the pad; mouse and tap/hold cannot be done by the PC.
        assert_eq!(from_key_action(&KeyAction::control(0x00)), None);
        let mouse = KeyAction {
            mode: KeyAction::MODE_MOUSE,
            reserved: [0; 3],
            val: [1, 0, 0, 0],
        };
        let tap_hold = KeyAction {
            mode: KeyAction::MODE_TAP_HOLD,
            ..mouse
        };
        let layer_key = KeyAction {
            mode: KeyAction::MODE_FN,
            ..mouse
        };
        // This PC cannot reproduce them, but the pad still does them itself...
        assert!(!emulates(&mouse) && !emulates(&tap_hold));
        assert!(widget_can_do(&mouse) && widget_can_do(&tap_hold));
        // ...except layer keys, which would move the pad off Click Widget's layer.
        assert!(!widget_can_do(&layer_key));
        assert!(widget_can_do(&KeyAction::none()) && emulates(&copy));
    }

    #[test]
    fn only_what_this_pc_cannot_do_stays_on_the_pad() {
        let copy = KeyAction::keyboard(keycodes::MOD_LCTRL, &[0x06]);
        let volume_up = KeyAction::media(0x0A);
        let screen_brighter = KeyAction::media(0x01); // no Windows key for it
        let mouse = KeyAction {
            mode: KeyAction::MODE_MOUSE,
            reserved: [0; 3],
            val: [1, 0, 0, 0],
        };
        // Click Widget performs these, so on its layer they are silent.
        assert_eq!(widget_layer_action(&copy, false), KeyAction::none());
        assert_eq!(widget_layer_action(&volume_up, false), KeyAction::none());
        // The pad keeps doing these itself.
        assert!(!emulates(&screen_brighter));
        assert_eq!(
            widget_layer_action(&screen_brighter, false),
            screen_brighter
        );
        assert_eq!(widget_layer_action(&mouse, false), mouse);
        // A PC action always wins, and layer keys never run on Click Widget's layer.
        assert_eq!(
            widget_layer_action(&screen_brighter, true),
            KeyAction::none()
        );
        let layer_key = KeyAction {
            mode: KeyAction::MODE_SW,
            ..mouse
        };
        assert_eq!(widget_layer_action(&layer_key, false), KeyAction::none());
    }

    #[test]
    fn next_light_effect_cycles_and_keeps_the_colour() {
        let mut a = LedAction {
            mode: 0,
            event: 1,
            on_time: 0,
            off_time: 0,
            color: clicker::model::Rgb::new(10, 20, 30),
            color_table: 0,
        };
        a.set(LedEffect::Static, 2);
        let b = with_effect(a, next_effect(a.effect()));
        assert_eq!(b.effect(), LedEffect::Breathing);
        assert_eq!((b.on_time, b.off_time, b.speed()), (60, 60, 2));
        assert_eq!((b.color, b.event), (a.color, a.event));
        let c = with_effect(b, next_effect(b.effect()));
        assert_eq!(c.effect(), LedEffect::Blink);
        assert_eq!(next_effect(c.effect()), LedEffect::Static);
        assert_eq!(next_effect(LedEffect::Gradient), LedEffect::Static);
        // Speed steps stop at the ends.
        assert_eq!(with_speed_step(b, true).speed(), 1);
        assert_eq!(with_speed_step(with_speed_step(b, false), false).speed(), 3);
        assert_eq!(
            with_speed_step(with_effect(b, LedEffect::Blink), true).effect(),
            LedEffect::Blink
        );
    }

    #[test]
    fn only_keyboard_like_actions_repeat_when_held() {
        let keys = |modifiers, k: u8| PcAction::Keys {
            modifiers,
            keys: vec![k],
        };
        assert!(repeats(&keys(keycodes::MOD_LCTRL, 0x1D))); // Ctrl+Z
        assert!(!repeats(&keys(keycodes::MOD_LGUI, 0x0F))); // Win+L
        assert!(repeats(&PcAction::Media { code: 0x0A })); // volume up
        assert!(!repeats(&PcAction::Media { code: 0x0C })); // play / pause
        assert!(repeats(&PcAction::Brightness { step: -20 }));
        assert!(!repeats(&PcAction::Brightness { step: 0 })); // lights on/off
        assert!(repeats(&PcAction::PadControl {
            op: KeyAction::OP_BRIGHTNESS_UP
        }));
        assert!(!repeats(&PcAction::PadControl {
            op: KeyAction::OP_EFFECT_NEXT
        }));
        assert!(!repeats(&PcAction::Dev {
            id: "terminal_admin".into()
        }));
        assert!(!repeats(&PcAction::Run {
            command: "git pull".into(),
            admin: false,
            keep_open: true
        }));
    }

    #[test]
    fn launch_failures_are_explained_and_a_declined_prompt_is_not_an_error() {
        assert_eq!(launch_problem("wt.exe", 5, true), None);
        assert!(launch_problem("nope.exe", 2, false)
            .unwrap()
            .contains("cannot find"));
        assert!(launch_problem("x.zzz", 31, false)
            .unwrap()
            .contains("No program"));
        assert!(launch_problem("x", 8, true).unwrap().contains("code 8"));
    }

    #[test]
    fn key_mapping_covers_letters_digits_and_function_keys() {
        assert_eq!(usage_to_vk(0x59), Some((0x61, false))); // keypad 1
        assert_eq!(usage_to_vk(0x62), Some((0x60, false))); // keypad 0
        assert_eq!(usage_to_vk(0x06), Some((0x43, false))); // C
        assert_eq!(usage_to_vk(0x27), Some((0x30, false))); // 0
        assert_eq!(usage_to_vk(0x45), Some((0x7B, false))); // F12
        assert_eq!(usage_to_vk(0x73), Some((0x87, false))); // F24
        assert_eq!(usage_to_vk(0x50), Some((0x25, true))); // Left, extended
        assert_eq!(
            modifier_vks(keycodes::MOD_LCTRL | keycodes::MOD_LSHIFT),
            vec![(0x11, false), (0x10, false)]
        );
    }

    #[test]
    fn actions_round_trip_as_json() {
        for a in [
            PcAction::Dev {
                id: "cmd_admin".into(),
            },
            PcAction::Run {
                command: "git status".into(),
                admin: false,
                keep_open: true,
            },
            PcAction::Open {
                target: "https://github.com".into(),
            },
            PcAction::Keys {
                modifiers: 3,
                keys: vec![0x29],
            },
            PcAction::Brightness { step: -20 },
            PcAction::PadControl { op: 0x14 },
        ] {
            let s = serde_json::to_string(&a).unwrap();
            assert_eq!(serde_json::from_str::<PcAction>(&s).unwrap(), a);
        }
        assert!(perform(&PcAction::Run {
            command: "  ".into(),
            admin: false,
            keep_open: false
        })
        .is_err());
    }
}
