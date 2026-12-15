use clap::{CommandFactory, Parser, Subcommand};

/// Command line interface for the wait command
#[derive(Parser)]
#[command(
    version,
    about = "Create distraction free environment for a limited time."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// Duration to wait (e.g. "5s", "2m", "1h")
    pub duration: Option<String>,

    /// Disable timer-end notification
    #[arg(short = 'n', long)]
    pub no_notification: bool,

    /// Keep the status bar visible
    #[arg(short = 's', long)]
    pub keep_status_bar: bool,

    /// Print the remaining time
    #[arg(short = 'p', long)]
    pub print_time: bool,

    /// Show a big countdown, drawn by the `[view]` command, when run from a terminal
    #[arg(short = 'b', long, conflicts_with = "print_time")]
    pub big: bool,

    /// Path to the configuration file
    #[arg(short = 'c', long)]
    pub config: Option<String>,

    /// Log level (e.g. "trace", "debug", "info", "warn", "error")
    #[arg(short, long, default_value = "error")]
    pub log_level: String,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Stop the timer
    Stop,
    /// Pause/Resume the timer
    TogglePause,
    /// Get the status of the timer
    Status,
    /// Generate shell completions
    Completions {
        /// The shell to generate completions for
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
}

/// Prints the completion script for `shell`, without `completions` and `help`.
///
/// Builds a copy of the command tree, since clap's generators ignore `hide`.
pub fn print_completions(shell: clap_complete::Shell) {
    let full = Cli::command();
    let mut cmd = clap::Command::new(env!("CARGO_BIN_NAME"))
        .version(env!("CARGO_PKG_VERSION"))
        .disable_help_subcommand(true)
        .args(full.get_arguments().cloned())
        .subcommands(
            full.get_subcommands()
                .filter(|c| c.get_name() != "completions")
                .cloned(),
        );
    let name = env!("CARGO_BIN_NAME");
    clap_complete::generate(shell, &mut cmd, name, &mut std::io::stdout());
}
