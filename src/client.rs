//! The subcommands that control a running session through its control socket.

use std::time::Duration;

use anyhow::{bail, Result};

use crate::cli::Commands;
use crate::control::{self, Reply, Request};
use crate::timer;

pub async fn handle_command(command: Commands) -> Result<()> {
    let request = match command {
        Commands::Stop => Request::Stop,
        Commands::TogglePause => Request::TogglePause,
        Commands::Status => Request::Status,
        // Handled in `main.rs` without a session.
        Commands::Completions { .. } => return Ok(()),
    };

    match control::request(&request).await? {
        Reply::Error { error } => bail!(error),
        Reply::Status(status) => {
            let time = timer::fixed_format(Duration::from_secs(status.remaining_secs));
            if status.paused {
                println!("{time} (paused)");
            } else {
                println!("{time}");
            }
        }
        Reply::Ok { .. } => match request {
            Request::Stop => println!("Focus timer stopped."),
            Request::TogglePause => println!("Focus timer toggled pause."),
            Request::Status => {}
        },
    }

    Ok(())
}
