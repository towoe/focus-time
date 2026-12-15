# Build, check, install and run focus-time.

set positional-arguments

# `$XDG_CONFIG_HOME` and `$XDG_DATA_HOME`, or `~/.config` and `~/.local/share`.
# Read directly, since `just`'s directory functions follow macOS conventions on macOS.
config_home := env("XDG_CONFIG_HOME", home_directory() / ".config")
data_home := env("XDG_DATA_HOME", home_directory() / ".local/share")

# The login shell, whose completions `install` writes.
login_shell := file_name(env("SHELL", "zsh"))

# OmniWM's shell config; it doesn't follow `XDG_CONFIG_HOME`.
omniwm_shell := home_directory() / ".config/omniwm/shell"

# Waybar's config directory.
waybar_config := config_home / "waybar"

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

# Install `focus-time` into `~/.cargo/bin` and its completions for `$SHELL`.
install: && completions
    cargo install --path .

# Write the completions for `shell`: zsh, bash or fish.
[group("completion")]
completions shell=login_shell:
    #!/usr/bin/env bash
    set -euo pipefail
    # Directories each shell loads completions from; zsh's has to be on `fpath`.
    case "{{ shell }}" in
        zsh) file="{{ data_home }}/zsh/functions/Completion/_focus-time" ;;
        bash) file="${BASH_COMPLETION_USER_DIR:-{{ data_home }}/bash-completion}/completions/focus-time" ;;
        fish) file="{{ data_home }}/fish/vendor_completions.d/focus-time.fish" ;;
        *)
            echo "skipping completions: no directory known for {{ shell }}" >&2
            exit 0
            ;;
    esac
    mkdir -p "$(dirname "$file")"
    focus-time completions "{{ shell }}" > "$file"
    echo "wrote $file"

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
