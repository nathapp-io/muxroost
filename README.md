# MuxRoost

Manage tmux sessions across SSH hosts from a small Linux or macOS desktop window. Keep a browser in front, inspect recent output on demand, and attach in an embedded tab or your preferred terminal.

**Status** — Early development. No stable release yet.

## Getting started

Install stable Rust with Cargo and the system OpenSSH client. On Ubuntu install the native build dependencies with `sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev libgl1-mesa-dev`. On macOS install Xcode Command Line Tools.

Configure a trusted OpenSSH alias and verify connectivity in a terminal first. The remote account needs tmux on its non-interactive PATH. Use a test host for initial trials.

```sh
git clone git@github.com:nathapp-io/muxroost.git
cd muxroost
cargo run
```

Use a separate test tmux server for development. Never post real terminal contents, SSH configuration or credentials in public issues.

## Using the prototype

Start with `cargo run` and enter a trusted SSH alias, or copy [example.toml](example.toml) to `muxroost.toml`, edit the hosts, and run `cargo run -- muxroost.toml`. Only load a configuration you trust. The Linux terminal setting names an executable with an xterm-compatible `-e` option. macOS uses Terminal.app.

- Click **MuxRoost** to collapse or expand the panel. **Pin** requests always-on-top where supported. Use normal minimize for unobstructed video.
- **Preview** reads a snapshot. **Open here** attaches an interactive tab. **External** opens a separate client. Both attach to the session, which can affect the layout and active window across clients.
- **+ Session** and **+ Window** create detached work on the named host. Closing a tab ends its SSH client. Remote tmux configuration governs how long jobs live.
- **Quiet** is on by default. For a manual status test in a disposable remote pane, run `tmux set-option -p @muxroost working:1`, wait for inventory refresh, then `tmux set-option -p @muxroost done:1`. Remove with `tmux set-option -pu @muxroost`. Use a fresh event ID per turn. No hooks are installed.

The first embedded renderer shows plain text and a cursor, with basic keys and single-line paste. Use an external terminal for complex interactive work. A pane without an explicit status has no inferred completion.

[Master plan](MASTER_PLAN.md) · [Tracker](https://github.com/nathapp-io/muxroost/issues/1) · [Milestones](https://github.com/nathapp-io/muxroost/milestones) · [CI](https://github.com/nathapp-io/muxroost/actions) · [Contributing](CONTRIBUTING.md)
