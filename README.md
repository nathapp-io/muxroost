# <img src="assets/muxroost.svg" width="40" align="center" alt=""> MuxRoost

Monitor local and remote tmux sessions from a Linux or macOS desktop. Preview one pane live, attach in a terminal tab or your usual terminal, and keep watching other work from a compact pinned window.

**0.5.2** · [Stable release](https://github.com/nathapp-io/muxroost/releases/tag/v0.5.2) · [Changelog](CHANGELOG.md) · [Master plan](MASTER_PLAN.md) · [Tracker](https://github.com/nathapp-io/muxroost/issues/1) · [Builds](https://github.com/nathapp-io/muxroost/actions)

## Install MuxRoost 0.5.2

Download the archive for your platform and its matching `.sha256` file from [GitHub Releases](https://github.com/nathapp-io/muxroost/releases). Choose Linux x86_64 or macOS. For an unreleased build, download the artifact from a successful Desktop workflow and extract its ZIP. Open a terminal in the directory containing both files. On Ubuntu 24.04 x86_64 use the following commands.

```sh
sha256sum -c muxroost-Linux-x86_64.tar.gz.sha256
tar xzf muxroost-Linux-x86_64.tar.gz
cd muxroost-Linux-x86_64
sh install.sh
```

Quit any old instance first. Open **MuxRoost** from Applications or run `~/.local/bin/muxroost`. The installer replaces the per-user MuxRoost executable, icon and launcher. No sudo is needed. To run without installing, use `./muxroost` in the extracted directory. Verify the version in Settings. Install tmux on each machine whose sessions you want to monitor, including this computer for local sessions. Linux requires OpenSSH, OpenGL, and the desktop's keyboard libraries including libxkbcommon-x11-0 for X11. On Ubuntu 24.04, install GTK 3, Ayatana AppIndicator and the notification utility with `sudo apt install libgtk-3-0t64 libayatana-appindicator3-1 libnotify-bin`. GNOME also needs a panel extension that supports AppIndicator.

On macOS 11 or later, one universal archive supports Apple silicon and Intel Macs. Previews before 0.4.0 support Apple silicon only. Check the corresponding checksum with `shasum -a 256 -c *.sha256`, expand the tarball and run `sh install.sh` from the package directory.

**macOS Gatekeeper warning** — Both preview and stable builds use ad hoc signing. They lack a Developer ID signature and Apple notarization. Gatekeeper may block the downloaded app or report an unidentified developer. Keep your security settings enabled. You can also build locally from reviewed source.

If macOS blocks MuxRoost and you trust the copy you downloaded, allow that one app:

1. Check the download against its `.sha256` file as shown above.
2. Try to open MuxRoost once, then close the warning.
3. Open **System Settings → Privacy & Security** and scroll down to **Security**.
4. Click **Open Anyway** next to the message about MuxRoost. The button stays for about an hour after you try to open the app.
5. Confirm with your login password.

macOS remembers the choice for that copy. See [Apple's instructions](https://support.apple.com/guide/mac-help/open-an-app-by-overriding-security-settings-mh40617/mac). Menu names differ on macOS 12 and earlier.

### Update MuxRoost

Releases after 0.5.1 can update themselves. MuxRoost 0.5.1 and earlier have no updater, so install this release by hand once, using the steps above.

When **Settings** shows that a newer version is available, choose **Update and restart**, then **Restart and update**. A dot on the **Settings** button marks a waiting update. Open terminals detach and their tmux sessions keep running. With **Restore open tabs on startup** on, tabs for saved hosts and the default local host return as placeholders. Tabs for other hosts are not saved. Updating needs `curl`. The update button appears only in a copy that `install.sh` placed at `~/.local/bin/muxroost` or `~/Applications/MuxRoost.app`. Other copies show the notice and **What's new**.

The checksum detects a damaged download. It does not protect against a compromised GitHub account, because the archive and checksum come from the same release.

An update keeps one backup of the version it replaced, in `previous` inside the data directory. To go back, quit MuxRoost and copy the backup over the installed copy. On Linux the data directory is `~/.local/share/muxroost`, or `muxroost` under `XDG_DATA_HOME` if you set it.

```sh
cp ~/.local/share/muxroost/previous/muxroost ~/.local/bin/muxroost
```

On macOS remove the installed app first so that no newer files stay behind. This command does nothing if there is no backup.

```sh
test -d ~/Library/Application\ Support/MuxRoost/previous/MuxRoost.backup &&
  rm -rf ~/Applications/MuxRoost.app &&
  ditto ~/Library/Application\ Support/MuxRoost/previous/MuxRoost.backup ~/Applications/MuxRoost.app
```

## Daily use

These instructions cover the current checkout. Some controls have different labels in 0.5.2. See the [release checks](MASTER_PLAN.md) for platform coverage and limitations.

1. Pick **SSH** or **Local**. Enter the host or choose an SSH alias. Expand **Profile and connection options** for the username, port, display name and group. Verify the server fingerprint using OpenSSH in a terminal first. Background polling requires a login that works without prompts. Private keys and passwords stay with OpenSSH.
2. Use **Socket and tmux path** for a named tmux server or custom executable. MuxRoost checks the normal PATH plus common system, Homebrew, Snap, Nix and user locations. If a session is missing, compare the account, socket and `command -v tmux` in your normal login.
3. On a new host, **Enter** chooses **Save and connect**. Choose **Save only** to store the profile without connecting or **Connect once** to try it without saving. When editing, Enter saves changes without connecting. If the destination is already saved, choose **Connect saved profile** to reuse its settings or **Edit saved profile** to change them. Replacing the saved tmux executable requires confirmation because restored tabs may be removed.
4. Choose **New session** from any dashboard view. Waiting and error sessions are listed first, then pinned sessions. The Status column shows how long each state has been observed. Press **/** on the dashboard to search by session, host, command, status or pane ID. Star a session to pin it. The **•••** menu offers **Rename session**, mute, **+ Window**, **Copy attach** and protection. Stars and mutes survive a temporary poll failure when the same tmux server and session return. For saved profiles and the default local host they also survive disconnecting and restarting MuxRoost. Replacing the tmux server or forgetting the profile clears them. Activity records changes and cannot establish success.
5. Click a row or use **↑** and **↓** to preview sessions in the displayed order. Press **Enter** to open the highlighted session in a terminal tab. Leave the search field or other text controls before using these keys. The preview follows the highest-priority pane until you select another pane in the dropdown. Choose **View** to return to the alert. Attaching opens the tmux session at its active pane, which may differ from the preview. Pause or copy the read-only snapshot of up to 100 lines and 64 KiB. Drag the line between the list and the preview to resize them, or double-click it to reset. You can also Tab to the divider and use the arrow keys to resize or Home to reset. Wide windows show the preview beside the list. MuxRoost remembers both sizes. If the pane moves to another window or the link disappears, refresh the session list and select the pane again. Double-click a row or choose **Open session** for a terminal tab. On narrow previews, **More** contains the copy and external terminal actions. **External** opens a separate client that can stay attached after you quit MuxRoost. Clients can share tmux layout and selection. If the terminal cannot launch, choose **Copy attach** in the preview and run the command in your terminal.
6. In a terminal tab, choose **Split** and another session. On narrow windows, find **Split** and **Single pane** in the **Open…** menu. On the dashboard, **Open session…** lists existing sessions. Check the host in the terminal header before typing. Explicit ports and named sockets appear first so they stay visible in narrow windows. Tabs with matching session names also show their hosts. Click the terminal you want to type in. **Single pane** returns to the primary session. Switching to **Dashboard** leaves clients attached. Use **Expand workspace** on wide screens to hide the sidebar.
7. Mini and expanded terminals share four icons at the right of each session header. Hover to identify **Copy selection**, **Copy screen**, **Paste** and **Find**. Drag to highlight terminal text, then use **Copy selection**, Ctrl+Shift+C on Linux or Cmd+C on macOS. **Copy screen** copies visible lines. Choose **Paste** in the focused terminal or use Ctrl+Shift+V on Linux, Cmd+V on macOS, or Shift+Insert. Review line breaks and tabs before choosing **Paste into terminal**. Pastes over 64 KiB or containing other control characters are blocked. Use an external terminal for applications requiring complex glyph shaping or full mouse support. The terminal shows bold, italic, underlined and dim text. Input methods for Chinese, Japanese, Korean and other languages show the text you are composing at the cursor and send it only when you confirm it. If you switch to another terminal before you confirm, macOS can continue the same word there. Input methods on Linux are untested.

### Terminal input and disconnects

Each embedded tab stays bound to its original tmux session. Switching sessions inside tmux detaches that client. Open the other session from MuxRoost instead. Each embedded client checks its session on the tmux host every half second. Input can still reach the new session until the switch is detected. This check leaves your tmux hooks unchanged.

If a slow terminal fills its input queue, MuxRoost pauses input and shows a warning. Wait for the terminal to catch up, then choose **Resume input**. Check the command line before pressing Enter because some input may be missing.

Embedded terminals follow application cursor mode for arrows, Home and End. When the application enables bracketed paste, MuxRoost marks both single-line and reviewed pastes. A selection that overlaps either cell of a wide character copies the whole character. In live output, copying a selection joins automatically wrapped rows and preserves explicit line breaks. History snapshots and **Copy screen** retain visible row breaks.

When the terminal detects a disconnect, it stops accepting input and clears any paste awaiting review. Choose **Reconnect** to open a fresh attachment when the host is online and the original session is still running. MuxRoost never sends earlier input again. Check the session before repeating a command because some input may already have reached the host.

The embedded terminal uses fonts installed on the desktop for Chinese and extra symbols. On Ubuntu, run `sudo apt install fontconfig fonts-noto-cjk fonts-noto-core fonts-dejavu-core` if characters appear as boxes, then restart MuxRoost. On macOS the app looks for built-in fonts including PingFang and Apple Symbols.

On Linux, Ctrl+C copies a selection or sends an interrupt when nothing is selected. Ctrl+X reaches terminal editors. Ctrl+Space sends the null byte used by some tmux prefix bindings. Insert, Delete, Page Up and Page Down preserve modifiers, with Shift+Insert reserved for paste.

### Terminal search

Click the magnifying glass in a terminal header or press **Ctrl+Shift+F** on Linux or **Cmd+Shift+F** on macOS. In a split view, the shortcut searches the focused terminal. If you assigned F to a window shortcut, use the magnifying glass. Search matches exact, case-sensitive text within each captured row. The newest match is highlighted in gold and the others in mint. **Enter** moves to the next match, **Shift+Enter** moves to the previous one and **Esc** closes search.

Search uses the current wheel snapshot or fetches up to 1,000 earlier lines plus the visible pane, capped at 64 KiB. If history is unavailable, search falls back to the visible terminal. Close and reopen to refresh the snapshot. The query stays on your computer and never reaches the shell.

### Terminal links

In full and compact terminals, hover to underline a link and see its destination. Click to review the target and choose **Open** or **Cancel**. **Ctrl+click** on Linux or **Cmd+click** on macOS opens a visible HTTP or HTTPS address directly. Hidden destinations and local files always require confirmation. Dragging still selects text.

Local Codex references such as `src/main.rs:42:7` and `README.md#L12` open the file in its default application. The line and column are removed before opening. Bare filenames such as `README.md` are also recognized.

Local tabs recognize absolute paths, `~/`, paths such as `./docs/index.html`, and local `file:///` URLs. Relative paths use the active tmux pane’s current directory at click time. SSH tabs only open web links. MuxRoost requests OSC 8 hyperlink support when attaching its embedded client. The application and tmux must both preserve the destination. A label alone cannot recover a missing URL. Plain-text history can still detect visible paths, web addresses and Markdown links.

### Terminal scrolling

In full and compact terminals, use the mouse wheel or trackpad over the terminal. A focused application that requests mouse reporting handles the wheel itself. Otherwise MuxRoost reads the active tmux pane’s history on demand. **Page Up**, **Page Down**, **↑** and **↓** go directly to the terminal application, including when you hold Shift. Wheel back to the bottom, press **Esc** or click **Live** to leave a wheel snapshot. Typing or pressing a navigation key also returns to live input.

The plain-text snapshot is limited to 1,000 previous lines and 64 KiB including the visible screen. It stays in memory while you read. Fetching it does not move other tmux clients into copy mode. A full-screen application may keep its own history outside tmux. In that case use its scrolling controls.

### Optional startup file

Pass a trusted UTF-8 TOML file explicitly with `muxroost /path/to/muxroost.toml`. MuxRoost connects to the listed hosts on that launch, even when saved SSH reconnection is off. The file does not add them to your saved profiles. Start with [example.toml](example.toml). Each `[[hosts]]` entry needs an `alias` and can include `port`, `socket` and `tmux_path`. Use `:local` for this computer and omit the SSH port.

Check the line number or host entry shown if loading fails. An invalid entry or unknown setting causes the whole launch file to be ignored. Saved startup preferences still apply. Keep passwords and private keys out of the file.

On Linux, set `terminal` before the first host entry to override the external terminal for this launch. Provide an executable name or path that accepts `-e`, without arguments. In **Settings → Terminal**, choose **Use saved terminal instead** to end the override or **Reset external terminal** to restore the default preference.

### SSH recovery

Background inventory, previews and tmux commands disable SSH agent, port and X11 forwarding. X11 forwarding lets remote graphical programs display windows on your desktop. Interactive terminal attachments continue to use your OpenSSH forwarding preferences.

Select a host to see its last sync and retry countdown. A network failure delays only that host. Its last known sessions stay listed as **stale** with the time they were last seen, and their alerts still count. Stale sessions cannot be opened, renamed or killed until a poll succeeds. Retries start at six seconds and double up to one minute. Mini and minimized windows wait at least ten seconds. A successful inventory resets the delay. **Retry** checks immediately.

After sleep, MuxRoost brings idle SSH polls forward if the retry clock stopped while suspended. Disconnected and paused hosts stay idle. Background inventory never replays terminal input or session creation. If automatic retries pause, check the SSH configuration, verify the fingerprint or unlock your key in a trusted terminal before selecting **Retry**.

### Saved host groups

Choose **+ Add host** or select a host and click **Edit host** beside its name. Enter the SSH host. Expand **Profile and connection options** to set the username, port and group. Set **Display name** to a short label such as **Build server**. You can search by name or address. Clearing the name restores the address label. The name is local to MuxRoost and leaves your SSH configuration unchanged. A blank username or port uses your SSH defaults. Type a group name or choose an existing group. Clear the group field to return a profile to **Ungrouped**.

**Save only** stores the profile without initiating a connection. **Save and connect** also opens the host. **Connect once** leaves saved profiles unchanged. A change to the SSH destination or tmux socket saves a separate profile so existing tabs and protections stay with their original destination. Use **Profiles** in the sidebar or **Settings → Hosts** to edit or forget old entries. Grouping does not enable automatic SSH connections. Confirming **Forget profile** removes the saved profile, including its tab, lock, pin, mute and pending creation records. Running tmux sessions continue. Protections for that host in the current workspace remain in effect.

The sidebar lists connected and saved hosts together by group. Each line shows the connection state, alerts and session count. Click a saved host to connect it. Choose **Connect all** or **Disconnect all** in the **•••** menu beside a group to act on its members. Connecting preserves already connected sessions. Disconnecting detaches embedded tabs for the group. Busy hosts and profiles with a different active tmux path are skipped. Saved profiles remain available.

### Background monitoring in 0.4

Mini shows how long MuxRoost has continuously observed each session’s current status. The timer resets when the status changes or monitoring is interrupted. A session already working when you connect starts at zero.

On Linux, installed builds request a Shell Owl icon with the matching Mini symbol for Codex, Claude Code, OpenCode or nax. An amber ring marks waiting and error alerts. Other agents use the standard Shell Owl icons. Your desktop controls whether notification icons appear. Click an alert to open the matching terminal in the current view. Mini stays compact. MuxRoost ignores stale session identities. Linux supports clicks for up to two minutes when the desktop and `notify-send` support actions. On macOS, launch the packaged app and allow notifications. The standalone macOS executable displays passive alerts.

Minimize the window to keep monitoring. The Linux indicator or macOS menu bar shows the combined active, working and background session count, or an exclamation mark with the unmuted attention count. Some panels show just the icon. Open the menu for exact counts and up to 30 sessions, with attention first. Select a session to open its compact terminal. **Dashboard**, **Open Mini**, quiet mode and quit are also available. Closing the main window quits the app.

**Settings → Shortcuts** controls the tray and shortcut letters. The tray is enabled by default. It exposes session titles and host labels to your local desktop panel. A separate copy of the executable handles desktop events and exits when MuxRoost stops. It receives no terminal contents or typed input.

In the expanded workspace, **Ctrl+Tab** advances to the next open terminal tab and **Ctrl+Shift+Tab** goes to the previous tab. Both wrap in tab strip order and use Control even on macOS. From the dashboard, they open the first or last already attached tab. Disable cycling in **Settings → Shortcuts**. **Tab** and **Shift+Tab** remain available to terminal applications.

**Ctrl+Shift+W** (**Cmd+Shift+W** on macOS) detaches the focused terminal tab and keeps its tmux session running. In Mini it returns to the list. **Ctrl+W** remains available to the shell. If W is assigned to another action, Settings shows the alternate shortcut.

**Ctrl+Shift+N** (**Cmd+Shift+N** on macOS) opens the new tmux session form, expanding Mini if needed. The focused terminal or selected host determines the default. Otherwise the first available host is selected. Check the host, optionally enter a name, then press Enter or click **Create**. If you assigned N to another action, Settings shows the available shortcut.

Global shortcuts start off. When enabled, **Ctrl+Alt+M** toggles Mini and **Ctrl+Alt+P** toggles Pin from another app. Neither shortcut requests keyboard focus. To intentionally focus MuxRoost, choose **Open Mini** or **Dashboard** from the tray. On macOS use Control+Option with US key positions. Changing a letter also changes its in-app shortcut. On X11 an existing binding can prevent registration. On Wayland the desktop must support the GlobalShortcuts portal and may ask you to approve or change the keys. The compositor may restrict focus requests.

**Codex, Claude Code, nax and OpenCode** work without hooks. Start the agent in a monitored tmux pane. MuxRoost checks the foreground command and uses the last 12 nonblank lines of the visible screen to recognize busy indicators, questions, approvals, errors and idle prompts. Preview labels these estimates **detected**. A recognized `nax run` returning to its shell can also trigger a turn-ended alert. This says nothing about whether the run succeeded.

**Background work** appears as a blue badge when an agent is ready for input but its visible footer reports outstanding work. Mini shows counts per session and totals across sessions. A linked tmux pane contributes once to the totals. Subagents, shells (including Codex background terminals) and other tasks have separate counts. Claude Code’s background wait count takes priority. MuxRoost counts visible Claude subagent progress rows that show elapsed time and token usage. It ignores the switcher total because it includes finished agents. The detector also recognizes nax job summaries. A total with no breakdown appears as tasks. Working, input requests and recognizable failures take priority over the background badge.

The detector reads visible text only. It never opens an agent’s task menu or runs slash commands. Hidden, cropped, translated or expired indicators can lead to missing or inaccurate counts. With automatic detection, a turn-ended alert waits while the pane still shows background work and can fire when it returns to idle.

Detection runs on the tmux host with standard shell tools including `awk` and, for wrappers such as Bun and Node, `ps`. Polling returns status alongside the usual inventory. Screen text and process arguments stay on that host during detection. Opening a preview or terminal still requests its contents. Short turns, custom prompts, translated interfaces and unrecognized wrappers can produce missed or incorrect states. Existing pane events take priority, with one exception. If a matching agent reports idle while its footer still shows background work, MuxRoost waits for that work to clear before announcing a turn ending. Unrecognized screens fall back to tmux activity.

For interactive Codex hooks, run `codex --no-daemon` in each tmux pane. Review the commands in `/hooks`. The [updated helper](integrations/README.md) skips events from a shared server with no matching terminal to prevent updates to another pane. Use automatic detection if your client lacks this flag.

For OpenCode 2, update [status.py](integrations/v1/status.py) and replace the old plugin with the [updated adapter](integrations/v1/muxroost.mjs) saved as `~/.config/opencode/plugins/muxroost.js`. Start each pane with `opencode --standalone` or `opencode run --standalone`. The same adapter supports OpenCode 1.

**Settings → Notifications → Agent status and setup** provides the optional helper and example hooks for Codex, Claude Code and OpenCode. Review and merge them on each agent host. A pane with an explicit event shows its state and source in preview. **Settings → Notifications** lets you choose input requests, errors and turn endings, plus a per-host cooldown. Waiting and errors are selected by default. Turn endings are optional and do not imply success. Turn off **Quiet mode** to receive notifications. Session mute suppresses alerts for that session. An error can interrupt a waiting cooldown. Turn endings have a separate cooldown and cover explicit done events or a transition from working, background, waiting or error to idle for the same agent. Each poll chooses at most one eligible notification per host. A suppressed error or input request cannot hide an eligible turn ending. Initial samples, the first poll after a connection failure and repeated idle samples stay silent.

### Mini and recovery

Click the **alerts** count to list the sessions that need attention now. Choose **History** in the sidebar or **Settings → Notifications → Notification history** for past events. History shows the newest 100 unmuted input requests, errors and turn endings observed since launch, even in quiet mode or when desktop notifications are disabled or cooling down. Linked panes contribute once per transition. **Open** returns to the original session if it is still connected. **Clear** removes all entries. History stays in memory and contains no terminal output or typed input.

Choose **Mini** in the toolbar to monitor all sessions. Unmuted waiting and error sessions appear first under **Needs attention**, with their host names. Mini groups the remaining sessions by host. Pinned sessions lead within each group.

Click a host heading with a chevron to collapse or expand its sessions. Mini remembers this choice until you quit MuxRoost. Alerts stay at the top even when the host is collapsed. Numbered shortcuts skip hidden rows. Each heading shows the connection state and counts grouped sessions separately from alerts. Hover for active counts or retry details. Disconnected hosts remain visible.

Mini fits the rows and host headings up to 80% of the available screen height. Scroll longer lists under the fixed summary. Resize the window vertically to save a preferred list height. Choose **Settings → General → Fit Mini height automatically** to reset it. Enable **Settings → General → Single-line Mini rows** for a denser list. The number next to a status counts background items. Hover over a row for the breakdown.

Hover over the expand and pin icons to see their shortcuts. The header counts unmuted waiting and error sessions. Drag the alert count to move Mini. Monitoring continues at a slower cadence and the session list does not forward terminal input. **Expand** or Escape returns to your workspace with surviving tabs. Click a Mini row to open its terminal inside Mini. **Ctrl+click** opens its dashboard preview in the full window and clears filters. With Mini focused, press **Ctrl+1** through **Ctrl+9** to open the corresponding numbered session in a compact terminal inside Mini. Use Command on macOS. Existing terminal tabs are reused.

Inside a compact terminal, use **Ctrl+1–9** (Command on macOS) to switch directly. **Ctrl+Tab** and **Ctrl+Shift+Tab** cycle forward and backward through Mini sessions, including those beyond nine. Use Control for cycling on both platforms. The header arrows work even when shortcut cycling is disabled. Cycling wraps and skips unavailable sessions. The list order stays fixed while you switch so incoming alerts cannot reassign numbers. Return to the list to refresh the order.

The compact terminal keeps Mini’s pin and opacity settings. **Back** or **Ctrl+Shift+B** returns to the session list without detaching. **Expand** or **Ctrl+Shift+M** opens the same terminal in the full workspace. While typing in the compact terminal, Escape goes to the terminal application.

Mini shows an orange starburst for Claude Code, a white terminal hexagon for Codex, a white and gray block logo for OpenCode and a white terminal prompt with a green checkmark for nax. Green working and amber waiting badges pulse. Errors appear in red and idle sessions in gray. When no agent state is available, **watching** means the first sample arrived, **active** means tmux window activity changed in either of the last two poll intervals, and **quiet** means no recent change was detected. A silent job may still be running. Agent states such as **working** and **waiting** take priority. The active count includes **active**, **working** and **background** sessions.

With MuxRoost focused, **Ctrl+Shift+M** toggles Mini and Expand, and **Ctrl+Shift+P** toggles Pin. On macOS use Command instead of Ctrl. **Settings → General → Pinned Mini opacity** adjusts the background from 60% to 100% (default 85%). Only pinned Mini uses transparency. Text stays opaque. Desktop compositor support varies.

**Pin window** keeps MuxRoost above other windows. Choose **Unpin window** to restore normal window behavior. Session stars are independent of this setting. Use **Minimize** and restore through the desktop window switcher or Dock. Closing in Mini or the compact terminal restores the expanded dashboard size on the next launch. Expand fits the saved size to the reported monitor dimensions. Returning to Mini requests its last dragged position during the same run when the desktop provides coordinates and the monitor dimensions still match. After a monitor size change the normal dashboard shrinks to fit if needed. The desktop controls placement.

If the window disappears after disconnecting a display, choose **Recover window** in the tray or menu bar. This restores the current view, leaves fullscreen and requests a centered window on the primary display. It keeps your tabs and pending confirmation. If the compositor ignores placement, use its window move command. If fullscreen video hides Mini, use the tray count or switch to windowed video. Pinning and placement depend on the compositor, especially on Wayland and in macOS Spaces.

### Session lifetime and startup

- Use a tab’s **×** to detach its embedded client. **Disconnect** stops monitoring a host and detaches its tabs. **Reconnect** refreshes inventory. Quitting ends monitoring and closes embedded clients. External terminals remain independent.
- Under normal tmux persistence settings, local and SSH jobs continue after detach. Server shutdown, external termination or policies such as `destroy-unattached` can end sessions.
- **New session** and **+ Window** create detached work. If the tmux server changes while the new-session form is open, MuxRoost closes the form. Check the host and reopen **New session**. If creation is unconfirmed, refresh and check the inventory before trying again. MuxRoost never automatically repeats a creation request.
- Choose **••• → Rename session** from a session row or an expanded terminal. Use 1–128 ASCII letters, digits, underscores or hyphens, starting with a letter or digit. The name must be unique on that tmux server. The new name is visible to other tmux clients. Open tabs, protections, stars and mutes stay with the same session.
- **Kill session** requires confirmation. Protection blocks this action only in MuxRoost. Automatic protection of new sessions starts off. An unconfirmed protected creation blocks new sessions, new windows and session kills on that host. Verify the request has finished before choosing **Resolve**. Existing locks stay in place.
- **Restore open tabs** starts on. Restored tabs are placeholders. Choose **Connect** for an offline host and **Open** once the original server and session match. A refresh removes open tabs and placeholders when it confirms their sessions have ended or the tmux server has restarted. A connection failure keeps them available for reconnect. Saved local profiles connect at startup, as does the default local host with saved tabs or locks. Automatic startup connection for saved SSH profiles starts off. Enable it in **Settings → Terminal** if desired.

## Privacy and integrations

Keep local app storage private. It can contain preferences, explicitly saved profiles, connection details and server and session identifiers. Only saved profiles and the default local host retain tab references, protection, stars and mutes across launches. Locks can persist with tab restoration disabled. MuxRoost does not save terminal contents, typed input or credentials in these records. Avoid sharing private names, configuration and previews.

MuxRoost asks GitHub for the newest release shortly after startup and then daily, and retries a failed check after an hour. GitHub sees your IP address, as with any web request. Turn off **Settings → General → Check for updates automatically** to stop these requests. **Check now** still asks when you click it.

No cloud account or auto-installed hook is required. [Optional agent adapters](integrations/README.md) report pane status. **Quiet mode** starts enabled and suppresses desktop notifications while preserving visible attention badges. Desktop alerts show the recognized agent, tmux session and host display name, for example **Codex turn ended · mm · Mac Mini**. Without a saved display name, alerts use **This computer** or a numbered label such as **Host 2**. These names may appear on your lock screen. Terminal contents and SSH connection details are excluded. Alerts use a per-host cooldown.

## Build and remove

Use stable Rust, Cargo, tmux and the platform development tools. Ubuntu build packages include build-essential, pkg-config, libgtk-3-dev, libx11-dev, libxkbcommon-dev, libwayland-dev and libgl1-mesa-dev. Use Xcode Command Line Tools on macOS.

```sh
cargo test --locked
cargo run --locked
cargo build --release --locked
sh scripts/package.sh
```

This packages the app for the computer you build on. For a macOS archive that runs on both Apple silicon and Intel, replace the build command with these.

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
sh scripts/build-universal.sh
```

To uninstall, remove only the installed MuxRoost files. Linux paths are `~/.local/bin/muxroost`, `applications/muxroost.desktop` and the icons `muxroost.svg`, `muxroost-busy.svg`, `muxroost-attention.svg` and `muxroost-agent-*.svg` in `icons/hicolor/scalable/apps/`. The launcher and icons are under your data directory (default `~/.local/share`). On macOS remove `~/Applications/MuxRoost.app`. Updates leave a backup of the replaced version in the `previous` directory inside the [data directory](#update-muxroost), so remove that too. Follow the integration guide to remove any hooks you added.
