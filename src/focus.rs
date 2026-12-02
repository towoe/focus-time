use crate::bar::Bar;
use crate::cli::Cli;
use crate::config::{self, ConfigFile};
use crate::dnd::Dnd;
use crate::focus;
use crate::focus_interface::FocusTime;
use crate::hooks::Hooks;
use crate::notification_interface::NotificationInterface;
use crate::timer::Timer;
use crate::view::{View, ViewCommands, ViewEvent};

use anyhow::Result;
use regex::Regex;
use std::io::IsTerminal;
use std::time::Duration;
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};
use tokio::sync::oneshot;
use tokio::time::sleep;
use zbus::zvariant::Value;
use zbus::Connection;

use log::{debug, error, info, trace};

/// Represents the possible signals that can abort the focus timer.
#[derive(PartialEq)]
pub enum Signal {
    /// Signal for D-Bus interruption.
    Dbus,
    /// Signal for Ctrl+C interruption.
    CtrlC,
    /// Signal for pausing/resuming the timer.
    TogglePause,
}

/// Configuration for the focus timer.
/// This is the config derived from the config file and the command line arguments. It's used to
/// control the behaviour of the focus timer.
#[derive(Debug)]
pub struct FocusConfig {
    /// Duration of the focus timer.
    duration: Duration,
    /// Whether to disable notifications.
    no_notification: bool,
    /// Whether to keep the status bar visible.
    keep_status_bar: bool,
    /// Whether to print the remaining time.
    print_time: bool,
    /// Programs for the big countdown, set only when it is enabled.
    view: Option<ViewCommands>,
    /// Commands to run when the session starts and ends.
    hooks: Hooks,
}

/// Creates a `FocusConfig` from the provided `ConfigFile` and `Cli` arguments.
///
/// # Arguments
///
/// * `file_config` - A `ConfigFile` containing configuration loaded from a file.
/// * `args` - A `Cli` struct containing command line arguments.
///
/// # Returns
///
/// A `FocusConfig` struct containing the merged configuration.
pub fn create_config(file_config: ConfigFile, args: Cli) -> anyhow::Result<FocusConfig> {
    let duration = get_duration(&args.duration, &file_config.duration)?;
    let view = if args.big || file_config.big.unwrap_or(false) {
        let view = file_config.view.ok_or_else(|| {
            anyhow::anyhow!("The big countdown needs a `[view]` command in the config file")
        })?;
        view.validate()?;
        Some(view)
    } else {
        None
    };
    Ok(FocusConfig {
        duration,
        no_notification: args.no_notification || file_config.no_notification.unwrap_or(false),
        keep_status_bar: args.keep_status_bar || file_config.keep_status_bar.unwrap_or(false),
        print_time: args.print_time || file_config.print_time.unwrap_or(false),
        view,
        hooks: file_config.hooks,
    })
}

/// Helper function to extract the value for the duration from multiple sources. If a value is
/// specified, but not in the correct way, an error is returned without checking other values.
/// This behaviour is intended to prevent undesired default time durations when the supplied value
/// was incorrect.
///
/// # Arguments
///
/// * `from_arg` - An optional string containing the duration from the command line argument.
/// * `from_config` - An optional string containing the duration from the configuration file.
///
/// # Returns
///
/// A `Result` containing the `Duration` if successful, or a `String` error message if the duration
/// is invalid.
fn get_duration(
    from_arg: &Option<String>,
    from_config: &Option<String>,
) -> anyhow::Result<Duration> {
    trace!("Parsing duration: argument: {from_arg:?} - config:{from_config:?}");
    if let Some(duration) = from_arg {
        if let Some(duration) = parse_duration(duration) {
            debug!("Using duration from argument: {duration:?}");
            return Ok(duration);
        } else {
            return Err(anyhow::anyhow!("Invalid duration: '{duration}'"));
        }
    } else if let Some(duration) = from_config {
        if let Some(duration) = parse_duration(duration) {
            debug!("Using duration from config: {duration:?}");
            return Ok(duration);
        } else {
            return Err(anyhow::anyhow!("Invalid duration: '{duration}'"));
        }
    }
    debug!("Using default duration: 25 minutes");
    Ok(Duration::from_secs(25 * 60))
}

/// Parses a duration string and returns a `Duration` object if the input is valid.
///
/// # Arguments
///
/// * `input` - A string slice that holds the duration to be parsed.
///
/// # Returns
///
/// * `Option<Duration>` - Returns `Some(Duration)` if the input is valid, otherwise `None`.
pub fn parse_duration(input: &str) -> Option<Duration> {
    static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+)([dhms])$").unwrap());

    let caps = RE.captures(input.trim())?;
    let number_part = &caps[1];
    let unit_part = &caps[2];

    let value: u64 = match number_part.parse() {
        Ok(num) => num,
        Err(_) => return None,
    };

    match unit_part {
        "s" => Some(Duration::from_secs(value)),
        "m" => Some(Duration::from_secs(value * 60)),
        "h" => Some(Duration::from_secs(value * 60 * 60)),
        "d" => Some(Duration::from_secs(value * 60 * 60 * 24)),
        _ => {
            error!("Invalid duration unit: '{unit_part}'");
            None
        }
    }
}

/// Represents the focus timer with its configuration, timer, and channels for abort signals.
pub struct Focus {
    /// Configuration for the focus timer.
    config: FocusConfig,
    /// Timer for the focus session.
    timer: Arc<Mutex<Timer>>,
    /// Sender for abort signals.
    tx: Arc<Mutex<Option<oneshot::Sender<Signal>>>>,
}

/// Creates a new `Focus` instance with the provided command line arguments.
///
/// # Arguments
///
/// * `args` - A `Cli` struct containing command line arguments.
///
/// # Returns
///
/// A `Result` containing the new `Focus` instance or an error message.
pub fn new(args: Cli) -> anyhow::Result<Focus> {
    info!("Loading file config");
    let file_config = config::load_from_file(&args.config)?;

    info!("Creating focus timer configuration");
    let config = focus::create_config(file_config, args)?;

    let (tx, _rx) = oneshot::channel();
    let tx = Arc::new(Mutex::new(Some(tx)));
    let timer = Arc::new(Mutex::new(Timer::new(config.duration)));

    Ok(Focus { config, timer, tx })
}

impl Focus {
    /// Runs the focus timer.
    ///
    /// This function initializes the necessary interfaces, sets up the environment,
    /// and waits for the specified duration or an abort signal.
    ///
    /// # Returns
    ///
    /// A `Result` indicating the success or failure of the operation.
    pub async fn run(&self) -> Result<()> {
        // Initialize the interfaces
        let session = Connection::session().await?;
        let mut dnd = Dnd::connect(&session).await?;
        let mut bar = if self.config.keep_status_bar {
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

        // Set the tools to the desired state
        dnd.enable().await?;
        if let Some(bar) = &mut bar {
            bar.hide().await?;
        }
        let start_hooks = self.config.hooks.spawn_start();

        let _dbus_conn = self.start_dbus_service().await?;

        // Started from a keybinding there is no terminal to draw in.
        let in_terminal = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
        let mut view = View::new(self.config.view.clone().filter(|_| in_terminal));
        view.show(self.config.duration, false).await;

        // The view owns the terminal, so it replaces the printed time.
        if self.config.print_time && !view.is_shown() {
            let timer_clone = Arc::clone(&self.timer);
            tokio::spawn(async move {
                crate::timer::print_remaining_time_with_pause(timer_clone).await;
            });
        }

        let mut timer_aborted: Option<Signal> = None;

        loop {
            let (new_tx, new_rx) = oneshot::channel();
            *self.tx.lock().unwrap() = Some(new_tx);

            let (current_duration, paused) = {
                let timer = self.timer.lock().unwrap();
                (timer.remaining(), timer.is_paused())
            };

            if current_duration.is_zero() {
                break;
            }

            tokio::select! {
                // Paused, the session waits for a resume, stop or Ctrl+C instead.
                _ = sleep(current_duration), if !paused => {
                    break;
                },
                _ = tokio::signal::ctrl_c() => {
                    let timer = self.timer.lock().unwrap();
                    timer_aborted = Some(Signal::CtrlC);
                    println!("\x1B[2K\rFocus timer aborted at: {}", *timer);
                    debug!("\nReceived Ctrl+C, starting cleanup...");
                    break;
                },
                event = view.wait() => {
                    match event {
                        ViewEvent::Interrupted => {
                            let timer = self.timer.lock().unwrap();
                            timer_aborted = Some(Signal::CtrlC);
                            println!("Focus timer aborted at: {}", *timer);
                            debug!("Ctrl+C in the view, starting cleanup...");
                            break;
                        },
                        ViewEvent::Closed => {
                            println!("Countdown closed; press Enter to show it again.");
                        },
                        ViewEvent::Reopen => {
                            let (remaining, paused) = {
                                let timer = self.timer.lock().unwrap();
                                (timer.remaining(), timer.is_paused())
                            };
                            view.reopen(remaining, paused).await;
                        },
                    }
                },
                signal = new_rx => {
                    match signal {
                        Ok(Signal::Dbus) => {
                            timer_aborted = Some(Signal::Dbus);
                            debug!("\nReceived D-Bus stop signal, starting cleanup...");
                            break;
                        },
                        Ok(Signal::TogglePause) => {
                            let (remaining, paused) = {
                                let mut timer = self.timer.lock().unwrap();
                                timer.toggle_pause();
                                debug!("Timer pause toggled: paused = {}", timer.is_paused());
                                (timer.remaining(), timer.is_paused())
                            };
                            view.show(remaining, paused).await;
                        },
                        Ok(Signal::CtrlC) => {
                            // This case should not happen, as we handle Ctrl+C above.
                            break;
                        },
                        Err(_) => {
                            debug!("\nReceived error from channel, starting cleanup...");
                            break;
                        },
                    }
                },
            }
        }
        view.stop().await;

        // Make sure the cursor is shown. Should not be a problem if it was not disabled.
        print!("\x1B[?25h"); // Show cursor

        // Restore the tools and notify the user
        dnd.restore().await?;

        if let Some(bar) = &mut bar {
            bar.restore().await?;
        }
        if let Err(err) = start_hooks.await {
            eprintln!("Warning: the start hooks didn't finish: {err}");
        }
        self.config.hooks.run_end().await;

        let mut hints = HashMap::new();
        hints.insert("urgency", &Value::U8(2));

        if timer_aborted == Some(Signal::Dbus)
            || (!self.config.no_notification && timer_aborted.is_none())
        {
            let notify = NotificationInterface::new().await?;
            let _ = notify
                .notify(
                    "Focus time over",
                    &format!("{}", *self.timer.lock().unwrap()),
                    hints,
                )
                .await?;
        }

        Ok(())
    }

    /// Starts a D-Bus service that provides a FocusTime interface.
    /// This interface can be used to query the remaining time of the focus timer.
    /// The service is registered under the name `org.towoe.FocusTime`.
    /// The interface provides a method `get_remaining_time` that returns the remaining time in HH:MM:SS format.
    ///
    /// # Returns
    ///
    /// A `Result` containing the D-Bus connection to the service or an error.
    ///
    /// # Client example
    ///
    /// $ busctl --user call org.towoe.FocusTime /org/towoe/FocusTime org.towoe.FocusTime GetRemainingTime
    async fn start_dbus_service(&self) -> Result<Connection> {
        debug!("Starting D-Bus service");
        let conn = Connection::session().await?;
        let tx = Arc::clone(&self.tx);
        conn.object_server()
            .at(
                "/org/towoe/FocusTime",
                FocusTime {
                    timer: Arc::clone(&self.timer),
                    tx,
                },
            )
            .await?;
        conn.request_name("org.towoe.FocusTime").await?;
        Ok(conn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_duration_valid() {
        assert_eq!(parse_duration("50s"), Some(Duration::from_secs(50)));
        assert_eq!(parse_duration("100s"), Some(Duration::from_secs(100)));
        assert_eq!(parse_duration("4m"), Some(Duration::from_secs(4 * 60)));
        assert_eq!(parse_duration("3h"), Some(Duration::from_secs(3 * 60 * 60)));
        assert_eq!(
            parse_duration("1d"),
            Some(Duration::from_secs(24 * 60 * 60))
        );
    }

    #[test]
    fn test_parse_duration_invalid() {
        assert_eq!(parse_duration("50"), None);
        assert_eq!(parse_duration("s"), None);
        assert_eq!(parse_duration("s10m"), None);
        assert_eq!(parse_duration("m"), None);
        assert_eq!(parse_duration("m45"), None);
        assert_eq!(parse_duration("h"), None);
        assert_eq!(parse_duration("d"), None);
        assert_eq!(parse_duration("s13"), None);
        assert_eq!(parse_duration("secs"), None);
        assert_eq!(parse_duration("12x"), None);
        assert_eq!(parse_duration("x"), None);
        assert_eq!(parse_duration("42 m"), None);
        assert_eq!(parse_duration(""), None);
    }

    #[test]
    fn test_get_duration_arg() {
        let arg = Some("10m".to_string());
        let config = None;
        assert_eq!(
            get_duration(&arg, &config).unwrap(),
            Duration::from_secs(10 * 60)
        );
    }

    #[test]
    fn test_get_duration_arg_precedence() {
        let arg = Some("20m".to_string());
        let config = Some("1h".to_string());
        assert_eq!(
            get_duration(&arg, &config).unwrap(),
            Duration::from_secs(20 * 60)
        );
        let arg = Some("10m".to_string());
        let config = Some("m".to_string());
        assert_eq!(
            get_duration(&arg, &config).unwrap(),
            Duration::from_secs(10 * 60)
        );
    }

    #[test]
    fn test_get_duration_config() {
        let arg = None;
        let config = Some("25m".to_string());
        assert_eq!(
            get_duration(&arg, &config).unwrap(),
            Duration::from_secs(25 * 60)
        );
    }

    #[test]
    fn test_get_duration_default() {
        let arg = None;
        let config = None;
        assert_eq!(
            get_duration(&arg, &config).unwrap(),
            Duration::from_secs(25 * 60)
        );
    }

    #[test]
    fn test_get_duration_invalid() {
        // Invalid duration in argument
        let arg = Some("4".to_string());
        let config = None;
        let result = get_duration(&arg, &config);
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().to_string(), "Invalid duration: '4'");

        // Invalid duration in config
        let arg = None;
        let config = Some("m".to_string());
        let result = get_duration(&arg, &config);
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().to_string(), "Invalid duration: 'm'");

        // Invalid duration in argument, should not fall back to config value
        let arg = Some("42".to_string());
        let config = Some("42h".to_string());
        let result = get_duration(&arg, &config);
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().to_string(), "Invalid duration: '42'");
    }
}
