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
| 4. Tracking | [Release tracker #1](https://github.com/nathapp-io/muxroost/issues/1) | Implementation in #2–#9 merged. [#21](https://github.com/nathapp-io/muxroost/issues/21) tracks desktop and integration acceptance. [#10](https://github.com/nathapp-io/muxroost/issues/10) tracks distribution and performance. |

## 0.4.0-preview.3 release checks

Both preview 2 builds passed, but GitHub rejected the second platform upload after the release became immutable. Preview 3 requires both builds to pass and both archive checksums to match before publishing all four files together. Verify both downloads against their published checksums. Carry forward the manual checks in [#10](https://github.com/nathapp-io/muxroost/issues/10) and [#21](https://github.com/nathapp-io/muxroost/issues/21).

## 0.4.0-preview.2 release checks

Verification updated on 27 December 2026. The [Desktop workflow for 93ced0a](https://github.com/nathapp-io/muxroost/actions/runs/52056291889) passed on Ubuntu and macOS. The [secret scan for 93ced0a](https://github.com/nathapp-io/muxroost/actions/runs/52056291789) passed. The release workflow rebuilds and checks each platform from the version tag.

| Check | Evidence | Remaining work |
|---|---|---|
| Settings and privacy | Regression tests covered blocked profile edits, restored settings, invalid launch files and exclusion of temporary profile data, preview text and event history from saved preferences. | Check the packaged app with a clean profile and an existing profile. |
| Application and SSH | On Linux x86_64 at `93ced0a`, 164 Rust tests passed in the regular suite. Both private OpenSSH tests, the font test and xterm handoff under Xvfb passed separately. Live tmux inventory and agent event checks passed. | Check physical X11, Wayland and macOS desktops, real SSH interruptions and agent turns in [#21](https://github.com/nathapp-io/muxroost/issues/21). |
| Distribution | CI verified the installed Linux package with 30 disposable panes and checked the installed macOS bundle and ad hoc signature. The release script passed against a mock publisher. | Check downloads on fresh machines, including Gatekeeper behavior, and verify the release tag and checksums in [#10](https://github.com/nathapp-io/muxroost/issues/10). |
| Performance | The 26 December Linux X11 build passed the 30-pane inventory, idle CPU (0.293% of one core) and job survival (30/30) checks. Median time for 100 headless frames over seven release runs was 6.44 ms for Mini with 30 simulated sessions and 12.54 ms for a 140 × 42 terminal. | Measure native idle CPU and preview latency on the release build. Complete a 24-hour soak to assess memory growth and job survival. |

### Native Linux idle check

On 26 December 2026, the Linux x86_64 candidate (SHA256 `550bde5ae9cbdce74fa8abba76070efc7916d505ca4c3b733365363ba7b96962`) ran on X11 with tmux 3.4. The installed binary had the same digest. The first inventory query completed in 0.60 seconds. During the 300-second measurement, main-process CPU averaged 0.293% of one logical core against a target below 2%. RSS started at 175.14 MiB and ended at 174.39 MiB. The run recorded 101 inventory queries including warmup. All 30 jobs survived app termination.

The separate 24-hour run was cancelled on request at 23:24 MYT on 26 December after about two minutes. Run `native-20261226-231747-iqieX2` provides no full-day stability verdict.

### Earlier performance evidence

[PR #19](https://github.com/nathapp-io/muxroost/pull/19) recorded three five-minute runs on Ubuntu 24.04 with Xvfb and software rendering. Main-process CPU fell from 6.403% to 3.693% to [1.273% of one core](https://github.com/nathapp-io/muxroost/actions/runs/51625096914). All 30 tmux jobs survived each run. The last run recorded 101 inventory queries and RSS rose by 444 KiB. It met the idle CPU target in CI.

Four local monitoring logs from 25 December ended when their monitored process exited. The longest covered 3 hours 18 minutes. None recorded a complete 24-hour session or a candidate binary checksum. Keep the physical desktop and full-day checks open.

### Candidate smoke test

1. Verify the archive checksum, install the candidate and confirm the version in Settings. Check saved profiles and test a launch-file override followed by a normal launch.
2. Collapse a host in Mini and trigger a waiting session on it. Verify that the alert stays above the host list, shortcuts skip hidden rows and the disconnected host heading remains visible. Use disposable local and SSH sessions. Search in Mini, expanded and split views. Check clipboard input, Unicode, mouse scrolling and links. Rename a session and verify attached clients, protection and tab identity.
3. Exercise Codex, Claude Code, nax and OpenCode. Check permission prompts, completion and muted sessions. Confirm history opens the original session and clears on restart. Verify desktop clicks in both views. Check friendly host labels and agent badges on a Linux desktop that supports notification icons.
4. Follow the P0–P5 checks below, including physical display recovery, SSH interruption, job survival and the controlled soak. Record platform, build, pass or failure and remaining risks without terminal output or private host names.

## Implementation verification

On 27 December 2026, review of the merged work for #2–#9 confirmed successful Desktop runs for [X11 focus and recovery](https://github.com/nathapp-io/muxroost/actions/runs/51588999270), [SSH recovery](https://github.com/nathapp-io/muxroost/actions/runs/51599551027), [tmux inventory and creation](https://github.com/nathapp-io/muxroost/actions/runs/51602667824), [terminal handoff](https://github.com/nathapp-io/muxroost/actions/runs/51605297353) and [agent events](https://github.com/nathapp-io/muxroost/actions/runs/51612638975). Record release-build reruns and the remaining P0–P4 checks below in [#21](https://github.com/nathapp-io/muxroost/issues/21).

## P0 desktop acceptance

Headless tests cover global shortcuts without focus requests, display shrink after minimize, and tray recovery during a confirmation. The isolated X11 check uses Openbox and a second client for typing, fullscreen, pinning and minimize/restore. These checks leave physical playback and compositor behavior open.

- [#2](https://github.com/nathapp-io/muxroost/issues/2) — On X11, Wayland and macOS Spaces, type in Chrome across several polls and toggle Mini and Pin. Verify the text and active window. Check playback, video controls, fullscreen and picture-in-picture. Record whether Mini stays visible and whether the tray fallback works.
- [#3](https://github.com/nathapp-io/muxroost/issues/3) — Drag the Mini count to a secondary monitor. Minimize, unplug the display and restore from the tray or Dock. Try Recover window, expand and relaunch. Check mixed scaling, equal-size monitors and a monitor left of the primary. Confirm the title bar is reachable and attached sessions survive.

## P1 SSH acceptance

Run `sh tests/ssh-probe.sh` on Linux with the OpenSSH client and server installed. It uses disposable keys and one-shot sshd processes over pipes. Checks cover unknown and changed keys, denied login, concurrent healthy and offline hosts, and recovery against a fixed inventory after 1 MiB of diagnostics. Mock probes check the 64 KiB output boundary and authentication errors after long diagnostics. Rust tests cover quoted aliases, retry delays, paused connections and simulated suspend.

For [#4](https://github.com/nathapp-io/muxroost/issues/4), verify two real SSH destinations on Linux and macOS. Interrupt one route, then suspend and restore the desktop. Record retry timing, unaffected host behavior, any prompts and tmux job survival. Confirm a manually disconnected host remains disconnected and no input is replayed.

## P2 inventory and creation acceptance

The disposable tmux test in `scripts/verify.sh` covers identical session names on two sockets, linked and unlinked panes, a 30-pane inventory, stale server IDs and creation while a control-mode client is attached. Local fixtures bound previews to 100 lines and 64 KiB and simulate a committed session with a missing acknowledgement. Confirm the same cases across two real SSH hosts with server restart and connection loss in [#21](https://github.com/nathapp-io/muxroost/issues/21) for the work from #5 and #6.

## P3 terminal acceptance

The Linux Xvfb test in `tests/terminal.sh` attaches xterm and an embedded PTY to a disposable session. It checks the external client after the launcher exits and the pane process after detach. The private OpenSSH test interrupts a client with partial input and a paste pending review, then checks a fresh connection. Rust tests exercise resize, focus, wide selections, bracketed paste, editor keys and the Linux and macOS launch arguments.

For [#7](https://github.com/nathapp-io/muxroost/issues/7) and [#8](https://github.com/nathapp-io/muxroost/issues/8), verify Terminal.app permission prompts and handoff on macOS. Exercise real editors, shared SSH connections, network loss during typing and remote job survival on both desktops.

## P4 alert acceptance

Run `node tests/agent-events.mjs` to exercise the Codex and Claude Code example hooks and OpenCode plugin with the shipped Python helper, a temporary home and an isolated tmux pane. Rust tests cover notification bodies and numeric click targets, linked panes, mute and quiet behavior, agent changes, recovery after poll failures and independent cooldowns.

For [#9](https://github.com/nathapp-io/muxroost/issues/9), check real turns with installed versions and existing hooks on both platforms. Verify prompts, errors, completion, muted sessions and notification clicks. Record agent and desktop versions without including private terminal output.

## 0.4.0 background monitoring

Preview 2 fixtures cover a Claude Code completion timestamp above an update banner, a retained agent switcher count, and explicit shell or agent work after completion.

Simulated tmux inventories cover background task counts, linked panes and completion timing. Headless terminal tests cover mouse reporting, wheel scrollback and terminal navigation key forwarding at both viewport sizes. A mock host verifies the history identity guard and byte limit. Live checks remain open for SSH, tmux and agent-specific status displays.

Linux startup now defers large and maximized window restoration until after the first paint. Headless tests cover command ordering. Verify visible startup on X11 with display scaling.

Headless tests cover Mini position requests, expanded size recovery, tab cycling and the new-session shortcut. Verify placement and tab close control sizing on a physical desktop.

Codex, Claude Code, nax and OpenCode status detection now runs on the tmux host during polling. Simulated inventories cover foreground wrappers, visible prompts, fallback, event precedence and batch completion. Real turns over SSH and macOS process matching still need verification.

Headless tests cover Mini elapsed time, reuse of open terminals and rejection of outdated notification targets with the tray disabled. Verify actual notification clicks on Linux and the bundled macOS app.

Preview candidate 0.4.0-preview.1 includes a tray and menu bar, agent event sources, opt-in global shortcuts, saved group actions, configurable shortcut letters and notification preferences. Desktop integration runs in a child process with a private pipe. Closing the main app still quits. No desktop helper is installed on remote hosts.

Check registration, conflicts, minimize and restore on X11, portal consent on Wayland and Control+Option shortcuts on macOS. Test a live turn in each agent, including permission prompts, errors and muted sessions. Confirm group disconnect preserves tmux jobs.

## 0.3.0 redesign and terminal workspace

**Phases 1–5 shipped in [0.3.0-preview.1](https://github.com/nathapp-io/muxroost/releases/tag/v0.3.0-preview.1). [Linux and macOS CI](https://github.com/nathapp-io/muxroost/actions/runs/51340928124) passed 52 tests each. Physical acceptance remains open.** Use the [interactive mockup](mockups/muxroost.html) for visual hierarchy and interactions. Follow the [implementation plan for phases 1–5](docs/superpowers/plans/2026-12-23-muxroost-redesign.md) in order. The mockup simulates hosts and restarts. Native behavior takes precedence over demo data.

| Phase | Deliverable | Acceptance |
|---|---|---|
| 1. UI foundation | Dark graphite surfaces, mint accents, typography, icons and responsive sidebar | Navigation, hosts, settings, quiet mode and window controls stay reachable at compact widths |
| 2. Dashboard | Searchable session table, host filters, pinned and attention views, activity history and shared preview | Single click previews, double click opens a tab. Keep pane choice, session and window creation, external handoff and copy attach |
| 3. Terminal workspace | Dashboard tab, status dots, full terminal tabs, split views and expandable workspace | Two distinct sessions share a view. Only the focused terminal receives input. Switching views preserves clients |
| 4. Session lifecycle | Protection, explicit kill confirmation, detach, tab restoration and connection preferences | Local and SSH sessions survive ordinary close and exit. A protected or stale target cannot be killed through MuxRoost |
| 5. Mini view | Compact session list, attention count, pin and expand | Monitoring continues without stealing focus. Expanding restores the previous workspace and size |
| 6. Release verification | Linux and macOS builds, regressions and physical desktop acceptance | Resume the open P0–P5 checks below and record fresh evidence against the redesigned build |

### Redesign constraints

- Keep Rust/egui, system OpenSSH and tmux on Linux and macOS.
- Closing a tab, disconnecting a host or quitting only detaches owned clients. Never send exit, Ctrl+C or kill-session during cleanup.
- Require confirmation for every kill. Protection blocks killing through MuxRoost only.
- Restore open tabs by default. Automatic SSH reconnection and automatic protection of new sessions default to off.
- Quiet mode defaults to on. Suppress desktop notifications while retaining visible attention badges.
- Persist no terminal content, typed input or secrets. Save host profiles only by explicit choice.

Under ordinary tmux persistence settings, remote and local jobs continue after detach. Server shutdown, external termination and tmux policies such as destroy-unattached can still end sessions. A restored SSH tab waits for a connection unless the host was explicitly authorized for startup. Keep existing user-supplied startup configuration supported.

## 0.2.0 integrated preview

This is the published baseline. The redesign is now versioned as 0.3.0-preview.1. Verify the build number in Settings. Use the per-user launcher to avoid starting an earlier extracted copy.

| Area | Included in this build | Remaining verification |
|---|---|---|
| Desktop | Wide host sidebar, compact layout, activity and attention counters, mini view, pin, native minimize, saved window geometry and launcher | Wayland and macOS fullscreen, display hotplug, physical playback |
| Hosts | Explicit local and SSH profiles, socket and path controls, opt-in saved profiles, automatic retry backoff, disconnect and reconnect | Long network interruptions and sleep on physical systems |
| Sessions | Session groups, linked-pane counts, search, favorites, mutes, named sessions, detached windows, live snapshots and stale-target guards | Stress races between validation and tmux actions |
| Terminals | Color grid, wide-character selection, paste review, configurable text size, tabs, external handoff and copy | Full-screen editors, IME, emoji shaping and macOS terminal permissions |
| Alerts | Quiet mode, cooldown, pane activity, optional v1 Codex, Claude Code and OpenCode event bridges | Real turns with installed versions and competing hooks |
| Packages | Locked Rust dependencies, SHA256 files, user-scoped installer, Linux launcher and macOS app | Clean-machine install, signing and notarization, memory and 24-hour soak |

## Release sequence

The P0–P5 milestones below track release evidence separately from the redesign phases. Carry all open checks forward. Run focused regression tests during each phase, then start full acceptance with desktop focus and SSH recovery. Test external and embedded attachment independently after discovery. Agent integration can proceed alongside terminal tests. Package only verified targets for a stable release.

| Milestone | Issue | Original 0.1 baseline | Acceptance scope |
|---|---|---|---|
| P0 Desktop | [#2](https://github.com/nathapp-io/muxroost/issues/2) | Native panel, count, collapse and optional pin | Browser typing, windowed and fullscreen video, PiP on X11, Wayland and macOS Spaces |
| P0 Desktop | [#3](https://github.com/nathapp-io/muxroost/issues/3) | Normal minimize and title-bar movement | Tray or launcher recovery, display removal, persisted geometry |
| P1 SSH | [#4](https://github.com/nathapp-io/muxroost/issues/4) | Trusted aliases, independent workers, timeouts, background login pause | Verify two hosts, Wi-Fi loss, sleep, authentication and retry backoff |
| P2 Sessions | [#5](https://github.com/nathapp-io/muxroost/issues/5) | Search, named sockets, pane snapshots | Linked window deduplication, stale server generation and unusual names |
| P2 Sessions | [#6](https://github.com/nathapp-io/muxroost/issues/6) | Detached session and window creation | Validate races on remote restart and lost replies |
| P3 Terminals | [#7](https://github.com/nathapp-io/muxroost/issues/7) | External adapters and copy attach | Verify desktop launch, shared connections and quit behavior |
| P3 Terminals | [#8](https://github.com/nathapp-io/muxroost/issues/8) | Embedded PTY tabs, resize, scrollback, basic input | Check editors, wide characters, keyboard shortcuts, disconnect and tab cleanup |
| P4 Alerts | [#9](https://github.com/nathapp-io/muxroost/issues/9) | Optional pane events, quiet setting, agent and session notifications | Versioned OpenCode, Codex and Claude Code adapters, per-session mute and cooldown |
| P5 Distribution | [#10](https://github.com/nathapp-io/muxroost/issues/10) | Locked builds, isolated installs and Linux 30-pane smoke test | Clean machines, signing decision, native performance and 24-hour soak evidence |

## Architecture record

This consolidates the earlier monitoring plan and SSH proposal. SSH and both terminal modes are in the first release. No separate daemon, WebView, cloud service or remote agent installation is required for basic use.

1. **Desktop** — Rust with eframe/egui. Keep network tasks on Tokio workers. Only user actions may activate the app or open a terminal. Prefer ordinary windows if the compositor declines pinning. Hidden sessions remain owned by tmux.
2. **Transport** — System OpenSSH uses existing trusted config. TOML holds aliases, optional tmux socket names and the Linux terminal executable. Use non-interactive inventory, no automatic trust changes, SSH agent forwarding disabled during polling and bounded subprocess reads. Interactive SSH uses a separate PTY.
3. **Identity** — Track host, socket, server PID, session, window and pane IDs. Check identity before actions. The guarded commands check the server start time and PID on the destination. Treat untrusted names as display data.
4. **Interaction** — portable-pty plus vt100 provides the first embedded screen. Evaluate alacritty_terminal if editor and Unicode tests expose gaps. No transcript persistence or remote clipboard control. External sessions launch through Terminal.app or a configured Linux executable.
5. **Evidence** — `@muxroost` is an optional pane option with `working`, `waiting`, `done`, `idle` or `error` followed by a colon and event ID. Polling can miss short events. Require explicit lifecycle evidence from future adapters and never infer success from output. Include the agent and session name in alerts. Omit terminal content and connection details.

## Release evidence

### P5 distribution checks

Build with `cargo build --release --locked`, then run `sh scripts/package.sh` and `sh tests/package.sh`. The latter checks the checksum and installs twice into a temporary home. Linux CI also launches the installed binary on Xvfb and checks that it polls 30 panes and the same jobs survive termination. macOS CI verifies the installed ad hoc signature. The preview has no notarization or Developer ID signature. Linux provides SHA256 checksums without a detached signature.

On fresh Ubuntu and macOS machines, follow the README with downloaded artifacts. Record the archive digest, desktop, dependencies, security prompts, launcher behavior, version, reinstall and uninstall results in #10. Preserve default security settings. A temporary home on a build runner cannot expose all missing runtime dependencies or Gatekeeper behavior.

Run `cargo test --release --locked mini_thirty -- --nocapture` to exercise 30 simulated sessions on five hosts. The test rotates a waiting session across hosts for 100 frames and verifies that alerts stay first, collapsed groups stay hidden and the first nine shortcuts remain distinct.

For a repeatable terminal rendering check, run `cargo test --release --locked uniform_terminal -- --nocapture`. It measures 100 headless egui frames with a solid terminal background. Compare runs on the same machine. It excludes GPU presentation, SSH and PTY output processing. Use the desktop soak below for idle CPU and memory evidence.

Run the following from the matching source checkout in a disposable desktop account with tmux installed. Quit other MuxRoost instances, keep the dashboard visible and prevent sleep. On macOS use `$HOME/Applications/MuxRoost.app/Contents/MacOS/muxroost` for the binary.

```sh
binary="$HOME/.local/bin/muxroost"
python3 tests/soak.py "$binary" --seconds 300 > idle.log
python3 tests/soak.py "$binary" --seconds 86400 > soak.log
```

Each run starts a private tmux server and 30 sleeping jobs, waits for a full inventory query and samples after five seconds of warmup. Check the final survival message and process exit status. Compare cumulative main-process CPU against the five-minute target below. Inspect RSS over the full day for a sustained upward trend and check helper processes separately. The short CI run supplies no performance verdict.

Measure visible discovery and preview separately with video playing. On a healthy LAN, record the screen while creating a pane and then selecting panes with distinct markers. Time creation to visible listing and each selection to the matching rendered marker. Report the slowest discovery and the 19th fastest of 20 preview times (p95), including any timeouts as failures. The first local inventory query excludes rendering and network latency.

On 28 December 2026 the maintainer accepted preview latency on macOS without the screen recording. Key press to preview text received had a p95 of 0.231 seconds over 20 selections. Drawing time was not measured and no video was playing. See #10.

### Earlier verification

Phase 6 started on 2026-12-23 on Ubuntu 24.04.5 x86_64 with Cargo and rustc 1.100.1. The locked offline release build, rustfmt check, Clippy with warnings denied, 51 Rust tests, two Python hook tests and JavaScript syntax check passed. The Linux preview archive passed checksum verification and a temporary per-user install reproduced the release executable and created the launcher.

The sandbox denied socket creation for tmux 3.4, blocking the shell test and requiring the disposable server test to be filtered out. The Xvfb launch failed with XOpenDisplayFailed. Native desktop, real SSH and macOS checks remain open. Commit metadata was unavailable.

Run `sh scripts/verify.sh` on each native target for the automated checks. Record physical acceptance separately.

- Record commit, OS, compositor, tmux version, steps, observed behavior and unresolved risks on the relevant issue. Link the PR and update #1 and this table when checks pass.
- In a disposable setup, exercise two hosts with overlapping names, 30 panes, one disconnected host, a server restart, linked windows and both terminal modes. Confirm that no user input is replayed.
- Measure with YouTube running. Targets are discovery within four seconds while visible, preview p95 below 1.5 seconds on a healthy LAN, under 2% of a logical core at idle for five minutes and no unbounded growth over 24 hours.
- CI covers compilation, automated tests and archive generation. A passing build cannot establish native focus behavior, signing, actual SSH compatibility or uninterrupted playback. Keep #1 open until those release decisions are recorded.
