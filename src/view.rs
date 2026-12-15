//! Big countdown in the terminal, drawn by a user program from the `[view]` config table as
//! a child process.
//!
//! focus-time owns the countdown: every pause toggle replaces the child with one started
//! from the current remaining time, so the program never keeps time on its own. Nothing else
//! may print to the terminal while a child runs, and nothing else may read from it: a closed
//! view waits for Enter only while no child runs.

use std::os::fd::AsFd;
use std::os::unix::process::ExitStatusExt;
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use log::{debug, warn};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::process::{Pid, Signal, kill_process};
use serde::Deserialize;
use tokio::process::{Child, Command};
use tokio::task::JoinHandle;

/// Exit code of a view that saw `Ctrl-C` as a key in raw mode, where no `SIGINT` is raised.
const VIEW_INTERRUPTED: i32 = 130;

/// Placeholder in the view commands for the remaining whole seconds.
const SECONDS: &str = "{seconds}";

/// Programs that draw the big countdown, from the `[view]` table of the config file.
#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "kebab-case")]
#[serde(deny_unknown_fields)]
pub struct ViewCommands {
    /// Program and arguments that count down from `{seconds}`.
    pub command: Vec<String>,
    /// Program and arguments that show `{seconds}` frozen; without it a pause hides the view.
    pub paused: Option<Vec<String>>,
}

impl ViewCommands {
    /// Checks that every command names a program.
    pub fn validate(&self) -> anyhow::Result<()> {
        if self.command.is_empty() || self.paused.as_ref().is_some_and(Vec::is_empty) {
            anyhow::bail!("A `[view]` command must name a program");
        }
        Ok(())
    }

    /// The command for the given state, with `{seconds}` filled in, if there is one.
    fn for_state(&self, paused: bool, secs: u64) -> Option<Vec<String>> {
        let args = if paused {
            self.paused.as_ref()?
        } else {
            &self.command
        };
        let secs = secs.to_string();
        Some(args.iter().map(|arg| arg.replace(SECONDS, &secs)).collect())
    }
}

/// How often the Enter reader checks whether it should stop.
const ENTER_POLL: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 100_000_000,
};

/// What [`View::wait`] saw.
#[derive(Debug, PartialEq)]
pub enum ViewEvent {
    /// Exited on its own; the session keeps running, and Enter shows the view again.
    Closed,
    /// `Ctrl-C` in the view, which aborts the session.
    Interrupted,
    /// Enter after a close: call [`View::reopen`].
    Reopen,
}

pub struct View {
    /// `None` outside a terminal, without `--big`, or once a command failed to start.
    commands: Option<ViewCommands>,
    child: Option<Child>,
    /// Exited on its own: toggles don't show the view until it is reopened.
    closed: bool,
    enter: Option<EnterReader>,
}

impl View {
    /// A view that shows nothing without `commands`.
    pub fn new(commands: Option<ViewCommands>) -> Self {
        Self {
            commands,
            child: None,
            closed: false,
            enter: None,
        }
    }

    /// Whether a child is drawing the countdown.
    pub fn is_shown(&self) -> bool {
        self.child.is_some()
    }

    /// Replaces the current child with one counting down, or frozen when `paused`.
    ///
    /// Without a `paused` command a pause leaves only a line with the remaining time. A
    /// failed start warns and disables the view, so the session runs without it.
    pub async fn show(&mut self, remaining: Duration, paused: bool) {
        self.stop_child().await;
        let Some(commands) = &self.commands else {
            return;
        };
        if self.closed {
            return;
        }
        // Whole seconds, rounded down: the view reaches zero no later than the session ends.
        let secs = remaining.as_secs();
        let Some(args) = commands.for_state(paused, secs) else {
            println!("Paused with {:02}:{:02} left.", secs / 60, secs % 60);
            return;
        };
        self.stop_enter().await;

        debug!("Starting view: {args:?}");
        match Command::new(&args[0])
            .args(&args[1..])
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .spawn()
        {
            Ok(child) => self.child = Some(child),
            Err(err) => {
                eprintln!(
                    "Warning: can't start `{}` for the big countdown: {err}",
                    args[0]
                );
                self.commands = None;
            }
        }
    }

    /// Shows a view that was closed again.
    pub async fn reopen(&mut self, remaining: Duration, paused: bool) {
        self.closed = false;
        self.show(remaining, paused).await;
    }

    /// Waits for the child to exit on its own, or for Enter after a close; pending otherwise.
    pub async fn wait(&mut self) -> ViewEvent {
        if let Some(child) = &mut self.child {
            let status = child.wait().await;
            self.child = None;
            match status {
                Ok(status) if is_interrupt(status) => return ViewEvent::Interrupted,
                Ok(status) => debug!("View exited: {status}"),
                Err(err) => warn!("Waiting for the view failed: {err}"),
            }
            self.closed = true;
            self.enter = Some(EnterReader::start());
            return ViewEvent::Closed;
        }

        if let Some(enter) = &mut self.enter {
            let pressed = (&mut enter.task).await;
            self.enter = None;
            if matches!(pressed, Ok(true)) {
                return ViewEvent::Reopen;
            }
        }
        std::future::pending().await
    }

    /// Ends the child and the Enter reader, leaving the terminal to the caller.
    pub async fn stop(&mut self) {
        self.stop_child().await;
        self.stop_enter().await;
    }

    /// Ends the child with `SIGTERM`, which lets it restore the terminal, and reaps it.
    async fn stop_child(&mut self) {
        if let Some(mut child) = self.child.take() {
            terminate(&child);
            if let Err(err) = child.wait().await {
                warn!("Waiting for the view failed: {err}");
            }
        }
    }

    /// Waits for the reader to let go of stdin, so it can't take keys meant for the view.
    async fn stop_enter(&mut self) {
        if let Some(enter) = self.enter.take() {
            enter.stop.store(true, Ordering::Relaxed);
            let _ = enter.task.await;
        }
    }
}

impl Drop for View {
    /// An early return on error still takes the view down with the session.
    fn drop(&mut self) {
        if let Some(child) = &self.child {
            terminate(child);
        }
        if let Some(enter) = &self.enter {
            enter.stop.store(true, Ordering::Relaxed);
        }
    }
}

/// Waits for Enter on stdin in a blocking thread that stops within [`ENTER_POLL`].
struct EnterReader {
    stop: Arc<AtomicBool>,
    /// `true` once Enter was pressed, `false` when stopped or stdin failed.
    task: JoinHandle<bool>,
}

impl EnterReader {
    fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let task = tokio::task::spawn_blocking({
            let stop = Arc::clone(&stop);
            move || wait_for_enter(&stop)
        });
        Self { stop, task }
    }
}

/// Polls instead of blocking in `read`, which couldn't be interrupted before a view starts.
///
/// Reads straight from the file descriptor: std's buffered `Stdin` could keep input that
/// belongs to the next view.
fn wait_for_enter(stop: &AtomicBool) -> bool {
    let stdin = std::io::stdin();
    let mut buf = [0u8; 256];
    while !stop.load(Ordering::Relaxed) {
        let mut fds = [PollFd::new(&stdin, PollFlags::IN)];
        match poll(&mut fds, Some(&ENTER_POLL)) {
            Ok(0) | Err(Errno::INTR) => continue,
            Ok(_) => {}
            Err(err) => {
                warn!("Waiting for Enter failed: {err}");
                return false;
            }
        }
        // The terminal is in line mode, so input arrives once a line is complete.
        match rustix::io::read(stdin.as_fd(), &mut buf) {
            Ok(n) if buf[..n].contains(&b'\n') => return true,
            Ok(_) | Err(Errno::INTR) | Err(Errno::AGAIN) => {}
            Err(err) => {
                warn!("Reading stdin failed: {err}");
                return false;
            }
        }
    }
    false
}

/// `SIGINT` kills a view directly unless it is in raw mode.
fn is_interrupt(status: ExitStatus) -> bool {
    status.code() == Some(VIEW_INTERRUPTED) || status.signal() == Some(Signal::INT.as_raw())
}

fn terminate(child: &Child) {
    // `id` is `None` once the child has been reaped, so there is no stale PID to hit.
    let Some(pid) = child.id().and_then(|id| Pid::from_raw(id as i32)) else {
        return;
    };
    if let Err(err) = kill_process(pid, Signal::TERM) {
        debug!("Stopping view {pid:?}: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands(toml: &str) -> ViewCommands {
        toml::from_str(toml).unwrap()
    }

    #[test]
    fn test_for_state_fills_seconds() {
        let view = commands(
            r#"
            command = ["count", "--from={seconds}"]
            paused = ["freeze", "{seconds}"]
            "#,
        );
        assert_eq!(view.for_state(false, 90).unwrap(), ["count", "--from=90"]);
        assert_eq!(view.for_state(true, 90).unwrap(), ["freeze", "90"]);
    }

    #[test]
    fn test_for_state_without_paused() {
        let view = commands(r#"command = ["count", "{seconds}"]"#);
        assert_eq!(view.for_state(true, 90), None);
    }

    #[test]
    fn test_validate_rejects_empty() {
        assert!(commands("command = []").validate().is_err());
        assert!(
            commands("command = [\"count\"]\npaused = []")
                .validate()
                .is_err()
        );
        assert!(commands("command = [\"count\"]").validate().is_ok());
    }
}
