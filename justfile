# Build, check and install focus-time.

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
