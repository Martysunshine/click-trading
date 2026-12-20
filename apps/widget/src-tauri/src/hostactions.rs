//! Actions Click Widget performs on this PC (the pad's firmware cannot): typing a shortcut,
//! pressing a media key, launching tools (optionally as administrator), running a command,
//! opening a program, folder or link.
//!
//! These need Click Widget running. Anything the pad can do by itself stays on the pad, so it
//! also works on other computers.
//!
//! Windows types through `SendInput` and starts things with `ShellExecuteW`. macOS and Linux
//! type through enigo (CGEvent on macOS, which needs the Accessibility permission; the X11
//! XTest extension on Linux) and start things with `open`, `xdg-open`, a terminal, `osascript`
//! or `pkexec`. Each system has its own developer tools; a tool from another system's
//! configuration says what it is and that it is not available here.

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
    /// Your own command line, run through `cmd` on Windows and `sh` on macOS and Linux.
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

/// This system's name, as messages use it.
const OS_NAME: &str = if cfg!(windows) {
    "Windows"
} else if cfg!(target_os = "macos") {
    "macOS"
} else {
    "Linux"
};

#[derive(Debug, Clone, Serialize)]
pub struct DevPreset {
    pub id: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub detail: &'static str,
    /// Asks for administrator rights first (Windows: a UAC prompt; macOS and Linux: your
    /// password).
    pub admin: bool,
}

// -- Developer tools: Windows -------------------------------------------------------------------

#[cfg(windows)]
struct Launch {
    file: &'static str,
    params: &'static str,
    admin: bool,
    show: bool,
    /// Tried if `file` cannot be started (e.g. Windows Terminal not installed).
    fallback: Option<(&'static str, &'static str)>,
}

#[cfg(windows)]
const fn l(file: &'static str, params: &'static str, admin: bool) -> Launch {
    Launch {
        file,
        params,
        admin,
        show: true,
        fallback: None,
    }
}

#[cfg(windows)]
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

// -- Developer tools: macOS and Linux -----------------------------------------------------------
//
// Ids match the Windows ones wherever the tool does the same job (Activity Monitor and System
// Monitor are `task_manager`, System Settings is `control_panel`), so a configuration made on one
// system keeps working on another.

#[cfg(not(windows))]
use unix::Start;

#[cfg(not(windows))]
const fn tool(
    id: &'static str,
    group: &'static str,
    label: &'static str,
    detail: &'static str,
    admin: bool,
) -> DevPreset {
    DevPreset {
        id,
        group,
        label,
        detail,
        admin,
    }
}

#[cfg(not(windows))]
const fn app(programs: &'static [&'static [&'static str]]) -> Start {
    Start::App {
        programs,
        or_in_terminal: None,
    }
}

#[cfg(any(target_os = "macos", all(test, not(windows))))]
const MACOS: &[(DevPreset, Start)] = &[
    (
        tool(
            "terminal",
            "Terminals",
            "Terminal",
            "A new Terminal window",
            false,
        ),
        Start::Terminal(""),
    ),
    (
        tool(
            "terminal_admin",
            "Terminals",
            "Root shell",
            "sudo -i in Terminal",
            true,
        ),
        Start::Terminal("sudo -i"),
    ),
    (
        tool(
            "claude",
            "Terminals",
            "Claude Code",
            "claude in Terminal",
            false,
        ),
        Start::Terminal("claude"),
    ),
    (
        tool(
            "task_manager",
            "System",
            "Activity Monitor",
            "Processes, CPU and memory",
            false,
        ),
        app(&[&["open", "-b", "com.apple.ActivityMonitor"]]),
    ),
    (
        tool(
            "control_panel",
            "System",
            "System Settings",
            "macOS settings",
            false,
        ),
        app(&[&["open", "-b", "com.apple.systempreferences"]]),
    ),
    (
        tool("event_viewer", "System", "Console", "System logs", false),
        app(&[&["open", "-b", "com.apple.Console"]]),
    ),
    (
        tool(
            "disk_utility",
            "System",
            "Disk Utility",
            "Disks and volumes",
            false,
        ),
        app(&[&["open", "-b", "com.apple.DiskUtility"]]),
    ),
    (
        tool(
            "keychain",
            "System",
            "Keychain Access",
            "Passwords and certificates",
            false,
        ),
        app(&[&["open", "-b", "com.apple.keychainaccess"]]),
    ),
    (
        tool(
            "hosts_admin",
            "Network",
            "Edit hosts file",
            "sudo nano /etc/hosts in Terminal",
            true,
        ),
        Start::Terminal("sudo nano /etc/hosts"),
    ),
    (
        tool(
            "flush_dns",
            "Network",
            "Flush DNS",
            "dscacheutil -flushcache (asks for your password)",
            true,
        ),
        Start::Admin("dscacheutil -flushcache; killall -HUP mDNSResponder"),
    ),
    (
        tool("vscode", "Tools", "VS Code", "Visual Studio Code", false),
        app(&[&["open", "-b", "com.microsoft.VSCode"], &["code"]]),
    ),
    (
        tool("files", "Tools", "Finder", "Your home folder", false),
        Start::Open("~"),
    ),
];

#[cfg(any(all(unix, not(target_os = "macos")), all(test, not(windows))))]
const LINUX: &[(DevPreset, Start)] = &[
    (
        tool(
            "terminal",
            "Terminals",
            "Terminal",
            "Your default terminal",
            false,
        ),
        Start::Terminal(""),
    ),
    (
        tool(
            "terminal_admin",
            "Terminals",
            "Root shell",
            "sudo -i in a terminal",
            true,
        ),
        Start::Terminal("sudo -i"),
    ),
    (
        tool(
            "claude",
            "Terminals",
            "Claude Code",
            "claude in a terminal",
            false,
        ),
        Start::Terminal("claude"),
    ),
    (
        tool(
            "task_manager",
            "System",
            "System Monitor",
            "Processes, CPU and memory",
            false,
        ),
        Start::App {
            programs: &[
                &["gnome-system-monitor"],
                &["plasma-systemmonitor"],
                &["ksysguard"],
                &["xfce4-taskmanager"],
                &["mate-system-monitor"],
            ],
            or_in_terminal: Some("htop || top"),
        },
    ),
    (
        tool(
            "control_panel",
            "System",
            "Settings",
            "Desktop settings",
            false,
        ),
        app(&[
            &["gnome-control-center"],
            &["systemsettings"],
            &["systemsettings5"],
            &["xfce4-settings-manager"],
            &["cinnamon-settings"],
            &["mate-control-center"],
        ]),
    ),
    (
        tool(
            "event_viewer",
            "System",
            "Logs",
            "System logs (journalctl)",
            false,
        ),
        Start::App {
            programs: &[&["gnome-logs"], &["ksystemlog"]],
            or_in_terminal: Some("journalctl -b -e"),
        },
    ),
    (
        tool(
            "hosts_admin",
            "Network",
            "Edit hosts file",
            "sudoedit /etc/hosts in a terminal",
            true,
        ),
        Start::Terminal("sudoedit /etc/hosts"),
    ),
    (
        tool(
            "flush_dns",
            "Network",
            "Flush DNS",
            "resolvectl flush-caches (asks for your password)",
            true,
        ),
        Start::Admin("resolvectl flush-caches"),
    ),
    (
        tool(
            "vscode",
            "Tools",
            "VS Code",
            "code (VS Code on PATH)",
            false,
        ),
        app(&[&["code"]]),
    ),
    (
        tool("files", "Tools", "Files", "Your home folder", false),
        Start::Open("~"),
    ),
];

#[cfg(target_os = "macos")]
const PRESETS: &[(DevPreset, Start)] = MACOS;
#[cfg(all(unix, not(target_os = "macos")))]
const PRESETS: &[(DevPreset, Start)] = LINUX;

/// Every tool id any system offers, with its name, so a tool from another system's configuration
/// says what it is and that it is not available here, rather than "unknown tool".
const KNOWN_TOOLS: &[(&str, &str)] = &[
    ("terminal", "Terminal"),
    ("terminal_admin", "Terminal (Admin)"),
    ("powershell", "PowerShell"),
    ("powershell_admin", "PowerShell (Admin)"),
    ("cmd", "Command Prompt"),
    ("cmd_admin", "Command Prompt (Admin)"),
    ("claude", "Claude Code"),
    ("task_manager", "Task Manager"),
    ("resource_monitor", "Resource Monitor"),
    ("device_manager", "Device Manager"),
    ("services", "Services"),
    ("event_viewer", "Event Viewer"),
    ("env_vars", "Environment Variables"),
    ("registry", "Registry Editor"),
    ("control_panel", "Control Panel"),
    ("hosts_admin", "Edit hosts file"),
    ("flush_dns", "Flush DNS"),
    ("ipconfig", "IP configuration"),
    ("vscode", "VS Code"),
    ("restart_explorer", "Restart Explorer"),
    ("disk_utility", "Disk Utility"),
    ("keychain", "Keychain Access"),
    ("files", "Files"),
];

pub fn catalog() -> Vec<DevPreset> {
    PRESETS.iter().map(|(p, _)| p.clone()).collect()
}

/// One of this system's tools by id; a tool from another system, or no tool at all, is
/// explained.
fn find_tool<T>(
    presets: &'static [(DevPreset, T)],
    id: &str,
) -> Result<&'static (DevPreset, T), String> {
    presets.iter().find(|(p, _)| p.id == id).ok_or_else(|| {
        match KNOWN_TOOLS.iter().find(|(known, _)| *known == id) {
            Some((_, name)) => format!("{name} is not available on {OS_NAME}"),
            None => format!("unknown tool {id}"),
        }
    })
}

pub fn describe(a: &PcAction) -> String {
    match a {
        PcAction::Keys { modifiers, keys } => keycodes::chord(*modifiers, keys),
        PcAction::Media { code } => keycodes::media_name(*code),
        PcAction::Dev { id } => find_tool(PRESETS, id)
            .map(|(p, _)| p.label.to_string())
            .unwrap_or_else(|why| why),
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
    reproducible(k, typing_available())
}

/// [`emulates`], given whether this system lets Click Widget type at all right now. When it
/// does not (a Linux Wayland session, a Mac without the Accessibility permission), shortcut and
/// media keys stay on the pad, which sends them itself.
fn reproducible(k: &KeyAction, typing: bool) -> bool {
    if *k == KeyAction::none() {
        return true;
    }
    match from_key_action(k) {
        Some(PcAction::Keys { keys, .. }) => typing && keys.iter().all(|&u| can_type(u)),
        Some(PcAction::Media { code }) => typing && can_press(code),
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
    layer_action(own, has_pc_action, emulates(own))
}

fn layer_action(own: &KeyAction, has_pc_action: bool, emulated: bool) -> KeyAction {
    if has_pc_action || emulated || is_layer_key(own) {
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

/// Launches (and typing on macOS) happen on another thread; a failure is left here for the
/// worker to show.
static LAUNCH_ERROR: Mutex<Option<String>> = Mutex::new(None);

pub fn take_launch_error() -> Option<String> {
    LAUNCH_ERROR.lock().ok()?.take()
}

/// Leave a problem for the worker to show.
fn report(problem: String) {
    if let Ok(mut slot) = LAUNCH_ERROR.lock() {
        *slot = Some(problem);
    }
}

/// Why Windows did not start something, in plain words. `None`: nothing worth reporting
/// (code 5 on an administrator launch is the user answering "No" to the Windows prompt).
#[cfg(windows)]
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

/// Perform an action. Launches run on their own thread so a password prompt never stalls the
/// pad.
pub fn perform(a: &PcAction) -> Result<Outcome, String> {
    match a {
        PcAction::Brightness { step } => Ok(Outcome::Brightness(*step)),
        PcAction::PadControl { op } => Ok(Outcome::Pad(*op)),
        PcAction::Keys { modifiers, keys } => {
            type_chord(*modifiers, keys)?;
            Ok(Outcome::Done)
        }
        PcAction::Media { code } => {
            press_media(*code)?;
            Ok(Outcome::Done)
        }
        PcAction::Dev { id } => {
            let (preset, how) = find_tool(PRESETS, id)?;
            start_tool(preset, how);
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
            run_command(command, *admin, *keep_open);
            Ok(Outcome::Done)
        }
        PcAction::Open { target } => {
            let target = target.trim();
            if target.is_empty() {
                return Err("Nothing to open".into());
            }
            open_target(target);
            Ok(Outcome::Done)
        }
    }
}

/// Let go of the typing connection before quitting (Linux: gives back the key codes it borrowed
/// for characters the keyboard layout lacks).
pub fn release_input() {
    #[cfg(not(windows))]
    input::release();
}

/// macOS types on the main thread (it reads keyboard layouts only there); `run` hands work to
/// it. Set once at start-up.
#[cfg(target_os = "macos")]
pub use input::set_main_thread;

// -- What each system can do, and how ----------------------------------------------------------

/// Can this system type shortcuts and media keys at all right now? Windows always can; Linux
/// needs an X11 session, macOS the Accessibility permission.
#[cfg(windows)]
pub fn typing_available() -> bool {
    true
}

#[cfg(windows)]
fn can_type(u: u8) -> bool {
    usage_to_vk(u).is_some()
}

#[cfg(windows)]
fn can_press(code: u8) -> bool {
    media_fallback(code).is_some()
}

#[cfg(windows)]
fn type_chord(modifiers: u8, keys: &[u8]) -> Result<(), String> {
    win::send_chord(modifiers, keys)
}

#[cfg(windows)]
fn press_media(code: u8) -> Result<(), String> {
    match media_fallback(code) {
        Some(MediaKey::Vk(vk)) => win::tap_vk(vk),
        Some(MediaKey::Chord(m, k)) => win::send_chord(m, &k),
        None => Err(format!(
            "{} cannot be performed by this PC",
            keycodes::media_name(code)
        )),
    }
}

#[cfg(windows)]
fn start_tool(_preset: &DevPreset, launch: &Launch) {
    spawn_launch(
        launch.file.to_string(),
        launch.params.to_string(),
        launch.admin,
        launch.show,
        launch.fallback.map(|(f, p)| (f.to_string(), p.to_string())),
    );
}

#[cfg(windows)]
fn run_command(command: &str, admin: bool, keep_open: bool) {
    let params = format!("{} {command}", if keep_open { "/k" } else { "/c" });
    spawn_launch("cmd.exe".into(), params, admin, keep_open, None);
}

#[cfg(windows)]
fn open_target(target: &str) {
    spawn_launch(target.to_string(), String::new(), false, true, None);
}

#[cfg(not(windows))]
pub fn typing_available() -> bool {
    input::available()
}

#[cfg(not(windows))]
fn can_type(u: u8) -> bool {
    input::stroke(u).is_some()
}

#[cfg(not(windows))]
fn can_press(code: u8) -> bool {
    input::media(code).is_some()
}

#[cfg(not(windows))]
fn type_chord(modifiers: u8, keys: &[u8]) -> Result<(), String> {
    input::send_chord(modifiers, keys)
}

#[cfg(not(windows))]
fn press_media(code: u8) -> Result<(), String> {
    input::press_media(code)
}

#[cfg(not(windows))]
fn start_tool(preset: &DevPreset, how: &Start) {
    unix::start_tool(preset.label, how);
}

#[cfg(not(windows))]
fn run_command(command: &str, admin: bool, keep_open: bool) {
    unix::run_command(command, admin, keep_open);
}

#[cfg(not(windows))]
fn open_target(target: &str) {
    unix::open(target);
}

#[cfg(windows)]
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
                report(problem);
            }
        }
    });
}

#[cfg(windows)]
enum MediaKey {
    Vk(u16),
    Chord(u8, Vec<u8>),
}

/// Vendor media codes → Windows virtual keys (or an equivalent shortcut).
#[cfg(windows)]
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
#[cfg(windows)]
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
#[cfg(windows)]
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

// -- Typing on macOS and Linux -----------------------------------------------------------------

#[cfg(not(windows))]
mod input {
    //! Shortcuts and media keys through enigo: CGEvent on macOS, XTest on Linux.
    //!
    //! Character keys are typed by what they mean, not where they sit, as the Windows code does:
    //! "Ctrl+Z" types Z whatever the keyboard layout. Linux finds the key for a character in the
    //! X keymap (enigo borrows a spare key code if the layout has none); macOS looks it up in the
    //! ASCII-capable layout, the one macOS itself uses for shortcuts.

    use clicker::keycodes::{
        self, MOD_LALT, MOD_LCTRL, MOD_LGUI, MOD_LSHIFT, MOD_RALT, MOD_RCTRL, MOD_RGUI, MOD_RSHIFT,
    };
    use enigo::{Direction, Enigo, Key, Keyboard};

    #[cfg(target_os = "macos")]
    pub use backend::set_main_thread;

    /// What one HID keyboard usage becomes.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Stroke {
        /// A character key, looked up in the keyboard layout when it is typed.
        Char(char),
        /// A key with a name of its own (Enter, F5, Page Up, keypad 1, ...).
        Named(Key),
        /// A key by its position: the extra key next to left Shift on ISO keyboards.
        Raw(u16),
    }

    /// What a vendor media code becomes.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Media {
        Named(Key),
        /// A shortcut that does the same job (the screenshot toolbar).
        #[cfg(target_os = "macos")]
        Chord(u8, Vec<u8>),
    }

    /// A stroke ready to send: a key enigo knows, or a key code.
    #[derive(Debug, Clone, Copy)]
    enum Press {
        Key(Key),
        Raw(u16),
    }

    const NUMPAD: [Key; 10] = [
        Key::Numpad0,
        Key::Numpad1,
        Key::Numpad2,
        Key::Numpad3,
        Key::Numpad4,
        Key::Numpad5,
        Key::Numpad6,
        Key::Numpad7,
        Key::Numpad8,
        Key::Numpad9,
    ];

    /// HID keyboard usage → what to type, by meaning (as `usage_to_vk` does on Windows).
    /// `None`: this system has no such key, so the pad keeps sending it itself.
    pub fn stroke(u: u8) -> Option<Stroke> {
        use Stroke::{Char, Named};
        Some(match u {
            0x04..=0x1D => Char((b'a' + (u - 0x04)) as char), // A-Z
            0x1E..=0x26 => Char((b'1' + (u - 0x1E)) as char), // 1-9
            0x27 => Char('0'),
            0x28 => Named(Key::Return),
            0x29 => Named(Key::Escape),
            0x2A => Named(Key::Backspace),
            0x2B => Named(Key::Tab),
            0x2C => Named(Key::Space),
            0x2D => Char('-'),
            0x2E => Char('='),
            0x2F => Char('['),
            0x30 => Char(']'),
            0x31 => Char('\\'),
            0x33 => Char(';'),
            0x34 => Char('\''),
            0x35 => Char('`'),
            0x36 => Char(','),
            0x37 => Char('.'),
            0x38 => Char('/'),
            0x39 => Named(Key::CapsLock),
            0x3A..=0x45 => Named(function_key(u - 0x3A + 1)?), // F1-F12
            0x4A => Named(Key::Home),
            0x4B => Named(Key::PageUp),
            0x4C => Named(Key::Delete),
            0x4D => Named(Key::End),
            0x4E => Named(Key::PageDown),
            0x4F => Named(Key::RightArrow),
            0x50 => Named(Key::LeftArrow),
            0x51 => Named(Key::DownArrow),
            0x52 => Named(Key::UpArrow),
            0x54 => Named(Key::Divide),
            0x55 => Named(Key::Multiply),
            0x56 => Named(Key::Subtract),
            0x57 => Named(Key::Add),
            0x58 => backend::KEYPAD_ENTER,
            0x59..=0x61 => Named(NUMPAD[(u - 0x58) as usize]), // keypad 1-9
            0x62 => Named(Key::Numpad0),
            0x63 => Named(Key::Decimal),
            0x32 | 0x64 => Stroke::Raw(backend::ISO_KEY), // the extra key on non-US keyboards
            0x68..=0x73 => Named(function_key(u - 0x68 + 13)?), // F13-F24
            _ => return backend::extra_key(u),
        })
    }

    fn function_key(n: u8) -> Option<Key> {
        Some(match n {
            1 => Key::F1,
            2 => Key::F2,
            3 => Key::F3,
            4 => Key::F4,
            5 => Key::F5,
            6 => Key::F6,
            7 => Key::F7,
            8 => Key::F8,
            9 => Key::F9,
            10 => Key::F10,
            11 => Key::F11,
            12 => Key::F12,
            13 => Key::F13,
            14 => Key::F14,
            15 => Key::F15,
            16 => Key::F16,
            17 => Key::F17,
            18 => Key::F18,
            19 => Key::F19,
            20 => Key::F20,
            // Macs stop at F20.
            #[cfg(not(target_os = "macos"))]
            21 => Key::F21,
            #[cfg(not(target_os = "macos"))]
            22 => Key::F22,
            #[cfg(not(target_os = "macos"))]
            23 => Key::F23,
            #[cfg(not(target_os = "macos"))]
            24 => Key::F24,
            _ => return None,
        })
    }

    /// Vendor media codes → this system's media keys, or a shortcut that does the same job.
    pub fn media(code: u8) -> Option<Media> {
        Some(match code {
            0x08 => Media::Named(Key::VolumeMute),
            0x0A => Media::Named(Key::VolumeUp),
            0x0B => Media::Named(Key::VolumeDown),
            0x0C => Media::Named(Key::MediaPlayPause),
            0x0E => Media::Named(Key::MediaPrevTrack),
            0x0F => Media::Named(Key::MediaNextTrack),
            _ => return backend::media(code),
        })
    }

    /// Modifier bits → keys, in press order: Ctrl, Shift, Alt (Option), then the GUI key (Cmd
    /// on macOS, Super on Linux).
    fn modifier_keys(m: u8) -> Vec<Key> {
        let mut v = Vec::new();
        if m & (MOD_LCTRL | MOD_RCTRL) != 0 {
            v.push(Key::Control);
        }
        if m & (MOD_LSHIFT | MOD_RSHIFT) != 0 {
            v.push(Key::Shift);
        }
        if m & (MOD_LALT | MOD_RALT) != 0 {
            v.push(Key::Alt);
        }
        if m & (MOD_LGUI | MOD_RGUI) != 0 {
            v.push(Key::Meta);
        }
        v
    }

    /// Can Click Widget type here at all right now (Linux: an X11 session; macOS: the
    /// Accessibility permission)?
    pub fn available() -> bool {
        backend::available()
    }

    pub fn release() {
        backend::release();
    }

    pub fn send_chord(modifiers: u8, keys: &[u8]) -> Result<(), String> {
        // Never type half a shortcut: a key this system cannot type is a failure, not a skip.
        let strokes = keys
            .iter()
            .map(|&u| {
                stroke(u).ok_or_else(|| {
                    format!(
                        "Click Widget cannot type {} on {}",
                        keycodes::key_name(u),
                        super::OS_NAME
                    )
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mods = modifier_keys(modifiers);
        if mods.is_empty() && strokes.is_empty() {
            return Ok(());
        }
        backend::run(move |e| chord(e, &mods, &strokes))
    }

    pub fn press_media(code: u8) -> Result<(), String> {
        match media(code) {
            Some(Media::Named(key)) => {
                backend::run(move |e| e.key(key, Direction::Click).map_err(typing_failed))
            }
            #[cfg(target_os = "macos")]
            Some(Media::Chord(m, keys)) => send_chord(m, &keys),
            None => Err(format!(
                "{} is not available on {}",
                keycodes::media_name(code),
                super::OS_NAME
            )),
        }
    }

    /// Press the modifiers, then the keys, and let go in reverse order. If anything fails on
    /// the way, the backend drops the connection, which lets go of every key still held.
    fn chord(e: &mut Enigo, mods: &[Key], strokes: &[Stroke]) -> Result<(), String> {
        let layout = backend::layout();
        let keys = strokes
            .iter()
            .map(|&s| layout.resolve(s))
            .collect::<Option<Vec<Press>>>()
            .ok_or("Click Widget could not find that key in the keyboard layout")?;
        for &m in mods {
            e.key(m, Direction::Press).map_err(typing_failed)?;
        }
        for &k in &keys {
            press(e, k, Direction::Press)?;
        }
        for &k in keys.iter().rev() {
            press(e, k, Direction::Release)?;
        }
        for &m in mods.iter().rev() {
            e.key(m, Direction::Release).map_err(typing_failed)?;
        }
        Ok(())
    }

    fn press(e: &mut Enigo, p: Press, d: Direction) -> Result<(), String> {
        match p {
            Press::Key(k) => e.key(k, d),
            Press::Raw(code) => e.raw(code, d),
        }
        .map_err(typing_failed)
    }

    fn typing_failed(e: enigo::InputError) -> String {
        format!("Click Widget could not type on {}: {e}", super::OS_NAME)
    }

    /// The character each Mac key code types on a US keyboard (`kVK_ANSI_A` is 0, `kVK_ANSI_S`
    /// is 1, ...; a space where a key types no character), for a character the keyboard layout
    /// does not have.
    #[cfg(any(target_os = "macos", test))]
    const ANSI_KEYS: &str = "asdfhgzxcv bqweryt123465=97-80]ou[ip lj'k;\\,/nm.  `";

    #[cfg(any(target_os = "macos", test))]
    pub fn ansi_key(c: char) -> Option<u16> {
        if c == ' ' {
            return None;
        }
        ANSI_KEYS.chars().position(|k| k == c).map(|i| i as u16)
    }

    /// Linux: XTest on the X11 display, on the calling thread.
    #[cfg(not(target_os = "macos"))]
    mod backend {
        use std::sync::Mutex;

        use enigo::{Enigo, Key, Settings};

        use super::{Media, Press, Stroke};

        /// The keypad's Enter key (the `KP_Enter` keysym).
        pub const KEYPAD_ENTER: Stroke = Stroke::Named(Key::Other(0xFF8D));
        /// The extra key next to left Shift on ISO keyboards (X key code of `KEY_102ND`).
        pub const ISO_KEY: u16 = 94;

        /// Keys Linux has that Macs do not.
        pub fn extra_key(u: u8) -> Option<Stroke> {
            Some(Stroke::Named(match u {
                0x46 => Key::PrintScr,
                0x47 => Key::ScrollLock,
                0x48 => Key::Pause,
                0x49 => Key::Insert,
                0x53 => Key::Numlock,
                0x65 => Key::LMenu, // the Menu key
                _ => return None,
            }))
        }

        /// Media keys beyond volume and playback, by their XF86 keysyms: the desktop and browsers
        /// act on them as they do on a keyboard's own keys.
        pub fn media(code: u8) -> Option<Media> {
            Some(Media::Named(match code {
                0x06 => Key::PrintScr, // Screenshot: the desktop's screenshot tool
                0x0D => Key::MediaStop,
                0x14 => Key::Other(0x1008_FF32), // XF86AudioMedia: the media player
                0x15 => Key::Other(0x1008_FF19), // XF86Mail
                0x16 => Key::Other(0x1008_FF1D), // XF86Calculator
                0x17 => Key::Other(0x1008_FF33), // XF86MyComputer
                0x18 => Key::Other(0x1008_FF1B), // XF86Search
                0x19 => Key::Other(0x1008_FF18), // XF86HomePage
                0x1A => Key::Other(0x1008_FF26), // XF86Back
                0x1B => Key::Other(0x1008_FF27), // XF86Forward
                0x1C => Key::Other(0x1008_FF28), // XF86Stop
                0x1D => Key::Other(0x1008_FF73), // XF86Reload
                0x1E => Key::Other(0x1008_FF30), // XF86Favorites
                _ => return None,
            }))
        }

        /// The X connection, made the first time something is typed and kept: making one asks
        /// the X server for its whole keymap.
        static INPUT: Mutex<Option<Enigo>> = Mutex::new(None);

        /// Under Wayland, X11 input reaches only X11 programs, so typing is left to the pad.
        fn wayland() -> bool {
            std::env::var_os("WAYLAND_DISPLAY").is_some_and(|d| !d.is_empty())
                || std::env::var("XDG_SESSION_TYPE")
                    .is_ok_and(|t| t.eq_ignore_ascii_case("wayland"))
        }

        pub fn available() -> bool {
            !wayland() && std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty())
        }

        pub fn run(
            job: impl FnOnce(&mut Enigo) -> Result<(), String> + Send + 'static,
        ) -> Result<(), String> {
            if wayland() {
                return Err(
                    "Click Widget can type shortcuts and media keys only in an X11 \
                     session, not under Wayland. Keys set to a pad shortcut or media action \
                     still work: the clicker sends those itself."
                        .into(),
                );
            }
            let mut slot = INPUT
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut enigo = match slot.take() {
                Some(enigo) => enigo,
                None => Enigo::new(&Settings::default()).map_err(|e| {
                    format!("Click Widget cannot type here: no X11 display is available ({e}).")
                })?,
            };
            let result = job(&mut enigo);
            if result.is_ok() {
                *slot = Some(enigo);
            }
            // After a failure the connection is dropped, which lets go of any key still held;
            // the next press starts afresh.
            result
        }

        pub fn release() {
            if let Ok(mut slot) = INPUT.lock() {
                *slot = None;
            }
        }

        /// The X server maps characters to keys itself (`Key::Unicode`).
        pub struct Layout;

        pub fn layout() -> Layout {
            Layout
        }

        impl Layout {
            pub fn resolve(&self, s: Stroke) -> Option<Press> {
                Some(match s {
                    Stroke::Char(c) => Press::Key(Key::Unicode(c)),
                    Stroke::Named(k) => Press::Key(k),
                    Stroke::Raw(code) => Press::Raw(code),
                })
            }
        }
    }

    /// macOS: CGEvent, on the main thread.
    #[cfg(target_os = "macos")]
    mod backend {
        use std::ffi::c_void;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::{Mutex, OnceLock};

        use enigo::{Enigo, NewConError, Settings};

        use super::{Media, Press, Stroke};

        /// The keypad's Enter key (`kVK_ANSI_KeypadEnter`).
        pub const KEYPAD_ENTER: Stroke = Stroke::Raw(0x4C);
        /// The extra key next to left Shift on ISO keyboards (`kVK_ISO_Section`).
        pub const ISO_KEY: u16 = 0x0A;

        /// Print Screen, Scroll Lock, Pause, Insert, Num Lock and Menu have no Mac key; the pad
        /// keeps sending them itself.
        pub fn extra_key(_u: u8) -> Option<Stroke> {
            None
        }

        /// Screenshot opens the screenshot toolbar (Cmd+Shift+5); the rest have no Mac key.
        pub fn media(code: u8) -> Option<Media> {
            use clicker::keycodes::{MOD_LGUI, MOD_LSHIFT};
            match code {
                0x06 => Some(Media::Chord(MOD_LGUI | MOD_LSHIFT, vec![0x22])),
                _ => None,
            }
        }

        type MainThread = Box<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>;

        static MAIN: OnceLock<MainThread> = OnceLock::new();
        static INPUT: Mutex<Option<Enigo>> = Mutex::new(None);
        /// macOS asks for the Accessibility permission once per run, not on every key press.
        static PROMPTED: AtomicBool = AtomicBool::new(false);

        const ACCESSIBILITY: &str = "Click Widget needs the Accessibility permission to type \
             shortcuts and media keys. Turn it on in System Settings > Privacy & Security > \
             Accessibility, then try again.";

        pub fn set_main_thread(run: impl Fn(Box<dyn FnOnce() + Send>) + Send + Sync + 'static) {
            let _ = MAIN.set(Box::new(run));
        }

        pub fn available() -> bool {
            // SAFETY: a plain query with no arguments.
            unsafe { AXIsProcessTrusted() }
        }

        /// macOS reads keyboard layouts only on the main thread, so typing happens there; this
        /// never waits for it. A failure is left for the worker to show, like a launch's.
        pub fn run(
            job: impl FnOnce(&mut Enigo) -> Result<(), String> + Send + 'static,
        ) -> Result<(), String> {
            let main = MAIN
                .get()
                .ok_or("Click Widget is still starting. Try again in a moment.")?;
            main(Box::new(move || {
                if let Err(problem) = on_main_thread(job) {
                    super::super::report(problem);
                }
            }));
            Ok(())
        }

        fn on_main_thread(
            job: impl FnOnce(&mut Enigo) -> Result<(), String>,
        ) -> Result<(), String> {
            let mut slot = INPUT
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut enigo = match slot.take() {
                Some(enigo) => enigo,
                None => {
                    let settings = Settings {
                        open_prompt_to_get_permissions: !PROMPTED.swap(true, Ordering::Relaxed),
                        ..Settings::default()
                    };
                    Enigo::new(&settings).map_err(|e| match e {
                        NewConError::NoPermission => ACCESSIBILITY.to_string(),
                        e => format!("macOS did not let Click Widget type: {e}"),
                    })?
                }
            };
            let result = job(&mut enigo);
            if result.is_ok() {
                *slot = Some(enigo);
            }
            result
        }

        pub fn release() {}

        /// Which key types which character, read from the keyboard layout when a shortcut is
        /// typed (the user may switch layouts at any time).
        pub struct Layout(Vec<(char, u16)>);

        pub fn layout() -> Layout {
            Layout(ascii_layout())
        }

        impl Layout {
            pub fn resolve(&self, s: Stroke) -> Option<Press> {
                Some(match s {
                    Stroke::Char(c) => Press::Raw(
                        self.0
                            .iter()
                            .find(|&&(k, _)| k == c)
                            .map(|&(_, code)| code)
                            .or_else(|| super::ansi_key(c))?,
                    ),
                    Stroke::Named(k) => Press::Key(k),
                    Stroke::Raw(code) => Press::Raw(code),
                })
            }
        }

        /// `kUCKeyActionDisplay`: the character a key shows, as the Keyboard Viewer does.
        const KEY_ACTION_DISPLAY: u16 = 3;
        /// `kUCKeyTranslateNoDeadKeysMask`: a dead key gives its own character.
        const NO_DEAD_KEYS: u32 = 1;
        /// The main block's keys end at `kVK_ANSI_Grave`; the keypad, which types digits too,
        /// comes after and is left out.
        const LAST_TYPING_KEY: u16 = 0x32;

        /// Which key types which character in the ASCII-capable layout: the user's own layout,
        /// or for a non-Latin one (Russian, Greek, ...) the Latin layout macOS pairs with it for
        /// shortcuts.
        fn ascii_layout() -> Vec<(char, u16)> {
            let mut keys = Vec::new();
            // SAFETY: the input source comes from a Copy function and is released once read;
            // the layout data belongs to it and is used before that. UCKeyTranslate writes at
            // most `chars.len()` units and reports how many.
            unsafe {
                let source = TISCopyCurrentASCIICapableKeyboardLayoutInputSource();
                if source.is_null() {
                    return keys;
                }
                let data = TISGetInputSourceProperty(source, UNICODE_KEY_LAYOUT_DATA);
                if !data.is_null() {
                    let layout = CFDataGetBytePtr(data).cast::<c_void>();
                    let keyboard = u32::from(LMGetKbdType());
                    for code in 0..=LAST_TYPING_KEY {
                        let (mut dead, mut len, mut chars) = (0u32, 0usize, [0u16; 4]);
                        let status = UCKeyTranslate(
                            layout,
                            code,
                            KEY_ACTION_DISPLAY,
                            0,
                            keyboard,
                            NO_DEAD_KEYS,
                            &mut dead,
                            chars.len(),
                            &mut len,
                            chars.as_mut_ptr(),
                        );
                        if status != 0 || len != 1 {
                            continue;
                        }
                        if let Some(c) = char::from_u32(u32::from(chars[0])) {
                            if !keys.iter().any(|&(k, _)| k == c) {
                                keys.push((c, code));
                            }
                        }
                    }
                }
                CFRelease(source);
            }
            keys
        }

        #[link(name = "ApplicationServices", kind = "framework")]
        extern "C" {
            fn AXIsProcessTrusted() -> bool;
        }

        #[link(name = "Carbon", kind = "framework")]
        extern "C" {
            fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> *const c_void;
            fn TISGetInputSourceProperty(
                source: *const c_void,
                key: *const c_void,
            ) -> *const c_void;
            #[link_name = "kTISPropertyUnicodeKeyLayoutData"]
            static UNICODE_KEY_LAYOUT_DATA: *const c_void;
            fn LMGetKbdType() -> u8;
            #[allow(clippy::too_many_arguments)]
            fn UCKeyTranslate(
                layout: *const c_void,
                key_code: u16,
                key_action: u16,
                modifier_key_state: u32,
                keyboard_type: u32,
                key_translate_options: u32,
                dead_key_state: *mut u32,
                max_string_length: usize,
                actual_string_length: *mut usize,
                unicode_string: *mut u16,
            ) -> i32;
        }

        #[link(name = "CoreFoundation", kind = "framework")]
        extern "C" {
            fn CFDataGetBytePtr(data: *const c_void) -> *const u8;
            fn CFRelease(cf: *const c_void);
        }
    }
}

// -- Starting things on macOS and Linux --------------------------------------------------------

#[cfg(not(windows))]
mod unix {
    //! Tools, commands and things to open, started on macOS and Linux.
    //!
    //! Every start runs on a thread of its own, so a password prompt or a slow program never
    //! stalls the pad, and a failure is left for the worker to show. Nothing goes through a shell
    //! unless it is meant to: arguments are handed over as they are, and the user's own commands
    //! run through `sh -c` exactly as written.

    use std::ffi::OsString;
    use std::io::Read;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Child, ChildStderr, Command, ExitStatus, Stdio};
    use std::sync::{mpsc, OnceLock};
    use std::time::{Duration, Instant};

    use super::{report, OS_NAME};

    /// How a built-in tool starts.
    pub enum Start {
        /// The first of these programs that is installed, with its arguments (Linux desktops
        /// name the same tool differently); else, if given, this command in a terminal.
        App {
            programs: &'static [&'static [&'static str]],
            or_in_terminal: Option<&'static str>,
        },
        /// This command in a new terminal window that stays open ("" for just a terminal).
        Terminal(&'static str),
        /// This command with administrator rights, after the system asks for a password; no
        /// window.
        Admin(&'static str),
        /// A file, folder or link, opened as Open does ("~" is the home folder).
        Open(&'static str),
    }

    /// A program that keeps running has this long to fail at once; after that it started fine.
    const QUICK: Duration = Duration::from_secs(3);

    /// What a program's exit means.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Wait {
        /// It keeps running (an app, a terminal): only failing to start, or stopping with an
        /// error at once, counts.
        Running,
        /// It runs to the end and says how it went (`osascript` telling Terminal what to run,
        /// which may first wait for the user to allow it).
        #[cfg(target_os = "macos")]
        Exit,
        /// It asks for a password, then runs to the end; cancelling the prompt is not an error.
        Password,
        /// The user's own command: only "it could not run at all" is an error. What it does
        /// after that is its own business, as on Windows.
        Command { admin: bool },
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Attempt {
        argv: Vec<String>,
        wait: Wait,
        /// Runs with the PATH of the user's own shell (their commands, programs in a terminal).
        user_path: bool,
    }

    /// Something to start: the ways to try, in order, and how messages name it.
    struct Job {
        verb: &'static str,
        what: String,
        attempts: Vec<Attempt>,
    }

    enum Fail {
        /// The program is not installed; the next way is tried.
        Missing(String),
        /// A problem worth showing, in plain words.
        Said(String),
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    pub fn start_tool(label: &str, how: &Start) {
        let attempts = match how {
            Start::App {
                programs,
                or_in_terminal,
            } => {
                let mut attempts: Vec<Attempt> = programs
                    .iter()
                    .map(|argv| Attempt {
                        argv: argv.iter().map(|a| expand_home(a)).collect(),
                        wait: Wait::Running,
                        user_path: false,
                    })
                    .collect();
                if let Some(command) = or_in_terminal {
                    attempts.extend(terminal(command));
                }
                attempts
            }
            Start::Terminal(command) => terminal(command),
            Start::Admin(command) => vec![admin(
                command,
                &format!("Click Widget needs administrator rights for {label}."),
                Wait::Password,
            )],
            Start::Open(target) => open_attempts(target),
        };
        start(Job {
            verb: "start",
            what: label.to_string(),
            attempts,
        });
    }

    pub fn run_command(command: &str, admin_rights: bool, keep_open: bool) {
        start(Job {
            verb: "run",
            what: "the command".into(),
            attempts: command_attempts(command, admin_rights, keep_open),
        });
    }

    fn command_attempts(command: &str, admin_rights: bool, keep_open: bool) -> Vec<Attempt> {
        match (keep_open, admin_rights) {
            (true, false) => terminal(command),
            // In the terminal sudo asks for the password, and what the command prints stays.
            (true, true) => terminal(&format!("sudo sh -c {}", sh_quote(command))),
            (false, false) => vec![Attempt {
                argv: strings(&["sh", "-c", command]),
                wait: Wait::Command { admin: false },
                user_path: true,
            }],
            (false, true) => vec![admin(
                command,
                "Click Widget needs administrator rights to run your command.",
                Wait::Command { admin: true },
            )],
        }
    }

    pub fn open(target: &str) {
        start(Job {
            verb: "open",
            what: format!("\"{target}\""),
            attempts: open_attempts(target),
        });
    }

    /// A file, folder or link goes to `open`; anything else is an app by name ("Safari").
    #[cfg(target_os = "macos")]
    fn open_attempts(target: &str) -> Vec<Attempt> {
        let path = expand_home(target);
        let argv = if is_url(target) || from_home(&path).exists() {
            vec!["open".to_string(), path]
        } else {
            strings(&["open", "-a", target])
        };
        vec![Attempt {
            argv,
            wait: Wait::Running,
            user_path: false,
        }]
    }

    /// A program (a path to one, or a name on the PATH) is started; anything else goes to
    /// `xdg-open`, which picks the program for a file, folder or link.
    #[cfg(not(target_os = "macos"))]
    fn open_attempts(target: &str) -> Vec<Attempt> {
        let path = expand_home(target);
        let program = !is_url(target)
            && if path.contains('/') {
                is_executable(&from_home(&path))
            } else {
                installed(&path, None)
            };
        let argv = if program {
            vec![path]
        } else {
            vec!["xdg-open".to_string(), path]
        };
        vec![Attempt {
            argv,
            wait: Wait::Running,
            user_path: false,
        }]
    }

    /// Terminal.app: a new window running the command, through AppleScript (the command goes
    /// over as an argument, so nothing in it needs escaping). Just a window: `open`.
    #[cfg(target_os = "macos")]
    fn terminal(command: &str) -> Vec<Attempt> {
        let argv = if command.is_empty() {
            vec![
                "open".to_string(),
                "-b".to_string(),
                "com.apple.Terminal".to_string(),
                expand_home("~"),
            ]
        } else {
            strings(&["osascript", "-e", TERMINAL_SCRIPT, "--", command])
        };
        vec![Attempt {
            argv,
            wait: Wait::Exit,
            user_path: false,
        }]
    }

    #[cfg(target_os = "macos")]
    const TERMINAL_SCRIPT: &str = "on run argv\n\
        tell application \"Terminal\"\n\
        do script (item 1 of argv)\n\
        activate\n\
        end tell\n\
        end run";

    /// The terminals Click Widget knows, in the order tried, and what comes before the program
    /// to run in each (`x-terminal-emulator` is Debian's pointer to the user's default).
    #[cfg(not(target_os = "macos"))]
    const TERMINALS: &[(&str, &[&str])] = &[
        ("xdg-terminal-exec", &[]),
        ("x-terminal-emulator", &["-e"]),
        ("gnome-terminal", &["--"]),
        ("ptyxis", &["--"]),
        ("kgx", &["--"]),
        ("konsole", &["-e"]),
        ("xfce4-terminal", &["-x"]),
        ("kitty", &[]),
        ("alacritty", &["-e"]),
        ("xterm", &["-e"]),
    ];

    /// The first terminal installed, running the command and then the user's shell, so the
    /// window stays open with what the command printed.
    #[cfg(not(target_os = "macos"))]
    fn terminal(command: &str) -> Vec<Attempt> {
        TERMINALS
            .iter()
            .map(|(name, before)| {
                let mut argv = vec![name.to_string()];
                if !command.is_empty() {
                    let script = keep_open_script(command);
                    argv.extend(before.iter().map(|s| s.to_string()));
                    argv.extend(strings(&["sh", "-c", script.as_str()]));
                }
                Attempt {
                    argv,
                    wait: Wait::Running,
                    user_path: true,
                }
            })
            .collect()
    }

    #[cfg(not(target_os = "macos"))]
    fn keep_open_script(command: &str) -> String {
        // A line break, not ";", so a command ending in a comment or "&" still works.
        format!("{command}\nexec \"${{SHELL:-sh}}\"")
    }

    #[cfg(not(target_os = "macos"))]
    fn is_terminal(program: &str) -> bool {
        TERMINALS.iter().any(|(name, _)| *name == program)
    }

    #[cfg(target_os = "macos")]
    fn is_terminal(_program: &str) -> bool {
        false
    }

    /// macOS's own password prompt, through AppleScript (the command and the prompt's text go
    /// over as arguments, so nothing in them needs escaping).
    #[cfg(target_os = "macos")]
    fn admin(command: &str, why: &str, wait: Wait) -> Attempt {
        Attempt {
            argv: strings(&["osascript", "-e", ADMIN_SCRIPT, "--", command, why]),
            wait,
            user_path: false,
        }
    }

    #[cfg(target_os = "macos")]
    const ADMIN_SCRIPT: &str = "on run argv\n\
        do shell script (item 1 of argv) with prompt (item 2 of argv) with administrator privileges\n\
        end run";

    /// polkit's password prompt (`pkexec`), the desktop's own.
    #[cfg(not(target_os = "macos"))]
    fn admin(command: &str, _why: &str, wait: Wait) -> Attempt {
        Attempt {
            argv: strings(&["pkexec", "sh", "-c", command]),
            wait,
            user_path: false,
        }
    }

    /// One shell word that the shell takes literally (`$`, `"`, `\`, spaces): single quotes,
    /// with each `'` closed, escaped and reopened.
    fn sh_quote(s: &str) -> String {
        format!("'{}'", s.replace('\'', r"'\''"))
    }

    /// `~` and `~/...` are in the home folder.
    fn expand_home(s: &str) -> String {
        match (s.strip_prefix('~'), dirs::home_dir()) {
            (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => {
                format!("{}{rest}", home.display())
            }
            _ => s.to_string(),
        }
    }

    /// A relative path is in the home folder, where things are started.
    fn from_home(path: &str) -> PathBuf {
        match dirs::home_dir() {
            Some(home) if Path::new(path).is_relative() => home.join(path),
            _ => PathBuf::from(path),
        }
    }

    fn is_url(s: &str) -> bool {
        s.contains("://") || s.starts_with("mailto:")
    }

    fn is_executable(p: &Path) -> bool {
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }

    /// Is the program there: a path that exists, or a name found on the PATH?
    fn installed(program: &str, path: Option<&OsString>) -> bool {
        if program.contains('/') {
            return is_executable(Path::new(program));
        }
        let path = path
            .cloned()
            .or_else(|| std::env::var_os("PATH"))
            .unwrap_or_default();
        std::env::split_paths(&path).any(|dir| is_executable(&dir.join(program)))
    }

    /// The PATH the user's own shell sets up (Homebrew, nvm, ~/.local/bin, ...), which programs
    /// started from the desktop do not get. Asked once, from the shell a terminal would start.
    fn user_path() -> Option<&'static OsString> {
        static PATH: OnceLock<Option<OsString>> = OnceLock::new();
        PATH.get_or_init(shell_path).as_ref()
    }

    fn shell_path() -> Option<OsString> {
        let shell = std::env::var_os("SHELL").filter(|s| !s.is_empty())?;
        let mut child = Command::new(shell)
            .args([
                "-i",
                "-l",
                "-c",
                "printf __PATH__; printenv PATH; printf __PATH__",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .ok()?;
        let mut stdout = child.stdout.take()?;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let (mut text, mut chunk) = (Vec::new(), [0u8; 4096]);
            while let Ok(n @ 1..) = stdout.read(&mut chunk) {
                text.extend_from_slice(&chunk[..n]);
                if let Some(path) = between_markers(&String::from_utf8_lossy(&text)) {
                    let _ = tx.send(path);
                    return;
                }
                if text.len() > 1 << 20 {
                    return;
                }
            }
        });
        // A slow or stuck shell start-up keeps the desktop's PATH. The shell itself is never
        // waited on beyond that: what its start-up files leave running is not ours.
        let path = rx.recv_timeout(Duration::from_secs(5)).ok();
        let _ = child.kill();
        let _ = child.wait();
        path
    }

    fn between_markers(text: &str) -> Option<OsString> {
        let mut parts = text.split("__PATH__");
        parts.next()?;
        let path = parts.next()?.trim();
        parts.next()?;
        path.contains('/').then(|| OsString::from(path))
    }

    fn start(job: Job) {
        let fallback = format!(
            "{OS_NAME} could not {} {}: no thread to start it on",
            job.verb, job.what
        );
        let spawned = std::thread::Builder::new()
            .name("launch".into())
            .spawn(move || {
                if let Some(problem) = run_job(&job) {
                    report(problem);
                }
            });
        if spawned.is_err() {
            report(fallback);
        }
    }

    /// Try each way in turn. `None`: something started (or there is nothing worth reporting).
    fn run_job(job: &Job) -> Option<String> {
        let mut missing = Vec::new();
        let mut failed = None;
        for a in &job.attempts {
            match attempt(job, a) {
                Ok(()) => return None,
                Err(Fail::Missing(program)) => missing.push(program),
                Err(Fail::Said(problem)) => {
                    failed.get_or_insert(problem);
                }
            }
        }
        Some(failed.unwrap_or_else(|| not_found(job, &missing)))
    }

    fn not_found(job: &Job, missing: &[String]) -> String {
        let list = missing.join(", ");
        if !missing.is_empty() && missing.iter().all(|p| is_terminal(p)) {
            format!("{OS_NAME} cannot find a terminal to open (looked for {list}).")
        } else {
            format!("{OS_NAME} cannot find {} (looked for {list}).", job.what)
        }
    }

    fn attempt(job: &Job, a: &Attempt) -> Result<(), Fail> {
        let Some(program) = a.argv.first() else {
            return Err(Fail::Missing(String::new()));
        };
        let path = if a.user_path { user_path() } else { None };
        if !installed(program, path) {
            return Err(Fail::Missing(program.clone()));
        }
        let mut cmd = Command::new(program);
        cmd.args(&a.argv[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            // A process group of its own: it lives on when Click Widget quits.
            .process_group(0);
        if let Some(home) = dirs::home_dir() {
            cmd.current_dir(home);
        }
        if let Some(path) = path {
            cmd.env("PATH", path);
        }
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(Fail::Missing(program.clone()))
            }
            Err(e) => {
                return Err(Fail::Said(format!(
                    "{OS_NAME} could not {} {}: {e}",
                    job.verb, job.what
                )))
            }
        };
        let first_line = drain(child.stderr.take());
        let status = if a.wait == Wait::Running {
            match exits_within(&mut child, QUICK) {
                Some(status) => status,
                None => {
                    // Up and running. Collect its exit when it ends, so it never lingers as a
                    // zombie.
                    let _ = child.wait();
                    return Ok(());
                }
            }
        } else {
            child.wait().map_err(|e| {
                Fail::Said(format!(
                    "{OS_NAME} could not {} {}: {e}",
                    job.verb, job.what
                ))
            })?
        };
        let said = first_line
            .recv_timeout(Duration::from_millis(300))
            .unwrap_or_default();
        judge(job, a, status.code(), &said)
    }

    fn exits_within(child: &mut Child, limit: Duration) -> Option<ExitStatus> {
        let until = Instant::now() + limit;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return Some(status),
                Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(50)),
                _ => return None,
            }
        }
    }

    /// Read a program's error output to the end (so it never blocks writing it), passing on
    /// its first line.
    fn drain(stderr: Option<ChildStderr>) -> mpsc::Receiver<String> {
        let (tx, rx) = mpsc::channel();
        if let Some(mut stderr) = stderr {
            let _ = std::thread::Builder::new()
                .name("launch-output".into())
                .spawn(move || {
                    let (mut head, mut chunk, mut sent) = (Vec::new(), [0u8; 4096], false);
                    while let Ok(n @ 1..) = stderr.read(&mut chunk) {
                        if sent {
                            continue;
                        }
                        head.extend_from_slice(&chunk[..n]);
                        if let Some(line) = first_line(&head, head.len() > 1024) {
                            let _ = tx.send(line);
                            sent = true;
                        }
                    }
                    if !sent {
                        if let Some(line) = first_line(&head, true) {
                            let _ = tx.send(line);
                        }
                    }
                });
        }
        rx
    }

    /// The first non-blank line of some output. `to_end`: the output is complete (or long
    /// enough), so an unfinished last line counts too.
    fn first_line(bytes: &[u8], to_end: bool) -> Option<String> {
        let text = String::from_utf8_lossy(bytes);
        let mut lines: Vec<&str> = text.split('\n').collect();
        if !to_end {
            lines.pop(); // not finished yet
        }
        lines
            .into_iter()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(|l| l.chars().take(300).collect())
    }

    /// What a program's exit means. `Ok`: it worked, or there is nothing worth reporting.
    fn judge(job: &Job, a: &Attempt, code: Option<i32>, said: &str) -> Result<(), Fail> {
        if code == Some(0) {
            return Ok(());
        }
        let program = a.argv.first().map_or("", String::as_str);
        // osascript says -128 when the password prompt is cancelled; pkexec exits with 126.
        let cancelled = said.contains("(-128)") || (program == "pkexec" && code == Some(126));
        if cancelled && matches!(a.wait, Wait::Password | Wait::Command { admin: true }) {
            return Ok(());
        }
        if said.contains("(-1743)") {
            return Err(Fail::Said(
                "macOS did not let Click Widget control Terminal. Allow it in System Settings > \
                 Privacy & Security > Automation."
                    .into(),
            ));
        }
        if let Wait::Command { admin } = a.wait {
            let could_not_run = match (admin, program) {
                // pkexec's own failures (no rights, no password prompt) and the shell's
                // "not found" both come back as 127.
                (true, "pkexec") => code == Some(127),
                (true, _) => matches!(osascript_error(said), Some(126 | 127)),
                (false, _) => matches!(code, Some(126 | 127)),
            };
            return if could_not_run {
                Err(Fail::Said(format!(
                    "{OS_NAME} could not run the command: {}",
                    reason(said, program, code)
                )))
            } else {
                Ok(())
            };
        }
        if program == "xdg-open" {
            match code {
                Some(2) => {
                    return Err(Fail::Said(format!(
                        "{OS_NAME} cannot find {}. Check the name or path.",
                        job.what
                    )))
                }
                Some(3) => {
                    return Err(Fail::Said(format!(
                        "No program is set up to open {}.",
                        job.what
                    )))
                }
                _ => {}
            }
        }
        Err(Fail::Said(format!(
            "{OS_NAME} could not {} {}: {}",
            job.verb,
            job.what,
            reason(said, program, code)
        )))
    }

    /// Why, in the program's own words if it gave any.
    fn reason(said: &str, program: &str, code: Option<i32>) -> String {
        let said = tidy(said);
        if !said.is_empty() {
            return said;
        }
        match code {
            Some(n) => format!("{program} stopped with code {n}"),
            None => format!("{program} was stopped"),
        }
    }

    /// osascript's "0:73: execution error: Not authorised (-1743)" → "Not authorised".
    fn tidy(said: &str) -> String {
        let said = said
            .split_once("execution error: ")
            .map_or(said, |(_, rest)| rest);
        let said = match (said.rfind(" ("), said.strip_suffix(')')) {
            (Some(i), Some(_)) if osascript_error(said).is_some() => &said[..i],
            _ => said,
        };
        said.trim().to_string()
    }

    /// The error number at the end of an osascript message: "... (127)" → 127.
    fn osascript_error(said: &str) -> Option<i32> {
        let inner = said.trim_end().strip_suffix(')')?;
        inner[inner.rfind('(')? + 1..].parse().ok()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn shell_quoting_keeps_every_character() {
            assert_eq!(sh_quote("plain"), "'plain'");
            assert_eq!(sh_quote(""), "''");
            assert_eq!(sh_quote(r#"say "hi" $HOME \n"#), r#"'say "hi" $HOME \n'"#);
            assert_eq!(sh_quote("it's"), r"'it'\''s'");
            assert_eq!(sh_quote("a''b"), r"'a'\'''\''b'");
        }

        #[test]
        fn commands_reach_the_shell_exactly_as_written() {
            let command = r#"echo "$HOME" 'one' \back `date` && git pull # note"#;
            let plain = command_attempts(command, false, false);
            assert_eq!(plain.len(), 1);
            assert_eq!(plain[0].argv, strings(&["sh", "-c", command]));
            assert_eq!(plain[0].wait, Wait::Command { admin: false });
            assert!(plain[0].user_path);

            let elevated = command_attempts(command, true, false);
            assert_eq!(
                elevated[0].argv.last().map(String::as_str),
                Some(if cfg!(target_os = "macos") {
                    "Click Widget needs administrator rights to run your command."
                } else {
                    command
                },)
            );
            assert!(elevated[0].argv.iter().any(|a| a == command));
            assert_eq!(elevated[0].wait, Wait::Command { admin: true });
            assert!(
                !elevated[0].user_path,
                "an administrator command keeps the safe PATH"
            );
        }

        #[cfg(not(target_os = "macos"))]
        #[test]
        fn linux_terminals_get_the_command_their_own_way() {
            let command = r#"npm run "dev" $PORT # comment"#;
            let attempts = terminal(command);
            assert_eq!(attempts.len(), TERMINALS.len());
            let script = format!("{command}\nexec \"${{SHELL:-sh}}\"");
            let script = script.as_str();
            let argv_of = |name: &str| {
                attempts
                    .iter()
                    .find(|a| a.argv[0] == name)
                    .map(|a| a.argv.clone())
                    .unwrap()
            };
            assert_eq!(
                argv_of("gnome-terminal"),
                strings(&["gnome-terminal", "--", "sh", "-c", script])
            );
            assert_eq!(
                argv_of("konsole"),
                strings(&["konsole", "-e", "sh", "-c", script])
            );
            assert_eq!(
                argv_of("xfce4-terminal"),
                strings(&["xfce4-terminal", "-x", "sh", "-c", script])
            );
            assert_eq!(argv_of("kitty"), strings(&["kitty", "sh", "-c", script]));
            assert_eq!(
                argv_of("x-terminal-emulator"),
                strings(&["x-terminal-emulator", "-e", "sh", "-c", script])
            );
            assert!(attempts
                .iter()
                .all(|a| a.wait == Wait::Running && a.user_path));
            // Just a terminal: no command at all.
            assert!(terminal("").iter().all(|a| a.argv.len() == 1));
            // As administrator: sudo inside the terminal, the command quoted for it.
            let admin = command_attempts("echo 'hi' $USER", true, true);
            assert_eq!(
                admin[0].argv.last().unwrap(),
                &format!(
                    "sudo sh -c {}\nexec \"${{SHELL:-sh}}\"",
                    r"'echo '\''hi'\'' $USER'"
                )
            );
            assert!(admin.iter().all(|a| a.argv.contains(&"sh".to_string())));
            // pkexec gets the command as one argument.
            assert_eq!(
                command_attempts("a; b", true, false)[0].argv,
                strings(&["pkexec", "sh", "-c", "a; b"])
            );
        }

        #[cfg(target_os = "macos")]
        #[test]
        fn mac_terminal_and_password_prompts_get_the_command_as_an_argument() {
            let command = r#"echo "quoted" \ $HOME"#;
            let attempts = terminal(command);
            assert_eq!(
                attempts[0].argv,
                strings(&["osascript", "-e", TERMINAL_SCRIPT, "--", command])
            );
            let admin = command_attempts(command, true, false);
            assert_eq!(
                admin[0].argv[..5],
                strings(&["osascript", "-e", ADMIN_SCRIPT, "--", command])
            );
            let both = command_attempts("it's", true, true);
            assert_eq!(both[0].argv[4], r"sudo sh -c 'it'\''s'");
        }

        #[test]
        fn exits_are_judged_in_plain_words() {
            let job = |verb, what: &str| Job {
                verb,
                what: what.into(),
                attempts: vec![],
            };
            let attempt = |argv: &[&str], wait| Attempt {
                argv: strings(argv),
                wait,
                user_path: false,
            };
            let tool = job("start", "Flush DNS");
            let pkexec = attempt(&["pkexec", "sh", "-c", "x"], Wait::Password);
            let osascript = attempt(&["osascript", "-e", "x"], Wait::Password);
            // Cancelling the password prompt is not an error.
            assert!(judge(&tool, &pkexec, Some(126), "").is_ok());
            assert!(judge(
                &tool,
                &osascript,
                Some(1),
                "0:52: execution error: User canceled. (-128)"
            )
            .is_ok());
            assert!(judge(&tool, &pkexec, Some(0), "").is_ok());
            // A real failure says what and why.
            match judge(&tool, &pkexec, Some(127), "Error executing command as another user: Not authorized") {
                Err(Fail::Said(s)) => assert_eq!(
                    s,
                    format!("{OS_NAME} could not start Flush DNS: Error executing command as another user: Not authorized")
                ),
                _ => panic!("pkexec 127 is a failure"),
            }
            // The user's own command: only "could not run at all" counts.
            let run = job("run", "the command");
            let own = attempt(&["sh", "-c", "npm test"], Wait::Command { admin: false });
            assert!(judge(&run, &own, Some(1), "1 test failed").is_ok());
            match judge(&run, &own, Some(127), "sh: 1: npm: not found") {
                Err(Fail::Said(s)) => {
                    assert!(s.ends_with("could not run the command: sh: 1: npm: not found"))
                }
                _ => panic!("127 means the command was not found"),
            }
            let own_admin_mac = attempt(&["osascript", "-e", "x"], Wait::Command { admin: true });
            assert!(judge(
                &run,
                &own_admin_mac,
                Some(1),
                "0:1: execution error: boom (1)"
            )
            .is_ok());
            assert!(judge(
                &run,
                &own_admin_mac,
                Some(1),
                "0:1: execution error: sh: nope: command not found (127)"
            )
            .is_err());
            assert!(judge(
                &run,
                &own_admin_mac,
                Some(1),
                "execution error: User canceled. (-128)"
            )
            .is_ok());
            // xdg-open's own codes.
            let open = job("open", "\"~/notes.txt\"");
            let xdg = attempt(&["xdg-open", "x"], Wait::Running);
            match judge(&open, &xdg, Some(3), "") {
                Err(Fail::Said(s)) => {
                    assert_eq!(s, "No program is set up to open \"~/notes.txt\".")
                }
                _ => panic!("xdg-open 3: no program"),
            }
            match judge(&open, &xdg, Some(2), "") {
                Err(Fail::Said(s)) => assert!(s.contains("cannot find \"~/notes.txt\"")),
                _ => panic!("xdg-open 2: not found"),
            }
            // Automation refused: say where to allow it.
            let term = attempt(&["osascript", "-e", "x"], Wait::Running);
            match judge(
                &tool,
                &term,
                Some(1),
                "0:71: execution error: Not authorised to send Apple events to Terminal. (-1743)",
            ) {
                Err(Fail::Said(s)) => assert!(s.contains("Automation")),
                _ => panic!("-1743 is a refusal"),
            }
            // No words from the program: its exit code.
            match judge(
                &tool,
                &attempt(&["gnome-system-monitor"], Wait::Running),
                Some(1),
                "",
            ) {
                Err(Fail::Said(s)) => {
                    assert!(s.ends_with("gnome-system-monitor stopped with code 1"))
                }
                _ => panic!("a quick non-zero exit is a failure"),
            }
        }

        #[test]
        fn osascript_messages_are_tidied() {
            assert_eq!(
                tidy("0:73: execution error: Not authorised (-1743)"),
                "Not authorised"
            );
            assert_eq!(tidy("plain words"), "plain words");
            assert_eq!(tidy("keep (this)"), "keep (this)");
            assert_eq!(osascript_error("x (127)"), Some(127));
            assert_eq!(osascript_error("x (-128)\n"), Some(-128));
            assert_eq!(osascript_error("no number"), None);
        }

        #[test]
        fn the_first_line_of_output_is_kept() {
            assert_eq!(
                first_line(b"\n  first \nsecond\n", false).as_deref(),
                Some("first")
            );
            assert_eq!(first_line(b"unfinished", false), None);
            assert_eq!(
                first_line(b"unfinished", true).as_deref(),
                Some("unfinished")
            );
            assert_eq!(first_line(b"\n\n", true), None);
            assert_eq!(first_line(&[b'x'; 500], true).map(|l| l.len()), Some(300));
        }

        #[test]
        fn home_paths_and_programs_are_found() {
            let home = dirs::home_dir().unwrap();
            assert_eq!(expand_home("~"), home.display().to_string());
            assert_eq!(expand_home("~/x y"), format!("{}/x y", home.display()));
            assert_eq!(expand_home("~other/x"), "~other/x");
            assert_eq!(expand_home("/tmp/~"), "/tmp/~");
            assert_eq!(from_home("notes"), home.join("notes"));
            assert_eq!(from_home("/etc/hosts"), PathBuf::from("/etc/hosts"));
            assert!(installed("sh", None));
            assert!(installed("/bin/sh", None));
            assert!(!installed("click-widget-no-such-program", None));
            assert!(is_url("https://example.com") && is_url("mailto:a@b.c"));
            assert!(!is_url("~/Projects"));
        }

        #[test]
        fn the_login_shell_path_is_read_between_markers() {
            assert_eq!(
                between_markers("motd\n__PATH__/opt/homebrew/bin:/usr/bin\n__PATH__"),
                Some(OsString::from("/opt/homebrew/bin:/usr/bin"))
            );
            assert_eq!(between_markers("__PATH__/usr/bin"), None); // cut short
            assert_eq!(between_markers("__PATH__\n__PATH__"), None);
        }

        #[test]
        fn missing_terminals_are_named_as_such() {
            let job = Job {
                verb: "start",
                what: "System Monitor".into(),
                attempts: vec![],
            };
            let apps = strings(&["gnome-system-monitor", "ksysguard"]);
            assert_eq!(
                not_found(&job, &apps),
                format!("{OS_NAME} cannot find System Monitor (looked for gnome-system-monitor, ksysguard).")
            );
            if cfg!(not(target_os = "macos")) {
                assert!(not_found(&job, &strings(&["xterm", "kitty"])).contains("a terminal"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ids every system offers, so a configuration keeps working when it moves.
    const SHARED: &[&str] = &[
        "terminal",
        "terminal_admin",
        "claude",
        "task_manager",
        "control_panel",
        "event_viewer",
        "hosts_admin",
        "flush_dns",
        "vscode",
    ];

    fn check_table<T>(table: &[(DevPreset, T)]) {
        let ids: Vec<&str> = table.iter().map(|(p, _)| p.id).collect();
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(ids.len(), sorted.len(), "ids are unique");
        for id in &ids {
            assert!(
                KNOWN_TOOLS.iter().any(|(k, _)| k == id),
                "{id} is in KNOWN_TOOLS"
            );
        }
        for id in SHARED {
            assert!(ids.contains(id), "{id} is offered");
        }
        let admin = |id: &str| table.iter().find(|(p, _)| p.id == id).unwrap().0.admin;
        assert!(admin("terminal_admin") && admin("hosts_admin") && admin("flush_dns"));
        assert!(!admin("terminal") && !admin("vscode"));
    }

    #[test]
    fn every_preset_has_a_unique_id_and_describes_itself() {
        check_table(PRESETS);
        for (p, _) in PRESETS {
            assert_eq!(describe(&PcAction::Dev { id: p.id.into() }), p.label);
        }
        assert!(catalog()
            .iter()
            .any(|p| p.id == "terminal_admin" && p.admin));
        let mut known: Vec<&str> = KNOWN_TOOLS.iter().map(|(k, _)| *k).collect();
        known.sort();
        known.dedup();
        assert_eq!(known.len(), KNOWN_TOOLS.len());
    }

    #[cfg(not(windows))]
    #[test]
    fn mac_and_linux_tools_cover_the_shared_ids() {
        check_table(MACOS);
        check_table(LINUX);
    }

    #[test]
    fn a_tool_from_another_system_is_named_not_unknown() {
        let foreign = if cfg!(windows) {
            "disk_utility"
        } else {
            "device_manager"
        };
        let name = if cfg!(windows) {
            "Disk Utility"
        } else {
            "Device Manager"
        };
        let expected = format!("{name} is not available on {OS_NAME}");
        assert_eq!(describe(&PcAction::Dev { id: foreign.into() }), expected);
        assert_eq!(
            perform(&PcAction::Dev { id: foreign.into() }).err(),
            Some(expected)
        );
        assert_eq!(
            describe(&PcAction::Dev {
                id: "no_such_tool".into()
            }),
            "unknown tool no_such_tool"
        );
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
        assert!(widget_can_do(&KeyAction::none()) && reproducible(&copy, true));
        // Windows can always type.
        #[cfg(windows)]
        assert!(emulates(&copy));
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
        // Where this PC can type, Click Widget performs these, so on its layer they are silent.
        let layer = |own: &KeyAction, pc| layer_action(own, pc, reproducible(own, true));
        assert_eq!(layer(&copy, false), KeyAction::none());
        assert_eq!(layer(&volume_up, false), KeyAction::none());
        // The pad keeps doing these itself.
        assert!(!emulates(&screen_brighter));
        assert_eq!(layer(&screen_brighter, false), screen_brighter);
        assert_eq!(layer(&mouse, false), mouse);
        // A PC action always wins, and layer keys never run on Click Widget's layer.
        assert_eq!(layer(&screen_brighter, true), KeyAction::none());
        let layer_key = KeyAction {
            mode: KeyAction::MODE_SW,
            ..mouse
        };
        assert_eq!(layer(&layer_key, false), KeyAction::none());
        // Where typing is not possible (Wayland, no Accessibility permission), shortcut and
        // media keys stay on the pad; light controls are still Click Widget's.
        let dimmer = KeyAction::control(KeyAction::OP_BRIGHTNESS_DOWN);
        assert_eq!(layer_action(&copy, false, reproducible(&copy, false)), copy);
        assert_eq!(
            layer_action(&volume_up, false, reproducible(&volume_up, false)),
            volume_up
        );
        assert!(reproducible(&dimmer, false));
        // The real thing agrees with the rules above.
        assert_eq!(
            widget_layer_action(&copy, false),
            layer_action(&copy, false, emulates(&copy))
        );
        #[cfg(windows)]
        assert_eq!(widget_layer_action(&copy, false), KeyAction::none());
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

    #[cfg(windows)]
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

    #[cfg(windows)]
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

    #[cfg(not(windows))]
    #[test]
    fn keys_are_typed_by_meaning_on_mac_and_linux() {
        use enigo::Key;
        use input::{media, stroke, Media, Stroke};
        assert_eq!(stroke(0x06), Some(Stroke::Char('c')));
        assert_eq!(stroke(0x1D), Some(Stroke::Char('z')));
        assert_eq!(stroke(0x1E), Some(Stroke::Char('1')));
        assert_eq!(stroke(0x27), Some(Stroke::Char('0')));
        assert_eq!(stroke(0x38), Some(Stroke::Char('/')));
        assert_eq!(stroke(0x28), Some(Stroke::Named(Key::Return)));
        assert_eq!(stroke(0x45), Some(Stroke::Named(Key::F12)));
        assert_eq!(stroke(0x6F), Some(Stroke::Named(Key::F20)));
        assert_eq!(stroke(0x59), Some(Stroke::Named(Key::Numpad1)));
        assert_eq!(stroke(0x61), Some(Stroke::Named(Key::Numpad9)));
        assert_eq!(stroke(0x62), Some(Stroke::Named(Key::Numpad0)));
        assert_eq!(stroke(0x50), Some(Stroke::Named(Key::LeftArrow)));
        assert_eq!(stroke(0x00), None);
        assert_eq!(stroke(0xE0), None, "modifiers come as bits, not keys");
        // Every character key is plain ASCII, which both systems' lookups know.
        for u in 0..=0xFF {
            if let Some(Stroke::Char(c)) = stroke(u) {
                assert!(c.is_ascii_graphic() && !c.is_ascii_uppercase(), "{c:?}");
            }
        }
        assert_eq!(media(0x0A), Some(Media::Named(Key::VolumeUp)));
        assert_eq!(media(0x08), Some(Media::Named(Key::VolumeMute)));
        assert_eq!(media(0x0C), Some(Media::Named(Key::MediaPlayPause)));
        assert_eq!(media(0x05), None, "no Game bar here");
        assert_eq!(media(0x01), None, "screen brightness stays on the pad");
        #[cfg(target_os = "macos")]
        {
            assert_eq!(
                media(0x06),
                Some(Media::Chord(
                    keycodes::MOD_LGUI | keycodes::MOD_LSHIFT,
                    vec![0x22]
                ))
            );
            assert_eq!(media(0x0D), None, "no Stop key on a Mac");
            assert_eq!(stroke(0x46), None, "no Print Screen on a Mac");
            assert_eq!(stroke(0x73), None, "Macs stop at F20");
        }
        #[cfg(not(target_os = "macos"))]
        {
            assert_eq!(media(0x06), Some(Media::Named(Key::PrintScr)));
            assert_eq!(media(0x0D), Some(Media::Named(Key::MediaStop)));
            assert_eq!(media(0x1D), Some(Media::Named(Key::Other(0x1008_FF73))));
            assert_eq!(stroke(0x46), Some(Stroke::Named(Key::PrintScr)));
            assert_eq!(stroke(0x73), Some(Stroke::Named(Key::F24)));
        }
        // What the pad itself would type is reproduced where typing works.
        let copy = KeyAction::keyboard(keycodes::MOD_LCTRL, &[0x06]);
        assert!(reproducible(&copy, true) && !reproducible(&copy, false));
    }

    #[cfg(not(windows))]
    #[test]
    fn mac_key_positions_match_the_us_layout() {
        use input::{ansi_key, stroke, Stroke};
        // kVK_ANSI_* from Carbon's Events.h.
        for (c, code) in [
            ('a', 0x00),
            ('s', 0x01),
            ('z', 0x06),
            ('c', 0x08),
            ('v', 0x09),
            ('b', 0x0B),
            ('q', 0x0C),
            ('y', 0x10),
            ('t', 0x11),
            ('1', 0x12),
            ('6', 0x16),
            ('5', 0x17),
            ('=', 0x18),
            ('9', 0x19),
            ('0', 0x1D),
            (']', 0x1E),
            ('o', 0x1F),
            ('p', 0x23),
            ('l', 0x25),
            ('\'', 0x27),
            (';', 0x29),
            ('\\', 0x2A),
            (',', 0x2B),
            ('/', 0x2C),
            ('m', 0x2E),
            ('.', 0x2F),
            ('`', 0x32),
        ] {
            assert_eq!(ansi_key(c), Some(code), "{c:?}");
        }
        assert_eq!(ansi_key(' '), None);
        // Every character the pad can ask for has a position.
        for u in 0..=0xFF {
            if let Some(Stroke::Char(c)) = stroke(u) {
                assert!(ansi_key(c).is_some(), "{c:?}");
            }
        }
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
