//! Click Trading: a fast manual trading desk for Alpaca's paper account (or a built-in simulator),
//! driven by on-screen keys, keyboard shortcuts, or the three keys of the clicker pad.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod desk;
#[cfg(unix)]
mod host;
mod keys;
mod lights;
mod pad;
mod settings;
mod stockbot;

use std::sync::Arc;

use broker::sim::Simulator;
use broker::symbols::guess_class;
use broker::{Asset, Bar, Broker, Timeframe};
use serde_json::Value;
use tauri::{Manager, WindowEvent};
use tokio::sync::{mpsc, oneshot, RwLock};

use actions::{Action, RiskConfig, Size};
use desk::{Desk, Msg, SharedBroker, UiCmd};
use settings::Venue;

struct AppState {
    desk: mpsc::Sender<Msg>,
    broker: SharedBroker,
}

async fn ask(state: &tauri::State<'_, AppState>, cmd: UiCmd) -> Result<Value, String> {
    let (tx, rx) = oneshot::channel();
    state
        .desk
        .send(Msg::Ui(cmd, tx))
        .await
        .map_err(|_| "The desk stopped".to_string())?;
    rx.await
        .map_err(|_| "The desk did not answer".to_string())?
}

#[tauri::command]
async fn get_desk(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    ask(&state, UiCmd::Snapshot).await
}

#[tauri::command]
async fn set_credentials(
    state: tauri::State<'_, AppState>,
    key_id: String,
    secret: String,
) -> Result<Value, String> {
    ask(&state, UiCmd::SetCredentials { key_id, secret }).await
}

#[tauri::command]
async fn clear_credentials(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    ask(&state, UiCmd::ClearCredentials).await
}

#[tauri::command]
async fn use_venue(state: tauri::State<'_, AppState>, venue: Venue) -> Result<Value, String> {
    ask(&state, UiCmd::UseVenue(venue)).await
}

#[tauri::command]
async fn select_symbol(state: tauri::State<'_, AppState>, symbol: String) -> Result<Value, String> {
    ask(&state, UiCmd::Select(symbol)).await
}

#[tauri::command]
async fn arm(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    ask(&state, UiCmd::Arm).await
}

#[tauri::command]
async fn disarm(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    ask(&state, UiCmd::Disarm).await
}

#[tauri::command]
async fn set_size(state: tauri::State<'_, AppState>, size: Size) -> Result<Value, String> {
    ask(&state, UiCmd::SetSize(size)).await
}

#[tauri::command]
async fn act(
    state: tauri::State<'_, AppState>,
    action: Action,
    trigger: String,
) -> Result<Value, String> {
    ask(&state, UiCmd::Act { action, trigger }).await
}

#[tauri::command]
async fn cancel_order(state: tauri::State<'_, AppState>, id: String) -> Result<Value, String> {
    ask(&state, UiCmd::CancelOrder(id)).await
}

#[tauri::command]
async fn cancel_all(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    ask(&state, UiCmd::CancelAll).await
}

#[tauri::command]
async fn set_risk(state: tauri::State<'_, AppState>, risk: RiskConfig) -> Result<Value, String> {
    ask(&state, UiCmd::SetRisk(risk)).await
}

#[tauri::command]
async fn set_keys(
    state: tauri::State<'_, AppState>,
    keymap: [Action; 3],
    colors: [Option<String>; 3],
) -> Result<Value, String> {
    ask(&state, UiCmd::SetKeys { keymap, colors }).await
}

#[tauri::command]
async fn set_watchlist(
    state: tauri::State<'_, AppState>,
    symbols: Vec<String>,
) -> Result<Value, String> {
    ask(&state, UiCmd::SetWatchlist(symbols)).await
}

#[tauri::command]
async fn set_prefs(
    state: tauri::State<'_, AppState>,
    theme: String,
    release_pad_when_unfocused: bool,
    timeframe: String,
) -> Result<Value, String> {
    ask(
        &state,
        UiCmd::SetPrefs {
            theme,
            release_pad_when_unfocused,
            timeframe,
        },
    )
    .await
}

#[tauri::command]
async fn import_stockbot(state: tauri::State<'_, AppState>, path: String) -> Result<Value, String> {
    ask(&state, UiCmd::ImportStockbot(path)).await
}

#[tauri::command]
async fn export_journal(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    ask(&state, UiCmd::Export).await
}

#[tauri::command]
async fn search(state: tauri::State<'_, AppState>, query: String) -> Result<Vec<Asset>, String> {
    let b = state.broker.read().await.clone();
    b.search_assets(&query, 12).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn bars(
    state: tauri::State<'_, AppState>,
    symbol: String,
    timeframe: Timeframe,
    limit: usize,
) -> Result<Vec<Bar>, String> {
    let b = state.broker.read().await.clone();
    b.bars(&symbol, guess_class(&symbol), timeframe, limit.min(2000))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_folder(path: String) -> Result<(), String> {
    let p = std::path::Path::new(&path);
    if !p.exists() {
        return Err(format!("{path} does not exist"));
    }
    #[cfg(windows)]
    std::process::Command::new("explorer")
        .arg(p)
        .spawn()
        .map_err(|e| e.to_string())?;
    #[cfg(unix)]
    host::open_folder(p)?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .setup(|app| {
            let (desk_tx, desk_rx) = mpsc::channel::<Msg>(8192);
            // People's actions (commands, pad keys, focus) jump the market-data queue.
            let (prio_tx, prio_rx) = mpsc::channel::<Msg>(256);
            // Until a venue connects, direct queries go to an idle simulator.
            let placeholder: Arc<dyn Broker> = Simulator::new(1);
            let shared: SharedBroker = Arc::new(RwLock::new(placeholder));

            let (pad_in_tx, mut pad_in_rx) = mpsc::channel(256);
            let pad_out = pad::spawn(pad_in_tx);
            let fwd = prio_tx.clone();
            tauri::async_runtime::spawn(async move {
                while let Some(ev) = pad_in_rx.recv().await {
                    if fwd.send(Msg::Pad(ev)).await.is_err() {
                        return;
                    }
                }
            });

            let desk = Desk::new(
                app.handle().clone(),
                desk_tx.clone(),
                shared.clone(),
                pad_out,
            );
            tauri::async_runtime::spawn(desk.run(desk_rx, prio_rx));

            if let Some(w) = app.get_webview_window("main") {
                let tx = prio_tx.clone();
                w.on_window_event(move |ev| {
                    if let WindowEvent::Focused(f) = ev {
                        let _ = tx.try_send(Msg::Focus(*f));
                    }
                });
            }
            app.manage(AppState {
                desk: prio_tx,
                broker: shared,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_desk,
            set_credentials,
            clear_credentials,
            use_venue,
            select_symbol,
            arm,
            disarm,
            set_size,
            act,
            cancel_order,
            cancel_all,
            set_risk,
            set_keys,
            set_watchlist,
            set_prefs,
            import_stockbot,
            export_journal,
            search,
            bars,
            open_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running Click Trading");
}
