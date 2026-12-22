# MuxRoost master plan

[Live tracker #1](https://github.com/nathapp-io/muxroost/issues/1) · [Milestones](https://github.com/nathapp-io/muxroost/milestones) · [Build history](https://github.com/nathapp-io/muxroost/actions)

## Product outcome

A developer on Linux or macOS can keep watching a video or typing in Chrome while several remote tmux sessions run. They can check a compact count, inspect one pane, then deliberately open an interactive tab or a separate terminal. Desktop restarts must leave remote jobs intact under normal tmux persistence settings.

## Four workstreams

| Workstream | Decision or deliverable | Progress |
|---|---|---|
| 1. Repository | Public nathapp-io/muxroost, README, Cargo, ignore rules, contribution guide and CI | Initialized |
| 2. Architecture | Native Rust application, OpenSSH transport, terminal architecture below | Selected for prototype |
| 3. MVP | P0–P5 with evidence on each supported desktop | In development |
| 4. Tracking | Six GitHub milestones, nine feature issues and #1 release checklist | Created and assigned |

## 0.2.0 integrated preview

This is the active implementation. Verify the build number in Settings. Use the per-user launcher to avoid starting an earlier extracted copy.

| Area | Included in this build | Remaining verification |
|---|---|---|
| Desktop | Wide host sidebar, compact layout, activity and attention counters, mini view, pin, native minimize, saved window geometry and launcher | Wayland and macOS fullscreen, display hotplug, physical playback |
| Hosts | Explicit local and SSH profiles, socket and path controls, opt-in saved profiles, automatic retry backoff, disconnect and reconnect | Long network interruptions and sleep on physical systems |
| Sessions | Session groups, linked-pane counts, search, favorites, mutes, named sessions, detached windows, live snapshots and stale-target guards | Stress races between validation and tmux actions |
| Terminals | Color grid, wide-character selection, paste review, configurable text size, tabs, external handoff and copy | Full-screen editors, IME, emoji shaping and macOS terminal permissions |
| Alerts | Quiet mode, cooldown, pane activity, optional v1 Codex, Claude Code and OpenCode event bridges | Real turns with installed versions and competing hooks |
| Packages | Locked Rust dependencies, SHA256 files, user-scoped installer, Linux launcher and macOS app | Clean-machine install, signing and notarization, memory and 24-hour soak |

## Release sequence

Treat each prototype as work in progress until its linked checks pass. Start with desktop focus and SSH recovery. Test external and embedded attachment independently after discovery. Agent integration can proceed alongside terminal tests. Package only verified targets for a stable release.

| Milestone | Issue | Original 0.1 baseline | Acceptance scope |
|---|---|---|---|
| P0 Desktop | [#2](https://github.com/nathapp-io/muxroost/issues/2) | Native panel, count, collapse and optional pin | Browser typing, windowed and fullscreen video, PiP on X11, Wayland and macOS Spaces |
| P0 Desktop | [#3](https://github.com/nathapp-io/muxroost/issues/3) | Normal minimize and title-bar movement | Tray or launcher recovery, display removal, persisted geometry |
| P1 SSH | [#4](https://github.com/nathapp-io/muxroost/issues/4) | Trusted aliases, independent workers, timeouts, background login pause | Verify two hosts, Wi-Fi loss, sleep, authentication and retry backoff |
| P2 Sessions | [#5](https://github.com/nathapp-io/muxroost/issues/5) | Search, named sockets, pane snapshots | Linked window deduplication, stale server generation and unusual names |
| P2 Sessions | [#6](https://github.com/nathapp-io/muxroost/issues/6) | Detached session and window creation | Validate races on remote restart and lost replies |
| P3 Terminals | [#7](https://github.com/nathapp-io/muxroost/issues/7) | External adapters and copy attach | Verify desktop launch, shared connections and quit behavior |
| P3 Terminals | [#8](https://github.com/nathapp-io/muxroost/issues/8) | Embedded PTY tabs, resize, scrollback, basic input | Check editors, wide characters, keyboard shortcuts, disconnect and tab cleanup |
| P4 Alerts | [#9](https://github.com/nathapp-io/muxroost/issues/9) | Optional pane events, quiet setting, generic notifications | Versioned OpenCode, Codex and Claude Code adapters, per-session mute and cooldown |
| P5 Distribution | [#10](https://github.com/nathapp-io/muxroost/issues/10) | CI build matrix and preview archives | Clean installations, dependency lock, signing decision, performance and soak evidence |

## Architecture record

This consolidates the earlier monitoring plan and SSH proposal. SSH and both terminal modes are in the first release. No separate daemon, WebView, cloud service or remote agent installation is required for basic use.

1. **Desktop** — Rust with eframe/egui. Keep network tasks on Tokio workers. Only user actions may activate the app or open a terminal. Prefer ordinary windows if the compositor declines pinning. Hidden sessions remain owned by tmux.
2. **Transport** — System OpenSSH uses existing trusted config. TOML holds aliases, optional tmux socket names and the Linux terminal executable. Use non-interactive inventory, no automatic trust changes, SSH agent forwarding disabled during polling and bounded subprocess reads. Interactive SSH uses a separate PTY.
3. **Identity** — Track host, socket, server PID, session, window and pane IDs. Check identity before actions. The guarded commands check the server start time and PID on the destination. Treat untrusted names as display data.
4. **Interaction** — portable-pty plus vt100 provides the first embedded screen. Evaluate alacritty_terminal if editor and Unicode tests expose gaps. No transcript persistence or remote clipboard control. External sessions launch through Terminal.app or a configured Linux executable.
5. **Evidence** — `@muxroost` is an optional pane option with `working`, `waiting`, `done`, `idle` or `error` followed by a colon and event ID. Polling can miss short events. Require explicit lifecycle evidence from future adapters and never infer success from output. Keep notifications generic.

## Release evidence

- Record commit, OS, compositor, tmux version, steps, observed behavior and unresolved risks on the relevant issue. Link the PR and update #1 and this table when checks pass.
- In a disposable setup, exercise two hosts with overlapping names, 30 panes, one disconnected host, a server restart, linked windows and both terminal modes. Confirm that no user input is replayed.
- Measure with YouTube running. Targets are discovery within four seconds while visible, preview p95 below 1.5 seconds on a healthy LAN, under 2% of a logical core at idle for five minutes and no unbounded growth over 24 hours.
- CI covers compilation, automated tests and archive generation. A passing build cannot establish native focus behavior, signing, actual SSH compatibility or uninterrupted playback. Keep #1 open until those release decisions are recorded.
