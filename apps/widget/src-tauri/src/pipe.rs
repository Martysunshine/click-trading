//! Local server for Click Trading, one JSON message per line: the named pipe
//! `\\.\pipe\click-widget` on Windows, a Unix socket only this user can reach on macOS and Linux
//! ([`ipc::socket_path`]).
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

#[cfg(unix)]
pub async fn serve(
    jobs: Sender<Job>,
    events: tokio::sync::broadcast::Sender<ToTrading>,
    summary: SummaryFn,
) {
    use std::time::Duration;
    let path = ipc::socket_path();
    let listener = loop {
        match listen(&path).await {
            Ok(l) => break l,
            Err(e) => {
                eprintln!("click-widget: cannot listen on {}: {e}", path.display());
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
    };
    loop {
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(e) => {
                eprintln!("click-widget: cannot accept on {}: {e}", path.display());
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            }
        };
        // Only this user's programs may drive the pad.
        if !stream
            .peer_cred()
            .is_ok_and(|c| ipc::is_current_user(c.uid()))
        {
            eprintln!("click-widget: refused a connection from another user");
            continue;
        }
        handle(stream, &jobs, &events, &summary).await;
        let _ = jobs.send(Job::new(Cmd::TradingConnected(false)));
    }
}

/// Listen at `path`, reachable by this user only. A socket file left by a widget that crashed is
/// replaced; one that still answers belongs to a widget that is running, and is left alone.
#[cfg(unix)]
async fn listen(path: &std::path::Path) -> std::io::Result<tokio::net::UnixListener> {
    use std::io::{Error, ErrorKind};
    use std::os::unix::fs::PermissionsExt;
    let probe = tokio::time::timeout(
        std::time::Duration::from_secs(1),
        tokio::net::UnixStream::connect(path),
    )
    .await;
    if !matches!(probe, Ok(Err(_))) {
        return Err(Error::new(
            ErrorKind::AddrInUse,
            "another Click Widget is already listening",
        ));
    }
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let listener = tokio::net::UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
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

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[tokio::test]
    async fn the_socket_is_private_and_only_a_stale_one_is_replaced() {
        let dir = std::env::temp_dir().join(format!("click-widget-pipe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("click-widget.sock");

        // A socket file left behind by a widget that crashed: nobody listens on it.
        drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
        let listener = listen(&path).await.unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);

        // A client of this user is recognised as such.
        let client = tokio::net::UnixStream::connect(&path).await.unwrap();
        let (server_side, _) = listener.accept().await.unwrap();
        assert!(ipc::is_current_user(client.peer_cred().unwrap().uid()));
        assert!(ipc::is_current_user(server_side.peer_cred().unwrap().uid()));

        // A second widget leaves the live socket alone.
        let err = listen(&path).await.unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::AddrInUse);
        assert!(path.exists());

        drop((client, server_side, listener));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
