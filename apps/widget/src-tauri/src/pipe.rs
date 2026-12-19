//! Named-pipe server for Click Trading (`\\.\pipe\click-widget`), one JSON message per line.
//!
//! One client at a time. Whatever ends the connection (Release, clean exit, crash, a malformed
//! message), the worker is told the trading app is gone and restores the user's key mapping.

use std::sync::mpsc::Sender;

use clicker::ipc::{self, ToTrading, ToWidget, PROTOCOL_VERSION};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::worker::{Cmd, Job};

pub type SummaryFn = std::sync::Arc<dyn Fn() -> Option<ipc::DeviceSummary> + Send + Sync>;

#[cfg(windows)]
pub async fn serve(
    jobs: Sender<Job>,
    events: tokio::sync::broadcast::Sender<ToTrading>,
    summary: SummaryFn,
) {
    use tokio::net::windows::named_pipe::ServerOptions;
    let name = format!(r"\\.\pipe\{}", ipc::PIPE_NAME);
    let mut first = true;
    loop {
        let server = match ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create(&name)
        {
            Ok(s) => s,
            Err(e) => {
                // Another widget already owns the pipe (single-instance should prevent this).
                eprintln!("click-widget: cannot create pipe {name}: {e}");
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                continue;
            }
        };
        first = false;
        if server.connect().await.is_err() {
            continue;
        }
        handle(server, &jobs, &events, &summary).await;
        let _ = jobs.send(Job::new(Cmd::TradingConnected(false)));
    }
}

#[cfg(not(windows))]
pub async fn serve(
    jobs: Sender<Job>,
    events: tokio::sync::broadcast::Sender<ToTrading>,
    summary: SummaryFn,
) {
    use tokio::net::UnixListener;
    let path = std::env::temp_dir().join(format!("{}.sock", ipc::PIPE_NAME));
    let _ = std::fs::remove_file(&path);
    let Ok(listener) = UnixListener::bind(&path) else {
        return;
    };
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            continue;
        };
        handle(stream, &jobs, &events, &summary).await;
        let _ = jobs.send(Job::new(Cmd::TradingConnected(false)));
    }
}

async fn handle<S>(
    stream: S,
    jobs: &Sender<Job>,
    events: &tokio::sync::broadcast::Sender<ToTrading>,
    summary: &SummaryFn,
) where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let (r, mut w) = tokio::io::split(stream);
    let mut lines = BufReader::new(r).lines();
    let mut rx = events.subscribe();

    let welcome = ToTrading::Welcome {
        version: env!("CARGO_PKG_VERSION").into(),
        protocol: PROTOCOL_VERSION,
        device: summary(),
    };
    if w.write_all(ipc::to_line(&welcome).as_bytes())
        .await
        .is_err()
    {
        return;
    }
    let _ = jobs.send(Job::new(Cmd::TradingConnected(true)));

    loop {
        tokio::select! {
            line = lines.next_line() => {
                let Ok(Some(line)) = line else { break };
                if line.trim().is_empty() { continue; }
                let msg: ToWidget = match ipc::from_line(&line) {
                    Ok(m) => m,
                    Err(e) => {
                        let _ = w.write_all(ipc::to_line(&ToTrading::Error { message: format!("bad message: {e}") }).as_bytes()).await;
                        break;
                    }
                };
                let cmd = match msg {
                    ToWidget::Hello { protocol, .. } if protocol != PROTOCOL_VERSION => {
                        let m = ToTrading::Error { message: format!("protocol {protocol} not supported (widget speaks {PROTOCOL_VERSION})") };
                        let _ = w.write_all(ipc::to_line(&m).as_bytes()).await;
                        break;
                    }
                    ToWidget::Hello { .. } => None,
                    ToWidget::Ping => {
                        if w.write_all(ipc::to_line(&ToTrading::Pong).as_bytes()).await.is_err() { break; }
                        None
                    }
                    ToWidget::Claim { labels } => Some(Cmd::Claim { labels }),
                    ToWidget::Release => Some(Cmd::Release { reason: "released by Click Trading".into() }),
                    ToWidget::Lights { frame } => Some(Cmd::Lights(frame)),
                };
                if let Some(cmd) = cmd {
                    let (tx, rx_reply) = std::sync::mpsc::channel();
                    let _ = jobs.send(Job { cmd, reply: Some(tx) });
                    // Report failures (e.g. no pad) back to the trading app without blocking the runtime.
                    let res = tokio::task::spawn_blocking(move || rx_reply.recv_timeout(std::time::Duration::from_secs(3))).await;
                    if let Ok(Ok(Err(message))) = res {
                        if w.write_all(ipc::to_line(&ToTrading::Error { message }).as_bytes()).await.is_err() { break; }
                    }
                }
            }
            ev = rx.recv() => {
                match ev {
                    Ok(ev) => {
                        if w.write_all(ipc::to_line(&ev).as_bytes()).await.is_err() { break; }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
        }
    }
    let _ = w.shutdown().await;
}
