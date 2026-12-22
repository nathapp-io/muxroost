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
