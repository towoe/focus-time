//! The control socket of a running session: one JSON request per connection, one JSON
//! reply, each a single line.

use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};
use log::{debug, warn};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::dirs;
use crate::focus::Signal;
use crate::timer::Timer;

/// Longest request line the session reads, in bytes.
const MAX_REQUEST: u64 = 4096;

/// What a client asks the session, e.g. `{"cmd":"toggle-pause"}`.
#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
pub enum Request {
    Status,
    Stop,
    TogglePause,
}

/// The state of the session, in whole seconds.
#[derive(Serialize, Deserialize, Debug)]
pub struct Status {
    pub remaining_secs: u64,
    pub duration_secs: u64,
    pub paused: bool,
}

/// The session's answer to a [`Request`].
#[derive(Serialize, Deserialize, Debug)]
#[serde(untagged)]
pub enum Reply {
    Error { error: String },
    Status(Status),
    Ok { ok: bool },
}

/// The listening socket, removed again when the session ends.
pub struct Control {
    path: PathBuf,
    task: JoinHandle<()>,
}

impl Control {
    /// Binds the socket and answers requests until dropped.
    ///
    /// Fails when another session answers on the socket; a socket left by a crashed
    /// session is replaced.
    pub async fn serve(
        timer: Arc<Mutex<Timer>>,
        tx: Arc<Mutex<Option<oneshot::Sender<Signal>>>>,
    ) -> Result<Self> {
        let path = dirs::socket_file();
        if UnixStream::connect(&path).await.is_ok() {
            bail!("A focus session is already running");
        }
        match std::fs::remove_file(&path) {
            Err(err) if err.kind() != ErrorKind::NotFound => {
                return Err(err).with_context(|| format!("Removing {}", path.display()));
            }
            _ => {}
        }
        let listener =
            UnixListener::bind(&path).with_context(|| format!("Binding {}", path.display()))?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        debug!("Control socket at {}", path.display());

        let task = tokio::spawn(async move {
            loop {
                let stream = match listener.accept().await {
                    Ok((stream, _)) => stream,
                    Err(err) => {
                        warn!("Control socket: {err}");
                        continue;
                    }
                };
                let (timer, tx) = (Arc::clone(&timer), Arc::clone(&tx));
                tokio::spawn(async move {
                    if let Err(err) = answer(stream, &timer, &tx).await {
                        warn!("Control request failed: {err}");
                    }
                });
            }
        });
        Ok(Control { path, task })
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Sends `request` to the running session and returns its reply.
pub async fn request(request: &Request) -> Result<Reply> {
    let path = dirs::socket_file();
    let stream = match UnixStream::connect(&path).await {
        Ok(stream) => stream,
        Err(err)
            if matches!(
                err.kind(),
                ErrorKind::NotFound | ErrorKind::ConnectionRefused
            ) =>
        {
            bail!("No focus session running")
        }
        Err(err) => return Err(err).with_context(|| format!("Connecting to {}", path.display())),
    };
    let (read, mut write) = stream.into_split();
    let mut out = serde_json::to_string(request)?;
    out.push('\n');
    write.write_all(out.as_bytes()).await?;

    let mut line = String::new();
    BufReader::new(read).read_line(&mut line).await?;
    Ok(serde_json::from_str(&line)?)
}

/// Reads one request from `stream` and writes the reply.
async fn answer(
    stream: UnixStream,
    timer: &Mutex<Timer>,
    tx: &Mutex<Option<oneshot::Sender<Signal>>>,
) -> Result<()> {
    let (read, mut write) = stream.into_split();
    let mut line = String::new();
    BufReader::new(read.take(MAX_REQUEST))
        .read_line(&mut line)
        .await?;

    let reply = match serde_json::from_str::<Request>(&line) {
        Ok(Request::Status) => {
            let timer = timer.lock().unwrap();
            Reply::Status(Status {
                remaining_secs: timer.remaining().as_secs(),
                duration_secs: timer.duration().as_secs(),
                paused: timer.is_paused(),
            })
        }
        Ok(Request::Stop) => send(tx, Signal::Remote),
        Ok(Request::TogglePause) => send(tx, Signal::TogglePause),
        Err(err) => Reply::Error {
            error: format!("Invalid request: {err}"),
        },
    };

    let mut out = serde_json::to_string(&reply)?;
    out.push('\n');
    write.write_all(out.as_bytes()).await?;
    Ok(())
}

/// Hands `signal` to the session loop.
fn send(tx: &Mutex<Option<oneshot::Sender<Signal>>>, signal: Signal) -> Reply {
    // The loop takes one signal per round, then arms a new sender.
    let sender = tx.lock().unwrap().take();
    match sender.map(|tx| tx.send(signal)) {
        Some(Ok(())) => Reply::Ok { ok: true },
        _ => Reply::Error {
            error: "The session is busy, try again".into(),
        },
    }
}
