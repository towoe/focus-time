# Focus Time

Focus Time is a command-line application designed to help manage focus sessions
effectively. It allows you to set a time in which notifications are disabled and
the status bar is hidden. It pauses notifications in
[SwayNC](https://github.com/ErikReider/SwayNotificationCenter/) or
[dunst](https://dunst-project.org/), whichever is running. When the session
ends, do-not-disturb returns to the state it had before. Without either, the
session runs with a warning and leaves notifications on.

The status bar is hidden through [Sway](https://github.com/swaywm/sway/) when it
runs, and otherwise through [Waybar](https://github.com/Alexays/Waybar) directly,
e.g. under [niri](https://github.com/YaLTeR/niri). Waybar is toggled with
`SIGUSR1`, so it has to be visible when the session starts and keep the default
`on-sigusr1` action, `toggle`. Without Sway or a running Waybar, the session runs
with a warning and leaves the bar alone.

## Installation

To install Focus Time, you need to have Rust and Cargo installed on your
system, see the [Rust docs](https://www.rust-lang.org/tools/install), and
[just](https://github.com/casey/just).

Clone the repository and build the project:

```sh
$ git clone https://github.com/towoe/focus-time.git
$ cd focus-time
$ just install
```

The binary will be installed to `~/.cargo/bin/`. Make sure this directory is in
your `PATH` environment variable. `just install` also writes the completions for
your `$SHELL`, see [Completions](#completions).

## Usage

To use Focus Time, run the following command to start the default focus time of
25 minutes, hide the Sway status bar and send a notification at the end of the
time:

```sh
$ focus-time
```

Set a custom time by specifying the duration with a number and unit (e.g. `5s`,
`10m`, `1h`):

```sh
$ focus-time 20m
```

To change the default behaviour the following options are available:
- `-b, --big`: Show a big countdown, see [Big countdown](#big-countdown)
- `-c, --config`: Path to configuration file
- `-l, --log-level`: Log level (error, warn, info, debug, trace)
- `-n, --no-notification`: Disable timer-end notification
- `-p, --print-time`: Print the remaining time continuously
- `-s, --keep-status-bar`: Keep the status bar visible

## Configuration

Focus Time can be configured using a TOML file. The default location is 
`~/.config/focus-time/config.toml`, or specify a custom path with `-c`.

Example configuration:
```toml
duration = "30m"
no-notification = false
keep-status-bar = false
print-time = false
big = false
```

### Hooks

Commands in the `[hooks]` table run through `sh -c` when a session starts and
when it ends, also when it is stopped early. They run one after another, each
may take up to 10 seconds, and a failing command doesn't stop the session. The
start commands run while the timer already counts down; the end commands wait
for them to finish. Their output, errors included, is hidden; run with
`-l warn` to see which hooks failed.

For example, to switch do-not-disturb on an Android phone through a
[MacroDroid](https://www.macrodroid.com/) webhook trigger:

```toml
[hooks]
start = ["curl -fsS 'https://trigger.macrodroid.com/<device-id>/dnd?state=true'"]
end = ["curl -fsS 'https://trigger.macrodroid.com/<device-id>/dnd?state=false'"]
```

## Big countdown

With `-b` (or `big = true`), the remaining time fills the terminal, drawn by a
program you set in the `[view]` table. It only shows when focus-time runs in a
terminal, so `big = true` is safe for sessions started from a keybinding, and it
replaces `--print-time`.

For example, with [tig](https://github.com/towoe/tigtog) 0.1.2 or later:

```toml
big = true

[view]
command = ["tigtog", "timer", "--locked", "--start", "{seconds}"]
paused = ["tigtog", "timer", "--locked", "--paused", "{seconds}"]
```

`{seconds}` becomes the remaining whole seconds in any argument. focus-time
keeps the time: `command` must count down from `{seconds}`, and every
`focus-time toggle-pause` ends the program with `SIGTERM` and starts the
matching command again. `paused` is optional and shows the frozen time; without
it, a pause leaves only a line with the remaining time.

When the program exits on its own, the session keeps running, and Enter in the
same terminal shows the countdown again. Exit code 130, or dying from `SIGINT`,
aborts the session like `Ctrl-C`.

## Controlling a running instance

When the application is running, you can control it using subcommands. They
talk to the running instance over its control socket, on Linux and macOS.

- `focus-time status`: Show the remaining time and pause state.
- `focus-time toggle-pause`: Toggle the pause state of the timer.
- `focus-time stop`: Stop the timer.

Example:
```sh
$ focus-time status
14:32

$ focus-time toggle-pause
Focus timer toggled pause.

$ focus-time status
14:32 (paused)

$ focus-time stop
Focus timer stopped.
```

The socket is `$XDG_RUNTIME_DIR/focus-time.sock`, or `$TMPDIR/focus-time.sock`
on macOS, and only one session can run at a time. Other programs, like a status
bar, can send it one JSON line and read the reply, here on macOS:

```sh
$ echo '{"cmd":"status"}' | nc -U "$TMPDIR/focus-time.sock"
{"remaining_secs":872,"duration_secs":1500,"paused":false}
```

The other requests are `{"cmd":"stop"}` and `{"cmd":"toggle-pause"}`, which
reply `{"ok":true}`; a failed request replies `{"error":"..."}`.

On Linux, the session also serves the D-Bus interface `org.towoe.FocusTime`,
with the same values from `GetRemainingSecs`, `GetDurationSecs` and `GetPaused`,
or all three at once from `GetStatus`:

```sh
$ busctl --user call org.towoe.FocusTime /org/towoe/FocusTime org.towoe.FocusTime GetStatus
ttb 872 1500 false
```

## Waybar module

[`contrib/waybar/focus-time.sh`](contrib/waybar/focus-time.sh) feeds a Waybar
`custom` module with the remaining time from the D-Bus `GetStatus`. Without a
session it prints empty text, which hides the module.

```sh
$ just install-waybar    # into ~/.config/waybar/scripts
```

Then add `"custom/focus-time"` to a module list in Waybar's config, and the
module itself:

```jsonc
"custom/focus-time": {
    "exec": "~/.config/waybar/scripts/focus-time.sh",
    "return-type": "json",
    "interval": 1,
    "format": "{icon} {text}",
    "hide-empty-text": true,
    "format-icons": { "running": "\uf2f2", "paused": "\uf28b" },
    "on-click": "focus-time toggle-pause",
    "on-click-right": "focus-time stop"
}
```

The icons are Font Awesome's stopwatch and circle-pause, picked by the `alt`
value, `running` or `paused`. The same value is the module's CSS class, so the
style can set the two states apart:

```css
#custom-focus-time.running {
    font-weight: bold;
}

#custom-focus-time.paused {
    opacity: 0.5;
}
```

`percentage` is how much of the session has passed, for a list of
`format-icons`. A session hides Waybar, so the module shows only with `-s` or
`keep-status-bar = true`.

## macOS

On macOS, the timer, the big countdown, the `[hooks]` and the end notification
work. Focus Time doesn't switch Focus modes or hide the menu bar there, so run a
Shortcut from the hooks instead. The config file lives in
`~/.config/focus-time/config.toml`, as on Linux:

```toml
[hooks]
start = ["shortcuts run 'Turn On Do Not Disturb'"]
end = ["shortcuts run 'Turn Off Do Not Disturb'"]
```

Each table can list several commands. Put them all in one `[hooks]` table, since
TOML rejects a second one, and they run in the order given. To also use the
MacroDroid webhook from [Hooks](#hooks), add it to the same arrays:

```toml
[hooks]
start = [
    "shortcuts run 'Turn On Do Not Disturb'",
    "curl -fsS 'https://trigger.macrodroid.com/<device-id>/dnd?state=true'",
]
end = [
    "shortcuts run 'Turn Off Do Not Disturb'",
    "curl -fsS 'https://trigger.macrodroid.com/<device-id>/dnd?state=false'",
]
```

The `-s, --keep-status-bar` option has no effect there.

### OmniWM bar

[`contrib/omniwm/focus-time`](contrib/omniwm/focus-time) is a widget for
[OmniWM](https://github.com/OmniNull/OmniWM)'s workspace bar. It shows the
remaining time while a session runs, dimmed while paused, and a click toggles
the pause. Its provider reads the [control socket](#controlling-a-running-instance)
once a second.

```sh
$ just install-omniwm          # into the `default` shell profile
$ just install-omniwm lake     # into another profile
```

Then add `"focus-time"` to a bar lane in `~/.config/omniwm/shell/shell.luau`, or
pick it under **Settings > Styles & Widgets > Bar**, and approve its provider
when OmniWM asks. A changed `provider.pl` needs approval again. The widget uses
the profile's `lib/look`, which the bundled styles provide.

## Integration

To integrate Focus Time with Sway, you can bind keys to start a 25-minute focus
session and stop the timer using the following configuration.

```ini
# Focus time
bindsym $mod+o exec focus-time 25m
bindsym $mod+Shift+o exec focus-time stop
```

The same for niri:

```kdl
binds {
    Mod+O { spawn "focus-time" "25m"; }
    Mod+Shift+O { spawn "focus-time" "stop"; }
}
```

## Completions

`just install` writes the completions for your `$SHELL`. To write them for
another shell:

```sh
$ just completions bash   # or zsh, fish
```

They go where each shell loads them from, under `$XDG_DATA_HOME` or
`~/.local/share`:

| Shell | File |
| ----- | ---- |
| zsh   | `zsh/functions/Completion/_focus-time`, add the directory to your `fpath` |
| bash  | `bash-completion/completions/focus-time`, or under `$BASH_COMPLETION_USER_DIR` |
| fish  | `fish/vendor_completions.d/focus-time.fish` |

For other shells, `focus-time completions <shell>` prints the script.
