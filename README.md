# MuxRoost

Monitor local and remote tmux sessions from a Linux or macOS desktop. Preview one pane live, attach in a terminal tab or your usual terminal, and keep watching other work from a compact pinned window.

**0.2.0 preview** · [Master plan](MASTER_PLAN.md) · [Tracker](https://github.com/nathapp-io/muxroost/issues/1) · [Builds](https://github.com/nathapp-io/muxroost/actions)

## Install the preview

Choose the artifact for your platform from a successful build. Extract the ZIP and open a terminal in the extracted directory. On Ubuntu 24.04 x86_64 use the following commands.

```sh
sha256sum -c muxroost-Linux-x86_64.tar.gz.sha256
tar xzf muxroost-Linux-x86_64.tar.gz
cd muxroost-Linux-x86_64
sh install.sh
```

Quit any old instance first. Open **MuxRoost** from Applications or run `~/.local/bin/muxroost`. The installer replaces the per-user MuxRoost executable, icon and launcher. No sudo is needed. To run without installing, use `./muxroost` in the extracted directory. Verify the version in Settings. Linux requires OpenSSH, OpenGL, and the desktop's keyboard libraries including libxkbcommon-x11-0 for X11. Install notify-send for Linux notifications.

On macOS, check the corresponding checksum with `shasum -a 256 -c *.sha256`, expand the tarball and run `sh install.sh` from the package directory. The app is ad hoc signed and lacks notarization. Gatekeeper may block downloaded previews. A local source build is also available.

## Daily use

1. Pick **SSH** or **Local**. Enter the host and optional username or choose a literal alias from the main SSH config. Verify the server fingerprint using OpenSSH in a terminal first. Background polling requires a login that works without prompts. Private keys and passwords stay with OpenSSH.
2. Use **Socket and tmux path** for a named tmux server or custom executable. MuxRoost checks the normal PATH plus common system, Homebrew, Snap, Nix and user locations. If a session is missing, compare the account, socket and `command -v tmux` in your normal login.
3. Optionally save the profile on this computer. Click **Connect**. Saved profiles are shortcuts. To connect automatically at launch, explicitly pass a trusted configuration file such as `muxroost /path/to/muxroost.toml`. See [example.toml](example.toml). The configured Linux terminal must support an xterm-style `-e` option.
4. Select a host or **All hosts**. Search by name, host, command or pane ID. Use **+ Session** and **+ Window** for new detached work. Pins and per-session mutes last for the current connection. **Changed** indicates window activity, not a successful task.
5. Click **Preview** for a bounded, read-only pane snapshot refreshed every two seconds. Pause, copy or dismiss it. **Open here** and **External** attach to the session's current window. Clients can share tmux layout and selection.
6. Drag to highlight terminal text, then use **Copy selection**, Ctrl+Shift+C on Linux or Cmd+C on macOS. **Copy screen** copies visible lines. Multiline paste needs confirmation. Use an external terminal for applications requiring complex glyph shaping or full mouse support.
7. Choose **Mini** for counters and **Pin** to request always-on-top. **Minimize** leaves monitoring active. Desktop compositors can limit pinning over fullscreen windows. Set notification preferences, poll interval and text size in **Settings**.
8. **Detach tab** closes one embedded client. **Disconnect** stops monitoring one server and detaches its tabs. **Reconnect** reloads its sessions. Exiting ends monitoring and embedded clients. External terminals remain independent. The tmux server controls session lifetime.

## Privacy and integrations

Profiles and UI preferences are stored locally. Do not share connection details, private names or previews publicly. No cloud account or auto-installed hook is required. [Optional agent adapters](integrations/README.md) report pane status. Quiet mode starts enabled. Alerts use generic text and a per-host cooldown.

## Build and remove

Use stable Rust, Cargo, tmux and the platform development tools. Ubuntu build packages include build-essential, pkg-config, libxkbcommon-dev, libwayland-dev and libgl1-mesa-dev. Use Xcode Command Line Tools on macOS.

```sh
cargo test --locked
cargo run --locked
cargo build --release --locked
sh scripts/package.sh
```

To uninstall, remove only the installed MuxRoost files. Linux paths are `~/.local/bin/muxroost`, `applications/muxroost.desktop` and `icons/hicolor/scalable/apps/muxroost.svg` under your data directory (default `~/.local/share` for the latter two). On macOS remove `~/Applications/MuxRoost.app`. Follow the integration guide to remove any hooks you added.
