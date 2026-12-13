# Build, check, install and run focus-time.

set positional-arguments

# OmniWM's shell config; it doesn't follow `XDG_CONFIG_HOME`.
omniwm_shell := home_directory() / ".config/omniwm/shell"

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
