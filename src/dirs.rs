//! Where focus-time keeps its files: XDG on Linux and macOS, the user profile on Windows.

use std::path::PathBuf;

use etcetera::{choose_base_strategy, BaseStrategy};

/// The default config file: `<config home>/focus-time/config.toml`.
pub fn config_file() -> PathBuf {
    match choose_base_strategy() {
        Ok(strategy) => strategy.config_dir().join("focus-time").join("config.toml"),
        // Without a home directory, fall back to the working directory.
        Err(_) => PathBuf::from("focus-time").join("config.toml"),
    }
}

/// The control socket of a running session: `<runtime dir>/focus-time.sock`.
pub fn socket_file() -> PathBuf {
    // macOS has no runtime dir; its `TMPDIR` is per user and private.
    let dir = choose_base_strategy()
        .ok()
        .and_then(|strategy| strategy.runtime_dir())
        .unwrap_or_else(std::env::temp_dir);
    dir.join("focus-time.sock")
}
