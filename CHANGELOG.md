# MuxRoost changelog

## Unreleased

## 0.5.3

If you installed 0.5.2 with the installer, update from Settings. For 0.5.1 or earlier, install the new package manually. OpenCode users should replace the installed plugin and helper together.

- Open a session on double-click only when both clicks target the same session, even if a refresh reorders the list.
- Keep the protection indicator, session name and destination visible together in previews and terminal headers.
- Preserve restored tabs when editing a profile between an empty socket name and `default`.

- Fix Linux GTK and X11 linking on systems that discard unused libraries.
- Cancel session and preview clicks when their target changes during a refresh. Wait for a fresh capture before marking resumed previews live.
- Show the session first in Mini terminals, compact previews and same-host splits. Use Pin window to keep MuxRoost above other windows.
- Label search and session controls for screen readers and accept numeric preview divider positions from assistive technology.
- Preserve saved settings when adding an existing destination and confirm executable replacements. Keep ports and socket names visible in narrow titles.

- Show the destination host in terminal and preview headers, narrow session lists and duplicate tabs. Start previews on the pane that needs attention and keep manual pane choices.
- Ask before forgetting a profile. Show muted sessions and distinguish loading previews from live output.
- Enable AccessKit, improve keyboard focus visibility and support keyboard resizing of the preview divider.
- On new hosts, Enter now saves and connects. Choose Connect once for a temporary connection.
- Group settings by task. Use Profiles in the sidebar to manage hosts, Open session to attach and New session to create.

- Keep a close click on its original tab if a refresh removes that tab before release.
- Keep tabs and restored placeholders when verbose SSH output accompanies a missing tmux executable.
- Preserve saved stars and mutes when a temporary tmux path reaches a different server.
- Keep hyperlinks aligned with text when only part of the terminal scrolls.
- Keep OpenCode 1 status updates working after an unknown session is deleted. Replace the installed OpenCode plugin to pick up this fix.

- Detach an embedded client if tmux switches it to a different session. The original tab can reconnect.
- Pause input when the terminal queue fills. Review the command line before continuing.
- Clear OpenCode 2 status on shutdown or stream closure while preserving newer pane events. Upgrade the plugin and helper together.
- After an update restores the previous version, ask you to reopen MuxRoost before retrying.

## 0.5.2

Install this version by hand. Later versions can then be installed from Settings.

- Update from Settings. MuxRoost checks GitHub for a newer release shortly after startup and daily, marks the Settings button with a dot, and installs the new version and reopens when you choose. The previous version is kept as a backup. Turn off **Check for updates automatically** to stop the requests. Updating needs `curl`. 0.5.1 and earlier must be updated by hand once.
- Print the version with `muxroost --version`.
- On macOS, make the installer replace the app instead of copying over it, which could leave old files behind and break the signature.
- Show nax sessions as waiting when nax asks a question, including while background shells are running.
- Show Claude Code as working in the background while sub-agents run, with the newer sub-agent list. It appeared idle.
- Show Claude Code as working in a narrow terminal that cuts off **esc to interrupt**. It appeared as background work while anything else was running.

## 0.5.1

The app works the same as 0.5.0. If you already run 0.5.0, you do not need to update.

- Correct links in the documentation.
- Downloads from 0.4.0-preview.2 to 0.5.0 are no longer published. Use this version instead.

## 0.5.0

Read more without opening a terminal, type with input methods, and fit more hosts on screen. A click in Mini now opens the terminal there instead of the full window.

- Let the session preview use all remaining height, and show it beside the list in wide windows. Drag the line between them to resize and double-click it to reset. Both sizes are saved.
- Type with input methods for Chinese, Japanese, Korean and other languages in terminals. Only confirmed text is sent. Confirmed text with several lines is reviewed like a paste. Tested with Pinyin on macOS. Linux input methods are untested.
- Show bold, italic, underlined and dim text in terminals.
- List connected and saved hosts once, on one line each, with their state in words. Group actions move to a menu, and History, Quiet mode, Settings and Quit stay visible.
- Click a Mini row to open its terminal inside Mini. Ctrl+click (Command on macOS) now opens the preview in the full window.
- Shorten long names in Mini with an ellipsis, make input borders easier to see and show the version only in Settings.

## 0.4.1

Update from 0.4.0 if you use embedded terminals.

- Stop typing and pasting from reaching the terminal while a session, tab or Split menu is open. In 0.4.0 text and Enter could run in the shell behind an open menu.
- Fit Mini to its session list, up to 80% of the screen height, and remember a height you set yourself. Settings can reset it and offers single-line rows.
- Switch between sessions inside a Mini terminal with Ctrl+1–9 (Command on macOS), Ctrl+Tab, Ctrl+Shift+Tab or the header arrows.

## 0.4.0

The first stable release supports Linux x86_64 and macOS 11 or later on Apple silicon and Intel. Monitor local and remote tmux sessions, attach in embedded or external terminals, and follow agent activity in Mini. The macOS app is ad hoc signed and lacks notarization. Gatekeeper may block downloaded copies.

### Changes since preview 3

- Support Intel Macs. One universal macOS archive replaces the Apple silicon archive and requires macOS 11 or later.
- Keep the last known sessions and alerts visible as stale when a host cannot be reached. Actions stay blocked until a poll succeeds.
- Keep the last preview text when a capture fails and try again after the next successful poll.
- Save stars and mutes for saved profiles and the default local host across restarts.
- Add **Reconnect** to disconnected terminal tabs in the full workspace and Mini.
- Show messages and errors in the terminal workspace and Mini as well as the dashboard.
- List waiting and error sessions first on the dashboard, followed by pinned sessions. The selected session stays selected when the order changes.
- Open the sessions that need attention from the alerts count. Notification history stays in the sidebar and Settings.
- Show how long each session has been in its current state in the Status column.
- Explain empty lists and offer **Retry** for each host that cannot be reached.
- Offer **+ Session** in every dashboard view.
- Remove the count of changed windows from the toolbar.
- Try again when macOS briefly refuses to open a terminal while tmux or another program is opening one. Show the reason when a terminal cannot start.
- Detect foreground nax runs behind Bun flags and shell wrappers. Update the nax and OpenCode icons in Mini and Linux notifications.
- Support OpenCode 2 standalone sessions and retain OpenCode 1 support in the same plugin. Replace the installed plugin and restart OpenCode.
- Show foreground notifications in the macOS banner and notification list on macOS 11 and later.
- Prevent shared Codex servers from sending hook events to the wrong tmux pane. Update the installed status helper and use `codex --no-daemon` for interactive hooks.
- Count active Claude Code subagents with visible progress in Mini while ignoring completed switcher entries.
- Focus MuxRoost when Dashboard, Open Mini or Recover window restores a minimized window on macOS.
- Show a pinned window over fullscreen applications on macOS. Unpin the window before making MuxRoost itself fullscreen. The Dock icon appears shortly after launch.
- Launch without taking focus when started from a terminal on macOS. Opening the app from Finder or the Dock still focuses it.
- Report the Codex folder trust prompt as waiting for input.

## 0.4.0-preview.3

- Publish Linux x86_64 and macOS Apple silicon archives and their SHA-256 files together after both platforms pass verification. Preview 2 published only the macOS archive because the release became immutable before the Linux upload.
- Scan annotated version tags with Gitleaks. No changes to session handling or saved settings since preview 2.

## 0.4.0-preview.2

Mini now groups sessions by host and keeps waiting sessions visible even when their host is collapsed. You can search terminal history, rename a session without reopening its tabs, and return to a session from recent agent events.

This preview targets Linux x86_64 and Apple silicon Macs. The macOS app is ad hoc signed and has no notarization. Physical display recovery, real network interruptions and 24-hour stability remain under review. See the [release checks](MASTER_PLAN.md) for details.

### Changes since preview 1

- Group Mini sessions by host with collapsible headings, connection status and alert counts. Keep unmuted waiting and error sessions above collapsed hosts and number only visible sessions.
- Use icons for Expand and Pin in Mini. Include friendly host labels in desktop alerts and add agent badges to the Shell Owl on Linux.
- Keep launch-file terminal overrides separate from saved settings. Report invalid configuration by line or host number without echoing file contents. Unknown settings or invalid hosts cause the whole launch file to be ignored.
- Preserve saved profiles and tab references when Save and connect is blocked. Distinguish local tmux errors from SSH failures.
- Close stale session creation forms when the tmux server changes. Block new windows while protected creation is unresolved and keep active locks when forgetting a connecting profile.
- Ignore stale terminal requests and return Mini to its list when its terminal detaches.
- Search terminal history in Mini, expanded and split views. Highlight matches and navigate with Enter or Shift+Enter.
- Rename tmux sessions from the session menu without reopening tabs.
- Review the last 100 unmuted agent events in memory, including events during quiet mode, and reopen the original session.
- Reduce redraws for idle and hidden terminals, slow the Mini badge pulse and draw adjacent cells with matching background colors together. Host polling intervals are unchanged.
- Keep wrapped selections intact when copying live output. Recognize parentheses in Markdown links and exclude adjacent log labels. Forward Linux Ctrl+X, Ctrl+Space and modified paging keys to terminal applications.
- Prevent verbose SSH diagnostics from blocking inventory. Report oversized results immediately and retain the final error when diagnostics are long.
- Detect OpenCode automatically and keep its pending questions and permissions visible across child sessions with the optional plugin.
- Ignore older prompts above fresh progress and defer turn endings when a matching idle hook still has visible background work.
- Give Mini, expanded and split terminals more rows by combining clipboard actions with the session header and placing window controls beside terminal tabs.
- Use the Shell Owl icon in the dashboard, Mini, desktop launchers and tray.
- Prevent a crash when a terminal resize cuts through a wide character. Isolate parser failures to the affected tab.
- Add a Paste button and Shift+Insert, explain blocked pastes and return to live output after sending a reviewed paste.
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
