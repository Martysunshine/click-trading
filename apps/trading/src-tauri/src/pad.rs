//! Client side of the local channel to Click Widget, which owns the pad.
//!
//! Connects to the widget (the named pipe `\\.\pipe\click-widget` on Windows, a Unix socket on
//! macOS and Linux; see [`clicker::ipc`]), retrying every two seconds. If the widget is not
//! running the first time we look, it is started once (minimised). Click Trading works without
//! the widget or the pad: the on-screen keys and keyboard shortcuts do the same thing.

use std::time::Duration;

use clicker::ipc::{self, DeviceSummary, LightFrame, ToTrading, ToWidget, PROTOCOL_VERSION};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub enum PadIn {
    Connected(Option<DeviceSummary>),
    Disconnected,
    Device(Option<DeviceSummary>),
    Claimed,
    Released(String),
    Key {
        key: u8,
        pressed: bool,
    },
    /// The clicker was locked (keys and lights off) or unlocked.
    Locked(bool),
    Error(String),
}

#[derive(Debug, Clone)]
pub enum PadOut {
    Claim([String; 3]),
    Release,
    Lights(LightFrame),
}

pub fn spawn(events: mpsc::Sender<PadIn>) -> mpsc::Sender<PadOut> {
    let (tx, rx) = mpsc::channel::<PadOut>(64);
    tauri::async_runtime::spawn(run(events, rx));
    tx
}

/// Best-effort: start Click Widget if it is installed next to us or in its default location.
#[cfg(windows)]
fn launch_widget() {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("click-widget.exe"));
            candidates.push(dir.join("Click Widget.exe"));
        }
    }
    if let Some(local) = dirs::data_local_dir() {
        candidates.push(local.join("Click Widget").join("click-widget.exe"));
        candidates.push(local.join("Click Widget").join("Click Widget.exe"));
    }
    if let Some(path) = candidates.into_iter().find(|p| p.exists()) {
        let _ = std::process::Command::new(path).arg("--minimized").spawn();
    }
}

/// Best-effort: have macOS start Click Widget in the background, wherever it is installed. By
/// bundle id first (it survives a renamed app), then by name.
#[cfg(target_os = "macos")]
fn launch_widget() {
    // `open` waits for Launch Services to answer; keep that off the async runtime.
    std::thread::spawn(|| {
        let open = |how: &str, app: &str| {
            std::process::Command::new("open")
                .args(["-g", how, app, "--args", "--minimized"])
                .status()
                .is_ok_and(|s| s.success())
        };
        let _ = open("-b", "com.clicktrading.widget") || open("-a", "Click Widget");
    });
}

/// Best-effort: start Click Widget from the same install, else from `PATH`.
///
/// The .deb and .rpm packages put both apps in `/usr/bin`, so the widget sits next to this
/// binary. A Click Widget AppImage cannot be found: it can live anywhere and nothing records
/// where. Inside our own AppImage a "sibling" would be in Click Trading's mount, which vanishes
/// when it quits, so only `PATH` is tried there. If nothing is found, nothing starts; the
/// widget's own autostart is what keeps it running.
#[cfg(target_os = "linux")]
fn launch_widget() {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    let sibling = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("click-widget")))
        .filter(|p| !crate::host::in_appimage() && p.is_file());
    let mut cmd = crate::host::command(sibling.unwrap_or_else(|| "click-widget".into()));
    // Its own process group, and no ties to our terminal: Ctrl+C or closing the terminal Click
    // Trading was started from must not take the widget down too.
    cmd.arg("--minimized")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    let _ = crate::host::spawn_reaped(&mut cmd);
}

async fn run(events: mpsc::Sender<PadIn>, mut out: mpsc::Receiver<PadOut>) {
    let mut launched = false;
    loop {
        if events.is_closed() {
            return;
        }
        match connect().await {
            Some(stream) => {
                session(stream, &events, &mut out).await;
                let _ = events.send(PadIn::Disconnected).await;
            }
            None => {
                if !launched {
                    launched = true;
                    launch_widget();
                }
                // Drop light updates while there is nobody to show them.
                while out.try_recv().is_ok() {}
            }
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

#[cfg(windows)]
async fn connect() -> Option<tokio::net::windows::named_pipe::NamedPipeClient> {
    tokio::net::windows::named_pipe::ClientOptions::new()
        .open(format!(r"\\.\pipe\{}", ipc::PIPE_NAME))
        .ok()
}

#[cfg(unix)]
async fn connect() -> Option<tokio::net::UnixStream> {
    let stream = tokio::net::UnixStream::connect(ipc::socket_path())
        .await
        .ok()?;
    // Trust only a Click Widget run by this user: without a session runtime dir, the Linux
    // socket sits in the temp directory that every user shares.
    stream
        .peer_cred()
        .ok()
        .filter(|c| ipc::is_current_user(c.uid()))?;
    Some(stream)
}

async fn session<S>(stream: S, events: &mpsc::Sender<PadIn>, out: &mut mpsc::Receiver<PadOut>)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let (r, mut w) = tokio::io::split(stream);
    let mut lines = BufReader::new(r).lines();
    let hello = ToWidget::Hello {
        app: "click-trading".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        protocol: PROTOCOL_VERSION,
    };
    if w.write_all(ipc::to_line(&hello).as_bytes()).await.is_err() {
        return;
    }
    let mut ping = tokio::time::interval(Duration::from_secs(5));
    loop {
        tokio::select! {
            line = lines.next_line() => {
                let Ok(Some(line)) = line else { return };
                let Ok(msg) = ipc::from_line::<ToTrading>(&line) else { continue };
                let ev = match msg {
                    ToTrading::Welcome { device, protocol, .. } => {
                        if protocol != PROTOCOL_VERSION {
                            let _ = events.send(PadIn::Error(format!("Click Widget speaks protocol {protocol}, this app {PROTOCOL_VERSION}"))).await;
                            return;
                        }
                        PadIn::Connected(device)
                    }
                    ToTrading::Device { device } => PadIn::Device(device),
                    ToTrading::Claimed => PadIn::Claimed,
                    ToTrading::Released { reason } => PadIn::Released(reason),
                    ToTrading::Key { key, pressed } => PadIn::Key { key, pressed },
                    ToTrading::Locked { locked } => PadIn::Locked(locked),
                    ToTrading::Error { message } => PadIn::Error(message),
                    ToTrading::Pong => continue,
                };
                if events.send(ev).await.is_err() { return; }
            }
            cmd = out.recv() => {
                let Some(cmd) = cmd else { return };
                let msg = match cmd {
                    PadOut::Claim(labels) => ToWidget::Claim { labels },
                    PadOut::Release => ToWidget::Release,
                    PadOut::Lights(frame) => ToWidget::Lights { frame },
                };
                if w.write_all(ipc::to_line(&msg).as_bytes()).await.is_err() { return; }
            }
            _ = ping.tick() => {
                if w.write_all(ipc::to_line(&ToWidget::Ping).as_bytes()).await.is_err() { return; }
            }
        }
    }
}
