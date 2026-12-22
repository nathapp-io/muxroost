# MuxRoost

Manage tmux sessions across SSH hosts from a small Linux or macOS desktop window. Keep a browser in front, inspect recent output on demand, and attach in an embedded tab or your preferred terminal.

**Status** — Early development. No stable release yet.

## Getting started

Install stable Rust with Cargo and the system OpenSSH client. On Ubuntu install the native build dependencies with `sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev libgl1-mesa-dev`. On macOS install Xcode Command Line Tools.

Configure a trusted OpenSSH alias and verify connectivity in a terminal first. The remote account needs tmux installed. MuxRoost checks the remote PATH first and adds common Homebrew, system, Snap and per-user locations for each tmux invocation. For other installations, set `tmux_path` in the appropriate `[[hosts]]` block to the absolute path returned by `command -v tmux` in an interactive session. Paths must end in `/tmux` and contain no spaces or shell syntax. Use a test host for initial trials.

```sh
git clone git@github.com:nathapp-io/muxroost.git
cd muxroost
cargo run
```

Use a separate test tmux server for development. Never post real terminal contents, SSH configuration or credentials in public issues.

## Using the prototype

Start with `cargo run` and choose a literal alias from `~/.ssh/config` under **Saved hosts**, or enter a trusted SSH alias or `user@host`, or copy [example.toml](example.toml) to `muxroost.toml`, edit the hosts, and run `cargo run -- muxroost.toml`. To override the SSH account for an IP address, enter the IP under Host and fill in Username. Leave Username empty to use your SSH config or a combined `user@host` destination. Only load a configuration you trust. On Linux the default is `/usr/bin/x-terminal-emulator` when available, with `xterm` as fallback. The Linux terminal setting names an executable with an xterm-compatible `-e` option. macOS uses Terminal.app.

- Click **MuxRoost** to collapse or expand the panel. **Pin** requests always-on-top where supported. Use normal minimize for unobstructed video.
- **Preview** reads a snapshot. **Open here** attaches an interactive tab. **External** opens a separate client. Both attach to the session, which can affect the layout and active window across clients.
- **+ Session** and **+ Window** create detached work on the named host. Closing a tab ends its SSH client. Remote tmux configuration governs how long jobs live.
- **Quiet** is on by default. For a manual status test in a disposable remote pane, run `tmux set-option -p @muxroost working:1`, wait for inventory refresh, then `tmux set-option -p @muxroost done:1`. Remove with `tmux set-option -pu @muxroost`. Use a fresh event ID per turn. No hooks are installed.

On **Sessions**, **Disconnect** stops polling that host and detaches its embedded tabs. External terminals and remote jobs stay open. **Reconnect** resumes monitoring. **Detach tab** closes just the current embedded terminal. Routine inventory refreshes run silently.

Inside **Open here**, drag across the text and click **Copy selection** or press Ctrl+Shift+C on Linux or Cmd+C on macOS. **Copy screen** copies the visible rows. A selection clears when its text changes. The embedded renderer uses a monospace grid, so selection of wide or combining characters may be imprecise. It supports basic keys and single-line paste. Use an external terminal for complex interactive work. A pane without an explicit status has no inferred completion.

[Master plan](MASTER_PLAN.md) · [Tracker](https://github.com/nathapp-io/muxroost/issues/1) · [Milestones](https://github.com/nathapp-io/muxroost/milestones) · [CI](https://github.com/nathapp-io/muxroost/actions) · [Contributing](CONTRIBUTING.md)


## Troubleshooting connections

**Connected** lists panes. **Connected · no sessions** means SSH reached the host but found no server on the selected socket. Check the socket before creating new work. On failure, expand **Connection details** locally and use **Copy diagnostic command** to test the non-interactive login in a terminal. Keep the output private. Verify the host fingerprint independently if prompted. Password-only connections cannot complete background polling. Use **Retry** after resolving the error. The saved host picker reads literal Host entries in the main config. Enter aliases from Include files manually.
