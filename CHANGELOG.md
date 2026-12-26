# MuxRoost changelog

## 0.4.0-preview.2 (unreleased)

- Click terminal links to review them, including Codex file references with line numbers. Ctrl+click on Linux or Cmd+click on macOS opens visible web addresses directly.
- Release terminal workers and PTYs when hidden clients exit. Bound terminal editing operations, recycle hyperlink rows and use tmux for scrollback.
- Disable X11 forwarding on background SSH checks and verify tmux identity on the connection that attaches or reads the pane directory.
- Cancel local probe pipelines together, limit simultaneous polls, share session rows between views and bound the OpenCode status queue.
- Keep mutes and stars across temporary poll failures, separate agent transitions and prevent suppressed alerts from hiding turn endings.
- Keep spaces in command names from shifting command text into notification titles.
- Add Copy attach to the preview, report external launcher failures and discard pending input after a terminal disconnect.
- Honor editor cursor mode and bracketed paste, and copy wide characters from either selected cell.
- Verify the selected pane before previewing it, keep the latest output within 100 lines and 64 KiB, and check detached creation replies before reporting success.
- Show per-host retry timing, refresh idle SSH polls after sleep and pause retries on additional login and configuration errors.
- Publish verified Linux and macOS preview packages independently. Stable releases still require both platforms.
- Clear stale Claude Code subagent counts when a completed turn returns to the prompt. Explicit background work still counts.

## 0.4.0-preview.1

- Open the matching full or Mini terminal from a desktop notification on supported desktops.
- Show the elapsed time for the current session status in Mini.

- Recognize Claude Code’s background wait message and exclude the main thread from the agent switcher count.
- Show visible Codex, Claude Code and nax background counts and defer turn-ended alerts while work remains visible.
- Scroll full and compact terminals with the wheel or trackpad. Page keys and arrows go directly to the terminal application.
- Monitor sessions and open a compact terminal from the Linux tray or macOS menu bar.
- Customize Mini, Pin and Back shortcut letters. Opt in to global Mini and Pin shortcuts.
- Navigate the dashboard with Up and Down and open the highlighted terminal with Enter.
- Handle Ctrl+Tab and Ctrl+Shift+Tab before widget navigation, including from the dashboard.
- Show the agent and session name on desktop notifications.
- On Linux, paint the dashboard before restoring a large or maximized window to prevent a blank startup.
- Reopen at dashboard size after closing Mini. Remember the Mini position across Expand and Mini when the desktop supports positioning.
- Use compact tab close controls, Ctrl+Tab and Ctrl+Shift+Tab to cycle terminal tabs, Ctrl+Shift+W to detach the focused tab and Ctrl+Shift+N to start a new tmux session (Cmd+Shift+N on macOS).
- Mini shows agent icons and status badges, with unmuted waiting and error sessions first.
- Detect Codex, Claude Code and nax activity and input requests in tmux without installing hooks.
- View agent hook sources and copy example configurations from Settings.
- Choose notification types and cooldowns. Errors take priority over waiting and turn-ended messages.
- Connect or disconnect a saved group without restarting healthy connections.

## 0.3.0-preview.1

This preview adds a compact terminal for responding to a running session without leaving Mini.

- Press **Ctrl+1** through **Ctrl+9** in Mini, or **Ctrl+click** a session. **Ctrl+Shift+B** returns to the list and keeps the terminal attached. Use Command on macOS.
- Toggle Mini with **Ctrl+Shift+M** and pinning with **Ctrl+Shift+P**. Adjust pinned Mini opacity in Settings.
- Save SSH profiles with a display name, username, optional port and group. Search by display name or address. Automatic SSH reconnection remains opt-in.
- Preview sessions from the redesigned dashboard, open terminal tabs and work in split views. Modified arrow keys now reach the focused terminal.
- Track recent tmux activity alongside explicit agent status. An active session may reflect any terminal activity. A quiet session can still be running a job.
- Protect sessions against termination through MuxRoost and restore saved tab references across app restarts.

### Installation and preview limitations

Download the platform archive and its matching SHA256 file. Follow the installation steps in README.md. The macOS app is ad hoc signed and has no notarization. Pinning and transparency depend on the desktop compositor. Fullscreen, display removal, long-running SSH recovery and extended soak testing remain open.
