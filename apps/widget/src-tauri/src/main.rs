//! Click Widget: a tray app that owns the clicker pad and lets you set what its keys do and how
//! they light up. Click Trading borrows the keys through a local pipe while it runs.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod pipe;
mod worker;

use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use clicker::ipc::{DeviceSummary, ToTrading};
use clicker::keycodes;
use clicker::model::{KeyAction, LedAction};
use serde_json::{json, Value};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, Rect, WebviewWindow, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

use config::Settings;
use worker::{Cmd, Job, WidgetState, Worker};

struct AppState {
    jobs: Mutex<mpsc::Sender<Job>>,
    last: Arc<Mutex<Option<WidgetState>>>,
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

/// Give the keys back before the process goes away.
fn shutdown(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        let (tx, rx) = mpsc::channel();
        if let Ok(jobs) = state.jobs.lock() {
            let _ = jobs.send(Job {
                cmd: Cmd::Release {
                    reason: "Click Widget quit".into(),
                },
                reply: Some(tx),
            });
        }
        let _ = rx.recv_timeout(Duration::from_secs(2));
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

fn show_panel(app: &AppHandle, rect: Option<Rect>) {
    if let Some(w) = app.get_webview_window("panel") {
        place_near_tray(&w, rect);
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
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
                .map(|k| k.describe.as_str())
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

            let handle = app.handle().clone();
            let last_for_emit = last.clone();
            let emit = Box::new(move |s: &WidgetState| {
                if let Ok(mut l) = last_for_emit.lock() {
                    *l = Some(s.clone());
                }
                let _ = handle.emit("widget-state", s);
                if let Some(t) = handle.tray_by_id("main") {
                    let _ = t.set_tooltip(Some(tray_tooltip(s)));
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
                w.on_window_event(move |ev| match ev {
                    WindowEvent::Focused(false) => {
                        // A tray pop-up goes away when you click elsewhere.
                        if !cfg!(debug_assertions) {
                            let _ = w2.hide();
                        }
                    }
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        let _ = w2.hide();
                    }
                    _ => {}
                });
                if !minimized {
                    show_panel(app.handle(), None);
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            set_key,
            set_led,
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
