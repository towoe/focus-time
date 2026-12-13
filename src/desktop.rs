//! Desktop integration for a session: do-not-disturb, the status bar and the end notification.
//!
//! On Linux these go through the notification daemon, Sway or Waybar over D-Bus and signals. macOS
//! has no such control, so there do-not-disturb and anything else beyond the timer come from the
//! `[hooks]`, e.g. running a Shortcut.

use anyhow::Result;

#[cfg(target_os = "linux")]
use crate::bar::Bar;
#[cfg(target_os = "linux")]
use crate::dnd::Dnd;
#[cfg(target_os = "linux")]
use crate::notification_interface::NotificationInterface;
#[cfg(target_os = "linux")]
use std::collections::HashMap;
#[cfg(target_os = "linux")]
use zbus::{zvariant::Value, Connection};

/// The desktop state that a session changes and restores.
#[cfg(target_os = "linux")]
pub struct Desktop {
    dnd: Option<Dnd>,
    bar: Option<Bar>,
}

#[cfg(target_os = "linux")]
impl Desktop {
    /// Connects to the notification daemon and, unless `keep_status_bar` is set, the status bar.
    ///
    /// Without a supported notification daemon the session runs anyway, with a warning.
    pub async fn connect(keep_status_bar: bool) -> Result<Self> {
        let session = Connection::session().await?;
        let dnd = match Dnd::connect(&session).await {
            Ok(dnd) => Some(dnd),
            Err(e) => {
                eprintln!("Warning: {e:#}, leaving notifications on");
                None
            }
        };
        let bar = if keep_status_bar {
            None
        } else {
            let bar = Bar::connect().await?;
            if bar.is_none() {
                eprintln!(
                    "Warning: can't hide the status bar without Sway or a running Waybar, leaving it visible"
                );
            }
            bar
        };
        Ok(Self { dnd, bar })
    }

    /// Turns do-not-disturb on and hides the status bar.
    pub async fn enable(&mut self) -> Result<()> {
        if let Some(dnd) = &mut self.dnd {
            dnd.enable().await?;
        }
        if let Some(bar) = &mut self.bar {
            bar.hide().await?;
        }
        Ok(())
    }

    /// Brings do-not-disturb and the status bar back to their state before [`Desktop::enable`].
    pub async fn restore(&mut self) -> Result<()> {
        if let Some(dnd) = &mut self.dnd {
            dnd.restore().await?;
        }
        if let Some(bar) = &mut self.bar {
            bar.restore().await?;
        }
        Ok(())
    }
}

/// Only the timer runs on macOS, so there is nothing to connect or restore.
#[cfg(not(target_os = "linux"))]
pub struct Desktop;

#[cfg(not(target_os = "linux"))]
impl Desktop {
    pub async fn connect(_keep_status_bar: bool) -> Result<Self> {
        Ok(Self)
    }

    pub async fn enable(&mut self) -> Result<()> {
        Ok(())
    }

    pub async fn restore(&mut self) -> Result<()> {
        Ok(())
    }
}

/// Shows the notification that ends a session.
#[cfg(target_os = "linux")]
pub async fn notify_end(summary: &str, body: &str) -> Result<()> {
    let mut hints = HashMap::new();
    hints.insert("urgency", &Value::U8(2));
    let notify = NotificationInterface::new().await?;
    let _ = notify.notify(summary, body, hints).await?;
    Ok(())
}

/// Shows the notification that ends a session through `osascript`.
///
/// The text goes in as arguments, so quotes in it need no escaping.
#[cfg(target_os = "macos")]
pub async fn notify_end(summary: &str, body: &str) -> Result<()> {
    let status = tokio::process::Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "display notification (item 2 of argv) with title (item 1 of argv)",
            "-e",
            "end run",
        ])
        .args([summary, body])
        .status()
        .await?;
    anyhow::ensure!(status.success(), "osascript failed with {status}");
    Ok(())
}
