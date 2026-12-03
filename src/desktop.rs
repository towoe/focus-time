//! Desktop integration for a session: do-not-disturb, the status bar and the end notification.
//!
//! These go through the notification daemon, Sway or Waybar over D-Bus and signals.

use anyhow::Result;

use crate::bar::Bar;
use crate::dnd::Dnd;
use crate::notification_interface::NotificationInterface;
use std::collections::HashMap;
use zbus::{zvariant::Value, Connection};

/// The desktop state that a session changes and restores.
pub struct Desktop {
    dnd: Dnd,
    bar: Option<Bar>,
}

impl Desktop {
    /// Connects to the notification daemon and, unless `keep_status_bar` is set, the status bar.
    pub async fn connect(keep_status_bar: bool) -> Result<Self> {
        let session = Connection::session().await?;
        let dnd = Dnd::connect(&session).await?;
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
        self.dnd.enable().await?;
        if let Some(bar) = &mut self.bar {
            bar.hide().await?;
        }
        Ok(())
    }

    /// Brings do-not-disturb and the status bar back to their state before [`Desktop::enable`].
    pub async fn restore(&mut self) -> Result<()> {
        self.dnd.restore().await?;
        if let Some(bar) = &mut self.bar {
            bar.restore().await?;
        }
        Ok(())
    }
}

/// Shows the notification that ends a session.
pub async fn notify_end(summary: &str, body: &str) -> Result<()> {
    let mut hints = HashMap::new();
    hints.insert("urgency", &Value::U8(2));
    let notify = NotificationInterface::new().await?;
    let _ = notify.notify(summary, body, hints).await?;
    Ok(())
}
