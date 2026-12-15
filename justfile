# Build, check, install and run focus-time.

set positional-arguments

# OmniWM's shell config; it doesn't follow `XDG_CONFIG_HOME`.
omniwm_shell := home_directory() / ".config/omniwm/shell"

# Waybar's config directory, under `XDG_CONFIG_HOME`.
waybar_config := env("XDG_CONFIG_HOME", home_directory() / ".config") / "waybar"

[private]
default:
    @just --justfile {{ justfile() }} --list --unsorted

# Build the release binary.
build:
    cargo build --release

# Check format, lints and tests, as CI does.
check:
    cargo fmt --all -- --check
    cargo clippy --all-targets -- -D warnings
    cargo test

# Install `focus-time` into `~/.cargo/bin`.
install:
    cargo install --path .

# Lint the non-Linux code for macOS, as CI does.
[group("lint")]
check-macos:
    cargo clippy --all-targets --target aarch64-apple-darwin -- -D warnings

# Format the code.
[group("dev")]
fmt:
    cargo fmt --all

# Run a session with debug logs and `args`.
[group("dev")]
run *args="5s":
    cargo run -- -l debug "$@"

# Install the OmniWM bar widget in `profile`.
[group("omniwm")]
install-omniwm profile="default":
    mkdir -p "{{ omniwm_shell }}/{{ profile }}/widgets/focus-time"
    cp contrib/omniwm/focus-time/* "{{ omniwm_shell }}/{{ profile }}/widgets/focus-time/"

# Install the Waybar module script.
[group("waybar")]
install-waybar:
    install -Dm755 contrib/waybar/focus-time.sh "{{ waybar_config }}/scripts/focus-time.sh"
