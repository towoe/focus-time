# Build, check and install focus-time.

# OmniWM's shell config; it doesn't follow `XDG_CONFIG_HOME`.
omniwm_shell := home_directory() / ".config/omniwm/shell"

[private]
default:
    @just --justfile {{ justfile() }} --list --unsorted

# Build the release binary.
build:
    cargo build --release

# Check formatting, lint with warnings as errors, and run the tests.
check:
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test

# Install `focus-time` into `~/.cargo/bin`.
install:
    cargo install --path .

# Install the OmniWM bar widget into the shell profile `profile`.
[group("omniwm")]
install-omniwm profile="default":
    mkdir -p "{{ omniwm_shell }}/{{ profile }}/widgets/focus-time"
    cp contrib/omniwm/focus-time/* "{{ omniwm_shell }}/{{ profile }}/widgets/focus-time/"
