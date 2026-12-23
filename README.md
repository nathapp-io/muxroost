# MuxRoost

Monitor local and remote tmux sessions from a Linux or macOS desktop. Preview one pane live, attach in a terminal tab or your usual terminal, and keep watching other work from a compact pinned window.

**0.3.0-preview.1** · [Changelog](CHANGELOG.md) · [Master plan](MASTER_PLAN.md) · [Tracker](https://github.com/nathapp-io/muxroost/issues/1) · [Builds](https://github.com/nathapp-io/muxroost/actions)

## Install the preview

Download the archive for your platform and its matching `.sha256` file from [GitHub Releases](https://github.com/nathapp-io/muxroost/releases). For an unreleased build, download the artifact from a successful Desktop workflow and extract its ZIP. Open a terminal in the directory containing both files. On Ubuntu 24.04 x86_64 use the following commands.

```sh
sha256sum -c muxroost-Linux-x86_64.tar.gz.sha256
tar xzf muxroost-Linux-x86_64.tar.gz
cd muxroost-Linux-x86_64
sh install.sh
```

Quit any old instance first. Open **MuxRoost** from Applications or run `~/.local/bin/muxroost`. The installer replaces the per-user MuxRoost executable, icon and launcher. No sudo is needed. To run without installing, use `./muxroost` in the extracted directory. Verify the version in Settings. Linux requires OpenSSH, OpenGL, and the desktop's keyboard libraries including libxkbcommon-x11-0 for X11. Install notify-send for Linux notifications.

On macOS, check the corresponding checksum with `shasum -a 256 -c *.sha256`, expand the tarball and run `sh install.sh` from the package directory. The app is ad hoc signed and lacks notarization. Gatekeeper may block downloaded previews. A local source build is also available.

## Daily use

These instructions cover the source tree. Published preview artifacts may have earlier controls. The redesigned desktop builds on Linux x86_64. The macOS build and physical checks on both platforms remain open, including focus, display removal, fullscreen and recovery after minimize.

1. Pick **SSH** or **Local**. Enter the host and optional username or choose a literal alias from the main SSH config. Verify the server fingerprint using OpenSSH in a terminal first. Background polling requires a login that works without prompts. Private keys and passwords stay with OpenSSH.
2. Use **Socket and tmux path** for a named tmux server or custom executable. MuxRoost checks the normal PATH plus common system, Homebrew, Snap, Nix and user locations. If a session is missing, compare the account, socket and `command -v tmux` in your normal login.
3. Choose **Save host**, **Save and connect**, or **Connect once**. A trusted configuration file passed explicitly at launch, such as `muxroost /path/to/muxroost.toml`, always requests connections to its hosts. See [example.toml](example.toml). The configured Linux terminal must support an xterm-style `-e` option.
4. Select a host for **+ Session** or browse all hosts. Press **/** on the dashboard to search by session, host, command, status or pane ID. Star a session to pin it. The **•••** menu offers mute, **+ Window**, **Copy attach** and protection. Stars and mutes last for the connection. Activity records changes and cannot establish success.
5. Click a row to preview it and select a window and pane from the dropdown. Pause or copy the bounded read-only snapshot. Double-click a row or choose **Open here** for a terminal tab. **External** opens a separate client. Clients can share tmux layout and selection.
6. In a terminal tab, choose **Split** and another session. Click the terminal you want to type in. **Single pane** returns to the primary session. Switching to **Dashboard** leaves clients attached. Use **Expand workspace** on wide screens to hide the sidebar.
7. Drag to highlight terminal text, then use **Copy selection**, Ctrl+Shift+C on Linux or Cmd+C on macOS. **Copy screen** copies visible lines. Review pastes containing line breaks or tabs before sending. Use an external terminal for applications requiring complex glyph shaping or full mouse support.

### Saved host groups

Choose **+ Add host** or select a host and click **Edit host** beside its name. Enter the SSH host, username, optional port and group. Set **Display name** to a short label such as **Build server**. You can search by name or address. Clearing the name restores the address label. The name is local to MuxRoost and leaves your SSH configuration unchanged. A blank username or port uses your SSH defaults. Type a group name or choose an existing group. Clear the group field to return a profile to **Ungrouped**.

**Save host** stores the profile without initiating a connection. **Save and connect** also opens the host. **Connect once** leaves saved profiles unchanged. A change to the SSH destination or tmux socket saves a separate profile so existing tabs and protections stay with their original destination. Use **Settings → Saved profiles** to edit or forget old entries. Grouping does not enable automatic SSH connections.

### Mini and recovery

Choose **Mini** in the toolbar to monitor all sessions, pinned sessions first. Scroll for more rows. The header counts unmuted waiting and error sessions. Monitoring continues at a slower cadence and the session list does not forward terminal input. **Expand** or Escape returns to your workspace with surviving tabs. Clicking a Mini row opens its dashboard preview and clears filters. With Mini focused, press **Ctrl+1** through **Ctrl+9** to open the corresponding numbered session in a compact terminal inside Mini. **Ctrl+click** opens any row, including sessions beyond the first nine. Use Command on macOS. Existing terminal tabs are reused.

The compact terminal keeps Mini’s pin and opacity settings. **Back** or **Ctrl+Shift+B** returns to the session list without detaching. **Expand** or **Ctrl+Shift+M** opens the same terminal in the full workspace. While typing in the compact terminal, Escape goes to the terminal application.

Mini shows a colored dot and status for each session. With no [agent hook](integrations/README.md), **watching** means the first sample arrived, **active** means tmux window activity changed in either of the last two poll intervals, and **quiet** means no recent change was detected. A silent job may still be running. Explicit agent states such as **working** and **waiting** take priority. The active count includes both **active** and **working** sessions.

With MuxRoost focused, **Ctrl+Shift+M** toggles Mini and Expand, and **Ctrl+Shift+P** toggles Pin. On macOS use Command instead of Ctrl. **Settings → Pinned Mini opacity** adjusts the background from 60% to 100% (default 85%). Only pinned Mini uses transparency. Text stays opaque. Desktop compositor support varies.

**Pin** requests always-on-top for the window independently of session stars. Use **Minimize** and restore through the desktop window switcher or Dock. Expand fits the saved size to the reported monitor dimensions and keeps the window at its current location. The desktop controls placement, including moving the window after display removal. If it remains offscreen, use the desktop’s window move command. Pinning and placement can vary on Wayland and over fullscreen apps.

### Session lifetime and startup

- Use a tab’s **×** to detach its embedded client. **Disconnect** stops monitoring a host and detaches its tabs. **Reconnect** refreshes inventory. Quitting ends monitoring and closes embedded clients. External terminals remain independent.
- Under normal tmux persistence settings, local and SSH jobs continue after detach. Server shutdown, external termination or policies such as `destroy-unattached` can end sessions.
- **Kill session** requires confirmation. Protection blocks this action only in MuxRoost. Automatic protection of new sessions starts off. If a protected creation is unconfirmed, verify the request has finished before resolving it on the host.
- **Restore open tabs** starts on. Restored tabs are placeholders. Choose **Connect** for an offline host and **Open** once the original server and session match. Dismiss an unavailable record if the server restarted. Saved local profiles connect at startup, as does the default local host with saved tabs or locks. Automatic startup connection for saved SSH profiles starts off. Enable it in **Settings** if desired.

## Privacy and integrations

Keep local app storage private. It can contain preferences, explicitly saved profiles, connection details and server and session identifiers. Only saved profiles and the default local host retain tab references and protection across launches. Locks can persist with tab restoration disabled. MuxRoost does not save terminal contents, typed input or credentials in these records. Avoid sharing private names, configuration and previews.

No cloud account or auto-installed hook is required. [Optional agent adapters](integrations/README.md) report pane status. **Quiet mode** starts enabled and suppresses desktop notifications while preserving visible attention badges. Desktop alerts use generic text and a per-host cooldown.

## Build and remove

Use stable Rust, Cargo, tmux and the platform development tools. Ubuntu build packages include build-essential, pkg-config, libxkbcommon-dev, libwayland-dev and libgl1-mesa-dev. Use Xcode Command Line Tools on macOS.

```sh
cargo test --locked
cargo run --locked
cargo build --release --locked
sh scripts/package.sh
```

To uninstall, remove only the installed MuxRoost files. Linux paths are `~/.local/bin/muxroost`, `applications/muxroost.desktop` and `icons/hicolor/scalable/apps/muxroost.svg` under your data directory (default `~/.local/share` for the latter two). On macOS remove `~/Applications/MuxRoost.app`. Follow the integration guide to remove any hooks you added.
