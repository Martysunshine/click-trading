//! Click Widget: a tray app that owns the clicker pad and lets you set what its keys do and how
//! they light up. Click Trading borrows the keys through a local pipe while it runs.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chords;
mod config;
mod hostactions;
mod lockgesture;
mod panel;
mod pipe;
mod watch;
mod worker;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use clicker::ipc::{DeviceSummary, ToTrading};
use clicker::keycodes;
use clicker::model::{KeyAction, LedAction};
use serde_json::{json, Value};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, Monitor, PhysicalPosition, Rect, WebviewWindow,
    WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

use config::Settings;
use hostactions::{DevPreset, PcAction};
use panel::PanelPrefs;
use worker::{Cmd, Job, WidgetState, Worker};

/// A freshly shown panel ignores losing focus for this long (Windows may not hand focus over).
const BLUR_GRACE: Duration = Duration::from_millis(500);

/// A click on the menu-bar icon can take focus from the panel just before it arrives as a
/// click; within this long after hiding that way, the click must not show the panel again.
#[cfg(target_os = "macos")]
const TOGGLE_GRACE: Duration = Duration::from_millis(300);

struct Panel {
    prefs: PanelPrefs,
    shown_at: Instant,
    last_saved: Instant,
    /// Position or size changed since the last write to disk.
    unsaved: bool,
    /// When losing focus last hid the panel.
    #[cfg(target_os = "macos")]
    hidden_at: Option<Instant>,
}

impl Panel {
    /// Write changes to disk, at most every 400 ms while dragging; `now` forces it.
    fn save(&mut self, now: bool) {
        if self.unsaved && (now || self.last_saved.elapsed() > Duration::from_millis(400)) {
            self.prefs.save();
            self.last_saved = Instant::now();
            self.unsaved = false;
        }
    }
}

type SharedPanel = Arc<Mutex<Panel>>;

struct AppState {
    jobs: Mutex<mpsc::Sender<Job>>,
    last: Arc<Mutex<Option<WidgetState>>>,
    panel: SharedPanel,
}

/// Send a job to the device worker and wait for its answer off the async runtime.
async fn call(state: tauri::State<'_, AppState>, cmd: Cmd) -> Result<Value, String> {
    let (tx, rx) = mpsc::channel();
    state
        .jobs
        .lock()
        .map_err(|e| e.to_string())?
        .send(Job {
            cmd,
            reply: Some(tx),
        })
        .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(15)))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|_| "The pad did not answer in time.".to_string())?
}

#[tauri::command]
fn get_state(state: tauri::State<'_, AppState>) -> Option<WidgetState> {
    state.last.lock().ok().and_then(|s| s.clone())
}

#[tauri::command]
async fn set_key(
    state: tauri::State<'_, AppState>,
    key: u8,
    action: KeyAction,
) -> Result<Value, String> {
    call(state, Cmd::SetKey { key, action }).await
}

#[tauri::command]
async fn set_led(
    state: tauri::State<'_, AppState>,
    key: u8,
    action: LedAction,
) -> Result<Value, String> {
    call(state, Cmd::SetLed { key, action }).await
}

#[tauri::command]
async fn set_pc_action(
    state: tauri::State<'_, AppState>,
    key: u8,
    action: Option<PcAction>,
) -> Result<Value, String> {
    call(state, Cmd::SetPcAction { key, action }).await
}

#[tauri::command]
async fn set_combo(
    state: tauri::State<'_, AppState>,
    keys: Vec<u8>,
    action: Option<PcAction>,
) -> Result<Value, String> {
    call(state, Cmd::SetCombo { keys, action }).await
}

#[tauri::command]
async fn set_brightness(state: tauri::State<'_, AppState>, pct: u8) -> Result<Value, String> {
    call(state, Cmd::SetBrightness(pct)).await
}

/// Lock (keys and lights off) or unlock the pad, like the quick-lock gesture.
#[tauri::command]
async fn set_locked(state: tauri::State<'_, AppState>, on: bool) -> Result<Value, String> {
    call(state, Cmd::SetLocked(on)).await
}

/// Tray menu: flip the lock without waiting for an answer.
fn toggle_lock(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let locked = state
        .last
        .lock()
        .ok()
        .and_then(|s| s.as_ref().map(|s| s.locked))
        .unwrap_or(false);
    let sent = match state.jobs.lock() {
        Ok(jobs) => jobs.send(Job::new(Cmd::SetLocked(!locked))).is_ok(),
        Err(_) => false,
    };
    if !sent {
        eprintln!("could not reach the device worker to toggle the lock");
    }
}

/// Run an action now, to try it out.
#[tauri::command]
async fn try_action(state: tauri::State<'_, AppState>, action: PcAction) -> Result<Value, String> {
    call(state, Cmd::TryAction(action)).await
}

#[tauri::command]
fn dev_catalog() -> Vec<DevPreset> {
    hostactions::catalog()
}

#[tauri::command]
async fn save_device(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    call(state, Cmd::Save).await
}

#[tauri::command]
async fn revert_device(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    call(state, Cmd::Revert).await
}

#[tauri::command]
async fn backup_now(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    call(state, Cmd::BackupNow).await
}

#[tauri::command]
async fn restore_backup(state: tauri::State<'_, AppState>, path: String) -> Result<Value, String> {
    call(state, Cmd::Restore { path: path.into() }).await
}

#[tauri::command]
async fn save_profile(state: tauri::State<'_, AppState>, name: String) -> Result<Value, String> {
    call(state, Cmd::SaveProfile { name }).await
}

#[tauri::command]
async fn apply_profile(state: tauri::State<'_, AppState>, name: String) -> Result<Value, String> {
    call(state, Cmd::ApplyProfile { name }).await
}

#[tauri::command]
async fn delete_profile(state: tauri::State<'_, AppState>, name: String) -> Result<Value, String> {
    call(state, Cmd::DeleteProfile { name }).await
}

#[tauri::command]
async fn update_settings(
    state: tauri::State<'_, AppState>,
    settings: Settings,
) -> Result<Value, String> {
    call(state, Cmd::UpdateSettings(settings)).await
}

#[tauri::command]
async fn refresh(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    call(state, Cmd::Refresh).await
}

/// "Ctrl+Shift+C" -> a keyboard-mode action (no added delays).
#[tauri::command]
fn parse_shortcut(text: String) -> Result<KeyAction, String> {
    let (m, keys) = keycodes::parse_chord(&text)
        .ok_or_else(|| format!("\"{text}\" is not a shortcut I understand"))?;
    Ok(KeyAction::keyboard(m, &keys))
}

#[tauri::command]
fn describe_action(action: KeyAction) -> String {
    action.describe()
}

/// Media actions the firmware offers, for the picker.
#[tauri::command]
fn media_catalog() -> Value {
    json!(keycodes::MEDIA
        .iter()
        .map(|(c, n)| json!({ "code": c, "name": n }))
        .collect::<Vec<_>>())
}

#[tauri::command]
fn get_autostart(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
fn set_autostart(app: AppHandle, on: bool) -> Result<bool, String> {
    let al = app.autolaunch();
    if on { al.enable() } else { al.disable() }.map_err(|e| e.to_string())?;
    al.is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
fn get_panel(state: tauri::State<'_, AppState>) -> PanelPrefs {
    state
        .panel
        .lock()
        .map(|p| p.prefs.clone())
        .unwrap_or_default()
}

/// Pin the panel where it is (stays on screen) or turn it back into a tray pop-up.
#[tauri::command]
fn set_pinned(app: AppHandle, state: tauri::State<'_, AppState>, pinned: bool) -> PanelPrefs {
    let mut p = match state.panel.lock() {
        Ok(p) => p,
        Err(_) => return PanelPrefs::default(),
    };
    p.prefs.pinned = pinned;
    if pinned {
        if let Some(pos) = app
            .get_webview_window("panel")
            .and_then(|w| w.outer_position().ok())
        {
            p.prefs.x = Some(pos.x);
            p.prefs.y = Some(pos.y);
        }
    }
    p.prefs.save();
    p.prefs.clone()
}

#[tauri::command]
fn hide_panel(app: AppHandle) {
    if let Some(w) = app.get_webview_window("panel") {
        let _ = w.hide();
    }
}

#[tauri::command]
fn quit(app: AppHandle) {
    shutdown(&app);
    app.exit(0);
}

/// Give the keys back and put the pad on its normal layer before the process goes away.
fn shutdown(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        let (tx, rx) = mpsc::channel();
        if let Ok(jobs) = state.jobs.lock() {
            let _ = jobs.send(Job {
                cmd: Cmd::Shutdown,
                reply: Some(tx),
            });
        }
        let _ = rx.recv_timeout(Duration::from_secs(2));
        if let Ok(mut p) = state.panel.lock() {
            p.unsaved = true;
            p.save(true);
        }
    }
}

/// A monitor's usable area (taskbar excluded), physical pixels.
fn work_area(m: &Monitor) -> panel::Area {
    let a = m.work_area();
    (
        a.position.x,
        a.position.y,
        a.size.width as i32,
        a.size.height as i32,
    )
}

/// The monitor showing a point, else the panel's current monitor, else the primary one.
fn monitor_at(w: &WebviewWindow, x: i32, y: i32) -> Option<Monitor> {
    w.available_monitors()
        .unwrap_or_default()
        .into_iter()
        .find(|m| {
            let (mx, my) = (m.position().x, m.position().y);
            let (mw, mh) = (m.size().width as i32, m.size().height as i32);
            x >= mx && y >= my && x < mx + mw && y < my + mh
        })
        .or_else(|| w.current_monitor().ok().flatten())
        .or_else(|| w.primary_monitor().ok().flatten())
}

/// Size the panel to what the user last chose (or the default), shrunk to fit the usable area
/// of the screen it opens on. Runs before every show, so a smaller display never cuts it off.
/// Returns that size in physical pixels.
fn fit_to_screen(w: &WebviewWindow, prefs: &PanelPrefs, m: &Monitor) -> (i32, i32) {
    let screen = m.work_area().size.to_logical::<f64>(m.scale_factor());
    let wanted = (
        prefs.width.unwrap_or(panel::DEFAULT_SIZE.0),
        prefs.height.unwrap_or(panel::DEFAULT_SIZE.1),
    );
    let (width, height) = panel::fit(wanted, (screen.width as u32, screen.height as u32));
    let current = w
        .inner_size()
        .map(|s| s.to_logical::<f64>(w.scale_factor().unwrap_or(1.0)))
        .ok();
    let same = current.is_some_and(|c| {
        (c.width - width as f64).abs() < 1.0 && (c.height - height as f64).abs() < 1.0
    });
    if !same {
        let _ = w.set_size(LogicalSize::new(width as f64, height as f64));
    }
    let scale = m.scale_factor();
    (
        (width as f64 * scale).round() as i32,
        (height as f64 * scale).round() as i32,
    )
}

/// The panel's outer size in physical pixels. GTK reports 0×0 for a window that has never been
/// shown, which would put the panel at the very edge of the screen, so fall back to `fitted`,
/// the size `fit_to_screen` just asked for. Windows and macOS always report the real size.
fn panel_size(w: &WebviewWindow, fitted: (i32, i32)) -> (i32, i32) {
    match w.outer_size() {
        Ok(s) if s.width > 1 && s.height > 1 => (s.width as i32, s.height as i32),
        _ => fitted,
    }
}

/// Next to the tray icon (above it for a bottom taskbar, below it for macOS's menu bar), or,
/// when opened another way, the corner where the tray usually is: bottom-right on Windows,
/// top-right on macOS and Linux (whose tray menus give no icon position). The caller keeps the
/// result on screen.
fn near_tray(rect: Option<Rect>, m: &Monitor, (ww, wh): (i32, i32)) -> (i32, i32) {
    let (ax, ay, aw, ah) = work_area(m);
    let scale = m.scale_factor();
    match rect {
        Some(r) => {
            let p: PhysicalPosition<i32> = r.position.to_physical(scale);
            let s: tauri::PhysicalSize<i32> = r.size.to_physical(scale);
            let x = p.x + s.width / 2 - ww / 2;
            let y = if p.y > ay + ah / 2 {
                p.y - wh - 12
            } else {
                p.y + s.height + 12
            };
            (x, y)
        }
        None if cfg!(windows) => (ax + aw - ww - 12, ay + ah - wh - 12),
        None => (ax + aw - ww - 12, ay + 12),
    }
}

/// Put the panel at `pos`, moved just enough that all of it is on the screen's usable area.
fn place_inside(w: &WebviewWindow, pos: (i32, i32), m: &Monitor, size: (i32, i32)) {
    let (x, y) = panel::keep_inside(pos, size, work_area(m));
    let _ = w.set_position(PhysicalPosition::new(x, y));
}

/// Is a saved position still on some monitor (a screen may have been unplugged)?
fn on_screen(w: &WebviewWindow, x: i32, y: i32) -> bool {
    w.available_monitors().unwrap_or_default().iter().any(|m| {
        let (mx, my) = (m.position().x, m.position().y);
        let (mw, mh) = (m.size().width as i32, m.size().height as i32);
        x >= mx - 40 && y >= my - 40 && x < mx + mw - 80 && y < my + mh - 80
    })
}

fn show_panel(app: &AppHandle, rect: Option<Rect>) {
    let Some(w) = app.get_webview_window("panel") else {
        return;
    };
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if let Ok(mut p) = state.panel.lock() {
        // The pinned spot if its screen is still there, else by the tray.
        let pinned_at = match (p.prefs.pinned, p.prefs.x, p.prefs.y) {
            (true, Some(x), Some(y)) if on_screen(&w, x, y) => Some((x, y)),
            _ => None,
        };
        let anchor = pinned_at.or_else(|| {
            rect.map(|r| {
                let p: PhysicalPosition<i32> =
                    r.position.to_physical(w.scale_factor().unwrap_or(1.0));
                (p.x, p.y)
            })
        });
        let monitor = match anchor {
            Some((x, y)) => monitor_at(&w, x, y),
            None => w
                .current_monitor()
                .ok()
                .flatten()
                .or_else(|| w.primary_monitor().ok().flatten()),
        };
        if let Some(m) = monitor {
            let size = panel_size(&w, fit_to_screen(&w, &p.prefs, &m));
            let pos = pinned_at.unwrap_or_else(|| near_tray(rect, &m, size));
            place_inside(&w, pos, &m, size);
        }
        p.shown_at = Instant::now();
    }
    let _ = w.show();
    let _ = w.unminimize();
    let _ = w.set_focus();
}

fn toggle_panel(app: &AppHandle, rect: Option<Rect>) {
    if let Some(w) = app.get_webview_window("panel") {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
        } else if !just_hidden_by_this_click(app) {
            show_panel(app, Some(rect).flatten());
        }
    }
}

/// Did the click that arrives now already hide the panel by taking its focus?
#[cfg(target_os = "macos")]
fn just_hidden_by_this_click(app: &AppHandle) -> bool {
    app.try_state::<AppState>()
        .and_then(|state| {
            state
                .panel
                .lock()
                .ok()
                .map(|p| p.hidden_at.is_some_and(|t| t.elapsed() < TOGGLE_GRACE))
        })
        .unwrap_or(false)
}

#[cfg(not(target_os = "macos"))]
fn just_hidden_by_this_click(_app: &AppHandle) -> bool {
    false
}

fn tray_tooltip(s: &WidgetState) -> String {
    if s.connected && s.locked {
        return "Click Widget: clicker locked (press all three keys twice to unlock)".into();
    }
    match (s.connected, &s.claimed) {
        (false, _) => "Click Widget: pad not connected".into(),
        (true, Some(_)) => "Click Widget: Click Trading has the keys".into(),
        (true, None) => format!(
            "Click Widget: {}",
            s.keys
                .iter()
                .map(|k| display_chord(k.pc_describe.as_deref().unwrap_or(&k.describe)))
                .collect::<Vec<_>>()
                .join(" · ")
        ),
    }
}

/// A canonical chord ("Ctrl+Shift+Alt+Win+K") in this system's words, for text that goes
/// straight to the system (the tray tooltip). Windows shows it as stored. Display only: what is
/// stored, or sent to the panel, stays canonical; the panel converts its own text
/// (`displayChord` in packages/ui/src/platform.ts, which this mirrors).
#[cfg(windows)]
fn display_chord(text: &str) -> String {
    text.to_string()
}

#[cfg(target_os = "macos")]
fn display_chord(text: &str) -> String {
    chord_in(text, &MAC_MODIFIERS)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn display_chord(text: &str) -> String {
    chord_in(text, &LINUX_MODIFIERS)
}

/// The canonical modifiers, in the order a Mac lists them (Control, Option, Shift, Command), with
/// the names it uses.
#[cfg(any(target_os = "macos", test))]
const MAC_MODIFIERS: [(&str, &str); 4] = [
    ("Ctrl", "Ctrl"),
    ("Alt", "Option"),
    ("Shift", "Shift"),
    ("Win", "Cmd"),
];

/// The canonical modifiers on Linux: the Windows key is Super.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
const LINUX_MODIFIERS: [(&str, &str); 4] = [
    ("Ctrl", "Ctrl"),
    ("Shift", "Shift"),
    ("Alt", "Alt"),
    ("Win", "Super"),
];

/// `text` with its modifiers renamed and put in the order `modifiers` gives, the keys after them
/// as they were. Anything that is not a chord (a command, a media key) comes back unchanged.
#[cfg(any(not(windows), test))]
fn chord_in(text: &str, modifiers: &[(&str, &str); 4]) -> String {
    let Some(parts) = chord_parts(text) else {
        return text.to_string();
    };
    let is_modifier = |p: &str| modifiers.iter().any(|(m, _)| *m == p);
    modifiers
        .iter()
        .filter(|(m, _)| parts.contains(m))
        .map(|(_, shown)| *shown)
        .chain(parts.iter().copied().filter(|&p| !is_modifier(p)))
        .collect::<Vec<_>>()
        .join("+")
}

/// "Ctrl+Shift+Num+" → its parts; `None` when the text is not a chord. Key names have no
/// spaces: "Num+" is the one name with a "+", "key 0x87" the one with a space.
#[cfg(any(not(windows), test))]
fn chord_parts(text: &str) -> Option<Vec<&str>> {
    let unnamed_key = |s: &str| {
        s.len() >= 8
            && s.starts_with("key 0x")
            && s.as_bytes()[6..8]
                .iter()
                .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(b))
    };
    let mut parts = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let len = if unnamed_key(rest) {
            8
        } else if rest.starts_with("Num+") {
            4
        } else {
            rest.find('+').unwrap_or(rest.len())
        };
        if len == 0 {
            rest = &rest[1..]; // the "+" between two parts
            continue;
        }
        parts.push(&rest[..len]);
        rest = &rest[len..];
    }
    let chord = parts.join("+") == text
        && parts
            .iter()
            .all(|p| p.starts_with("key 0x") || !p.chars().any(char::is_whitespace));
    chord.then_some(parts)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == watch::WATCH_ARG) {
        watch::run_helper();
        return;
    }
    let launch = watch::Launch::from_args(&args);
    // Lets the plug-in helper see we are up, before anything slow happens.
    watch::mark_widget_running();
    // Under Wayland a program cannot place its own windows, so the panel could not open by the
    // tray. GTK's X11 backend (XWayland) can; GTK falls back to Wayland where there is no X11,
    // and a GDK_BACKEND the user set still decides.
    #[cfg(all(unix, not(target_os = "macos")))]
    gdk::set_allowed_backends("x11,wayland");

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // Opened again by hand: show the panel. Started at sign-in, by Click Trading or by
            // the plug-in helper while already running: this copy handles the pad itself.
            if watch::Launch::from_args(&args) == watch::Launch::Manual {
                show_panel(app, None)
            }
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![watch::MINIMIZED_ARG]),
        ))
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            {
                // A menu-bar app: no Dock icon, no app menu.
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                // macOS types shortcuts on the main thread.
                let handle = app.handle().clone();
                hostactions::set_main_thread(move |job| {
                    if handle.run_on_main_thread(job).is_err() {
                        eprintln!("could not reach the main thread to type a shortcut");
                    }
                });
            }
            let (jobs_tx, jobs_rx) = mpsc::channel::<Job>();
            let (events_tx, _) = tokio::sync::broadcast::channel::<ToTrading>(256);
            let last: Arc<Mutex<Option<WidgetState>>> = Arc::new(Mutex::new(None));
            let panel: SharedPanel = Arc::new(Mutex::new(Panel {
                prefs: PanelPrefs::load(),
                shown_at: Instant::now(),
                last_saved: Instant::now(),
                unsaved: false,
                #[cfg(target_os = "macos")]
                hidden_at: None,
            }));

            // Keep the plug-in helper in step with its setting: now, and whenever it changes.
            let startup = config::Config::load().settings;
            let (helper_tx, helper_rx) = mpsc::channel::<bool>();
            std::thread::Builder::new()
                .name("plug-in-helper".into())
                .spawn(move || {
                    for on in helper_rx {
                        watch::apply(on);
                    }
                })?;
            let _ = helper_tx.send(startup.open_on_plug);
            let helper_on = AtomicBool::new(startup.open_on_plug);

            let handle = app.handle().clone();
            let last_for_emit = last.clone();
            let last_plug = Arc::new(Mutex::new(0u64));
            let emit = Box::new(move |s: &WidgetState| {
                let want = s.settings.open_on_plug;
                if helper_on.swap(want, Ordering::Relaxed) != want {
                    let _ = helper_tx.send(want);
                }
                if let Ok(mut l) = last_for_emit.lock() {
                    *l = Some(s.clone());
                }
                let _ = handle.emit("widget-state", s);
                if let Some(t) = handle.tray_by_id("main") {
                    let _ = t.set_tooltip(Some(tray_tooltip(s)));
                }
                // A pad was plugged in while running: bring the panel up if wanted.
                if let Ok(mut seen) = last_plug.lock() {
                    if s.plug_seq > *seen {
                        *seen = s.plug_seq;
                        if s.settings.show_on_plug {
                            show_panel(&handle, None);
                        }
                    }
                }
            });
            let worker = Worker::new(jobs_rx, emit, events_tx.clone());
            std::thread::Builder::new()
                .name("clicker-worker".into())
                .spawn(move || worker.run())?;

            let last_for_summary = last.clone();
            let summary: pipe::SummaryFn = Arc::new(move || {
                let s = last_for_summary.lock().ok()?.clone()?;
                let d = s.device?;
                Some(DeviceSummary {
                    name: d.name,
                    model_code: d.model_code,
                    firmware: d.firmware,
                    keys: s.keys.len() as u8,
                    live_lights: true,
                })
            });
            tauri::async_runtime::spawn(pipe::serve(jobs_tx.clone(), events_tx, summary));

            app.manage(AppState {
                jobs: Mutex::new(jobs_tx),
                last,
                panel: panel.clone(),
            });

            let menu = Menu::with_items(
                app,
                &[
                    &MenuItem::with_id(app, "open", "Open Click Widget", true, None::<&str>)?,
                    &MenuItem::with_id(
                        app,
                        "lock",
                        "Lock / unlock the clicker",
                        true,
                        None::<&str>,
                    )?,
                    &PredefinedMenuItem::separator(app)?,
                    &MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?,
                ],
            )?;
            let mut tray = TrayIconBuilder::with_id("main")
                .tooltip("Click Widget")
                .menu(&menu)
                .show_menu_on_left_click(false);
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.on_menu_event(|app, ev| match ev.id.as_ref() {
                "open" => show_panel(app, None),
                "lock" => toggle_lock(app),
                "quit" => {
                    shutdown(app);
                    app.exit(0);
                }
                _ => {}
            })
            .on_tray_icon_event(|tray, ev| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    rect,
                    ..
                } = ev
                {
                    toggle_panel(tray.app_handle(), Some(rect));
                }
            })
            .build(app)?;

            if let Some(w) = app.get_webview_window("panel") {
                let w2 = w.clone();
                let panel_ev = panel.clone();
                w.on_window_event(move |ev| match ev {
                    WindowEvent::Focused(false) => {
                        // A tray pop-up goes away when you click elsewhere; a pinned one stays.
                        let hide = panel_ev
                            .lock()
                            .map(|mut p| {
                                p.save(true);
                                !p.prefs.pinned && p.shown_at.elapsed() > BLUR_GRACE
                            })
                            .unwrap_or(false);
                        if hide {
                            #[cfg(target_os = "macos")]
                            if let Ok(mut p) = panel_ev.lock() {
                                p.hidden_at = Some(Instant::now());
                            }
                            let _ = w2.hide();
                        }
                    }
                    WindowEvent::Moved(pos) => {
                        if let Ok(mut p) = panel_ev.lock() {
                            if p.prefs.pinned {
                                p.prefs.x = Some(pos.x);
                                p.prefs.y = Some(pos.y);
                                p.unsaved = true;
                                p.save(false);
                            }
                        }
                    }
                    WindowEvent::Resized(size) => {
                        // Remember the size the user dragged the panel to (not a minimise).
                        let scale = w2.scale_factor().unwrap_or(1.0);
                        let s = size.to_logical::<f64>(scale);
                        let (width, height) = (s.width.round() as u32, s.height.round() as u32);
                        if width >= panel::MIN_SIZE.0 && height >= panel::MIN_SIZE.1 {
                            if let Ok(mut p) = panel_ev.lock() {
                                if p.prefs.width != Some(width) || p.prefs.height != Some(height) {
                                    p.prefs.width = Some(width);
                                    p.prefs.height = Some(height);
                                    p.unsaved = true;
                                    p.save(false);
                                }
                            }
                        }
                    }
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        let _ = w2.hide();
                    }
                    _ => {}
                });
                let pinned = panel.lock().map(|p| p.prefs.pinned).unwrap_or(false);
                let show = match launch {
                    watch::Launch::Manual => true,
                    watch::Launch::Minimized => false,
                    // Opened by the plug-in helper: pop up if wanted, else just the tray icon.
                    watch::Launch::Plugged => startup.show_on_plug,
                };
                if show || pinned {
                    show_panel(app.handle(), None);
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            set_key,
            set_led,
            set_pc_action,
            set_combo,
            set_brightness,
            set_locked,
            try_action,
            dev_catalog,
            save_device,
            revert_device,
            backup_now,
            restore_backup,
            save_profile,
            apply_profile,
            delete_profile,
            update_settings,
            refresh,
            parse_shortcut,
            describe_action,
            media_catalog,
            get_autostart,
            set_autostart,
            get_panel,
            set_pinned,
            hide_panel,
            quit
        ])
        .build(tauri::generate_context!())
        .expect("error while building Click Widget")
        .run(|app, ev| {
            if let tauri::RunEvent::ExitRequested { api, code, .. } = ev {
                // Closing the panel must not quit a tray app; an explicit exit code still does.
                if code.is_none() {
                    api.prevent_exit();
                } else {
                    shutdown(app);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_read_in_each_systems_words() {
        let mac = |t: &str| chord_in(t, &MAC_MODIFIERS);
        let linux = |t: &str| chord_in(t, &LINUX_MODIFIERS);
        assert_eq!(mac("Win+L"), "Cmd+L");
        assert_eq!(linux("Win+L"), "Super+L");
        // A Mac lists Control, Option, Shift, Command.
        assert_eq!(mac("Ctrl+Shift+Alt+Win+Esc"), "Ctrl+Option+Shift+Cmd+Esc");
        assert_eq!(linux("Ctrl+Shift+Alt+Win+Esc"), "Ctrl+Shift+Alt+Super+Esc");
        assert_eq!(mac("Shift+Win+5"), "Shift+Cmd+5");
        assert_eq!(mac("Ctrl+Alt"), "Ctrl+Option");
        // Key names with a "+" or a space, and several keys.
        assert_eq!(mac("Alt+Num+"), "Option+Num+");
        assert_eq!(linux("Win+key 0x87"), "Super+key 0x87");
        assert_eq!(mac("Ctrl+A+B"), "Ctrl+A+B");
        // Not chords: unchanged.
        for text in [
            "Volume up",
            "Run: git commit -m 'a+b'",
            "Open C:\\a+b c",
            "tap Ctrl+C / hold Win+L",
            "Terminal",
            "nothing",
            "Ctrl++",
            "",
        ] {
            assert_eq!(mac(text), text);
            assert_eq!(linux(text), text);
        }
        // Windows shows chords as stored.
        #[cfg(windows)]
        assert_eq!(
            display_chord("Ctrl+Shift+Alt+Win+Esc"),
            "Ctrl+Shift+Alt+Win+Esc"
        );
    }
}
