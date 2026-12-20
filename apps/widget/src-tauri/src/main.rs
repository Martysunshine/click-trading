//! Click Widget: a tray app that owns the clicker pad and lets you set what its keys do and how
//! they light up. Click Trading borrows the keys through a local pipe while it runs.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chords;
mod config;
mod hostactions;
mod panel;
mod pipe;
mod worker;

use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use clicker::ipc::{DeviceSummary, ToTrading};
use clicker::keycodes;
use clicker::model::{KeyAction, LedAction};
use serde_json::{json, Value};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Rect, WebviewWindow, WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

use config::Settings;
use hostactions::{DevPreset, PcAction};
use panel::PanelPrefs;
use worker::{Cmd, Job, WidgetState, Worker};

/// A freshly shown panel ignores losing focus for this long (Windows may not hand focus over).
const BLUR_GRACE: Duration = Duration::from_millis(500);

struct Panel {
    prefs: PanelPrefs,
    shown_at: Instant,
    last_saved: Instant,
    /// Position or size changed since the last write to disk.
    unsaved: bool,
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

/// Size the panel to what the user last chose (or the default), shrunk to fit the screen it
/// is on. Runs before every show, so moving to a smaller display never leaves it cut off.
fn fit_to_screen(w: &WebviewWindow, prefs: &PanelPrefs) {
    let monitor = w
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| w.primary_monitor().ok().flatten());
    let Some(m) = monitor else { return };
    let screen = m.size().to_logical::<f64>(m.scale_factor());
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
}

fn place_near_tray(w: &WebviewWindow, rect: Option<Rect>) {
    let Ok(size) = w.outer_size() else { return };
    let monitor = w
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| w.primary_monitor().ok().flatten());
    let Some(m) = monitor else { return };
    let (mx, my) = (m.position().x, m.position().y);
    let (mw, mh) = (m.size().width as i32, m.size().height as i32);
    let (ww, wh) = (size.width as i32, size.height as i32);
    let scale = m.scale_factor();
    let (x, y) = match rect {
        Some(r) => {
            let p: PhysicalPosition<i32> = r.position.to_physical(scale);
            let s: tauri::PhysicalSize<i32> = r.size.to_physical(scale);
            let x = (p.x + s.width / 2 - ww / 2).clamp(mx + 8, mx + mw - ww - 8);
            let y = if p.y > my + mh / 2 {
                p.y - wh - 12
            } else {
                p.y + s.height + 12
            };
            (x, y)
        }
        None => (mx + mw - ww - 16, my + mh - wh - 64),
    };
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
        fit_to_screen(&w, &p.prefs);
        match (p.prefs.pinned, p.prefs.x, p.prefs.y) {
            (true, Some(x), Some(y)) if on_screen(&w, x, y) => {
                let _ = w.set_position(PhysicalPosition::new(x, y));
            }
            _ => place_near_tray(&w, rect),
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
        } else {
            show_panel(app, Some(rect).flatten());
        }
    }
}

fn tray_tooltip(s: &WidgetState) -> String {
    match (s.connected, &s.claimed) {
        (false, _) => "Click Widget: pad not connected".into(),
        (true, Some(_)) => "Click Widget: Click Trading has the keys".into(),
        (true, None) => format!(
            "Click Widget: {}",
            s.keys
                .iter()
                .map(|k| k.pc_describe.clone().unwrap_or_else(|| k.describe.clone()))
                .collect::<Vec<_>>()
                .join(" · ")
        ),
    }
}

fn main() {
    let minimized = std::env::args().any(|a| a == "--minimized");

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_panel(app, None)
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(move |app| {
            let (jobs_tx, jobs_rx) = mpsc::channel::<Job>();
            let (events_tx, _) = tokio::sync::broadcast::channel::<ToTrading>(256);
            let last: Arc<Mutex<Option<WidgetState>>> = Arc::new(Mutex::new(None));
            let panel: SharedPanel = Arc::new(Mutex::new(Panel {
                prefs: PanelPrefs::load(),
                shown_at: Instant::now(),
                last_saved: Instant::now(),
                unsaved: false,
            }));

            let handle = app.handle().clone();
            let last_for_emit = last.clone();
            let last_plug = Arc::new(Mutex::new(0u64));
            let emit = Box::new(move |s: &WidgetState| {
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
                if !minimized || pinned {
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
