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
| 4. Tracking | [Release tracker #1](https://github.com/nathapp-io/muxroost/issues/1) | Implementation in #2–#9 merged. [#11](https://github.com/nathapp-io/muxroost/issues/11) tracks desktop and integration acceptance. [#10](https://github.com/nathapp-io/muxroost/issues/10) tracks distribution and performance. |

## 0.5.3 release checks

This release includes #17 through #21. The [Linux job](https://github.com/nathapp-io/muxroost/actions/runs/53310555572/job/165096533542) and the [Intel macOS workflow](https://github.com/nathapp-io/muxroost/actions/runs/53311952439) passed on the merged source. GitHub could not allocate an Apple silicon runner. The Intel workflow built both architectures.

The local Apple silicon verification script passed 333 Rust tests, hooks, tmux checks, formatting, Clippy and a release build. Debian ARM64 passed 344 standard tests plus the two private SSH tests and external terminal handoff. X11 and AT-SPI checks ran on a disposable display. VoiceOver, Wayland and display scaling changes remain unverified.

### Recovery scenarios

- Exercise two embedded clients on a disposable tmux server, including a delayed attach, a rename and a session switch. Preserve user hooks and both sessions. Detection is periodic, so input during the interval can reach the switched session.
- Check that input congestion pauses sending until explicitly resumed, and that a restored install requires reopening before the next update.
- Exercise OpenCode stream shutdown and replacement of the pane marker by another writer.

## 0.5.2 release checks

0.5.2 contains #13, #14 and #15. The Release workflow verifies both platform packages before publication.

- **Passed** — The new screen detection cases for nax questions, Claude Code sub-agents and narrow terminals, which run in the Rust tests on both systems.
- **Waived for this release** — On 1 January 2027 the maintainer accepted the open macOS update checks below as untested. They remain unverified and do not block 0.5.2.
- **After publication** — Confirm the update from 0.5.2 using the published 0.5.3 files on both systems.

## In-app update checks

Checked on 1 January 2027 on Linux x86_64 (Ubuntu). The app runs below used a private Xvfb display with no window manager, a private D-Bus session and tmux server, and temporary home and data directories. Except where noted, they used local 9.0.0 and 9.0.1 builds of the final code and a local release served by a stand-in `curl`.

- **Passed, outside that display** — `scripts/verify.sh` (317 Rust tests, 5 ignored, plus hooks, tmux, formatting, Clippy and the release build), `scripts/package.sh` and `tests/package.sh` without `--desktop`, run from the checkout with no display.
- **Passed, update** — On the default local host with a terminal tab open and a job in tmux, one window returned as 9.0.1 with the same launch file. The job kept its process, the tab returned as a placeholder and attached on click, the new process had no defunct children and no old client stayed attached. The backup reported 9.0.0, the launcher and icons were in place and no `.new` file was left.
- **Passed, restore and second update** — The README command for Linux brought back 9.0.0. Updating again then succeeded with the lock file from the first update still there.
- **Passed, two copies running** — After one copy updated, the other refused with **MuxRoost was replaced while running. Quit and reopen it.** The installed 9.0.1 and the 9.0.0 backup were not touched. Two overlapping installs were not tried in the app.
- **Passed, failed restore** — A package whose installer removed the app and blocked the restore. The message named the backup, **Try again** was absent, **Check now** was disabled and a stand-in `notify-send` received the message.
- **Passed, earlier build, refusal against the published release** — A build lowered to 0.5.0 downloaded the real 0.5.1 and showed **The new version cannot run on this computer**. The installed files were unchanged and the window opened by the trial run closed. Not repeated on the final code.
- **Passed, earlier build, named tmux socket** — The warning said **Your tabs will not be restored**, no tab returned, the job kept its process and there were no defunct children. Not repeated on the final code. The wording for a mix of saved and unsaved tabs is covered by tests only.
- **Not yet done on Linux** — A real tray panel (the indicator came from a stand-in watcher), a real notification service, a window manager, Wayland, focus after reopening, and **What's new** opening a browser.
- **Passed, macOS CI** — On Intel, the merged code: 296 Rust tests (3 ignored), the universal build, and the installer's clean install, reinstall and signature checks. On Apple silicon the same checks passed (294 tests) before the backup was renamed and #15 was merged in.
- **Passed, macOS update by hand** — On an Apple silicon Mac mini, a local 9.0.0 build updated to 9.0.1 and reopened, and macOS did not block it. No terminal tab was open.
- **Open: several copies listed on macOS** — After that update three MuxRoost apps were listed, and which copies they were was never established. The backup in the data directory was one candidate, so it is now named `MuxRoost.backup` instead of `MuxRoost.app`. A test confirms that macOS does not treat it as an app. Confirm on a Mac that an update adds no second app.
- **Not yet done on macOS** — Tmux and tab survival, a duplicated menu bar icon, whether notification or Terminal permissions are requested again, quitting during an install, the restore steps, and Gatekeeper with a release downloaded in a browser.

## 0.5.1 release checks

0.5.1 has the same application code as 0.5.0 and corrects links in the documentation. The checks recorded for 0.5.0 below still apply. The Release workflow verifies both platform packages before publication.

## 0.5.0 release checks

0.5.0 contains PR 37, PR 38 and PR 39. Checked on 29 December 2026 on Apple silicon with macOS 26.5.2.

- **Passed by hand** — The maintainer used a build of `187b19f` over VNC. Pinyin committed the chosen characters to the shell and a held key repeated in Vim.
- **Passed, no window** — The app code ran against disposable SSH and tmux servers with synthetic clicks and typing: cut and restore the connection, reconnect, type, and create a session on one of two hosts.
- **Accepted behavior** — Switching terminals during a composition can continue the same word in the next terminal. Nothing is sent before it is confirmed.
- **Not tested** — fcitx and ibus on X11 and Wayland, accents typed on an Apple keyboard, and dragging the preview divider with a trackpad. Native desktop checks waived for 0.4.0 remain open.

## 0.4.1 release checks

0.4.1 contains PR 36 and PR 40. The regression test for PR 40 opens each terminal menu, types and pastes, and fails without the fix. On 29 December 2026 the app code also passed the disposable SSH and tmux run used for 0.4.0, with synthetic clicks and typing and no window. Native desktop checks waived for 0.4.0 remain open.

## 0.4.0 stable release scope

On 28 December 2026 the maintainer waived three steps for this release. These checks remain unverified and do not block stable. This decision takes precedence over the earlier checklists below.

- Skip the remaining physical desktop tests for multi-monitor recovery, Wayland and fullscreen video.
- Skip physical network interruption and sleep/wake on Linux and macOS. Simulated SSH recovery and input replay checks remain in scope.
- Skip fresh-machine installation on Ubuntu and macOS because no fresh machines are available. This includes the Finder and Gatekeeper first-launch checks.

The maintainer chose ad hoc macOS signing for this stable release on 28 December 2026. Keep the Gatekeeper warning in the installation guide. Developer ID signing and notarization are deferred.

### Desktop verification on 2 January 2027

- On Apple silicon, the verification script passed 329 Rust tests, hook and tmux checks, formatting, Clippy and the release build. The separate font test also passed.
- On Debian ARM64 in a disposable container, both debug and release builds linked successfully. The standard suite passed 340 tests. Both private-pipe OpenSSH tests and the external terminal handoff test passed separately. X11 focus, typing and pinning passed under Xvfb.
- A native AT-SPI probe on the isolated X11 display verified search and duplicate session labels, session selection, pinning, Settings and numeric divider resizing. Screen reader speech, Wayland and macOS VoiceOver remain unverified.

### Regression results on 28 December 2026

The following acceptance runs used local builds based on `b8bc5ae` with the changes prepared for 0.4.0. Those builds still displayed preview.3. The [Release workflow](https://github.com/nathapp-io/muxroost/actions/workflows/release.yml) verifies the stable tag and both platform packages before publication.

- **OpenCode compatibility passed.** Live `opencode-go/deepseek-v4.1-flash` turns with OpenCode 1.18.35 on Linux and OpenCode 2.0.27 on macOS updated the intended tmux pane. Linux also passed with copies of the existing RTK and Superpowers plugins configured in a temporary profile. OpenCode 2 now subscribes to its async event stream. Standalone command mode returned to idle before exit. Interactive permission approval produced waiting → working → idle and cancellation returned to idle. Use `--standalone` on 2.x.
- **Linux** passed the 165 enabled Rust tests, four separately enabled tests, hook fixtures, tmux, X11 focus and external handoff, formatting, Clippy, locked build and mock release tests. Ubuntu reported a SIGSYS crash in a disposable SSH worker despite the SSH assertions passing. An independent Python desktop accessibility probe crashed in AT-SPI. Avoid repeating these probes on the live desktop pending investigation.
- **macOS** passed all 162 enabled Rust tests and the separate font test, hook fixtures, tmux, formatting, Clippy and the locked build. The simulated Codex hook fixture intermittently missed a marker in earlier runs. The final suite passed, but the intermittent cause remains unconfirmed. Two Linux-only SSH fixtures stayed ignored.
- **Packaging** passed checksum, temporary installation, reinstall and 30-job survival after ten seconds on both platforms. First inventory queries took 0.20 seconds on Linux and 1.08 seconds on macOS. These timings exclude rendering. The Mac package passed ad hoc signature verification.
- **GNOME notification click passed** — On Ubuntu GNOME 46, a temporary MuxRoost instance sent one OpenCode waiting alert for two closely spaced test events. The native notification helper was wrapped to log D-Bus signals and request a 90-second expiry. GNOME returned the default action at 21:10:23 MYT and the app attached to `MR-Linux-Test`. Earlier alerts went unseen. Default banner visibility remains unconfirmed.
- **macOS notification click passed** — After the maintainer enabled notifications, the packaged app sent a native alert for a simulated OpenCode waiting event. The click opened the intended session. At 21:13:02 MYT, tmux confirmed a client attached to `MR-Mac-Test` while the baseline session remained unattached.

### Reliability and Intel checks on 29 December 2026

These cover the changes merged after the 28 December runs, in PR 31, PR 32, PR 33 and PR 34. Apple silicon, macOS 26.5.2.

- **Passed, real app window on a locked screen** — A private OpenSSH server on the same Mac was stopped and restarted. Sessions became stale in 3.0 seconds, the alert stayed visible, monitoring recovered without input and both jobs kept their PIDs. A star and a mute placed in the settings file loaded at launch and were saved again.
- **Passed, no window** — The app code ran with synthetic clicks and typing against real SSH and tmux. Reconnect attached to the same session, accepted typing at once and sent none of the input from the outage. **+ Session** created a session only on the selected host. A stale session kept its alert in the tray menu text.
- **Passed, Intel code through Rosetta** — 191 enabled Rust tests, and the packaged executable monitored 30 disposable sessions. Both architectures have valid ad hoc signatures and a minimum of macOS 11.
- **Passed, Intel hardware** — A GitHub runner with a Core i7-8700B and macOS 15.8.3 passed 193 enabled Rust tests, the hook, plugin and tmux checks, and the package test. The packaged executable listed 30 panes in 1.32 seconds and all jobs survived. CPU averaged 3.5% of one core over 20 seconds on that virtual machine, above the 2% idle target. Physical Intel desktops have no idle measurement.
- **Not tested** — macOS 11, native keyboard focus after Reconnect, the appearance of the menu bar menu and a real network interruption.
- **Terminal start on macOS** — `openpty` was refused with ENXIO in 21 of about 217,000 attempts while eight separate processes opened terminals, and never for one process alone. One retry succeeded every time. The lock added in PR 33 could not cover other processes such as tmux, so a short retry replaces it. `tests/agent-events.mjs` still fails occasionally on a busy Mac.

### macOS acceptance on 28 December 2026

Apple silicon, macOS 26.5.2, tmux 3.7c, Cargo 1.101.0. Built an unpublished copy of `b8bc5ae` with the local Claude progress and Codex hook changes. Archive SHA-256 `20159c2cbbc3e075992067571f8c3d7fd39ba9ba8f728f54100cd7a540656c29`. Installed app executable SHA-256 `5e33f8758b302a4e3b01097e40e4a49ccbf648af68757fa0e7ce0c8073180973`.

- **Passed** — All 162 enabled Rust tests, the separate font test, Python and JavaScript hooks, disposable tmux, formatting, Clippy and the locked release build. Two private Linux SSH fixture tests remained ignored. The macOS build warned about the deprecated notification presentation option.
- **Passed** — Archive checksum, ad hoc signature, temporary-home installation and reinstall. The ten-second smoke test reported the first 30-pane inventory query in 3.70 seconds and all 30 jobs survived termination. This measures query completion only.
- **Passed** — The packaged app's External button opened Terminal.app through macOS Automation. A separate debug build supplied button coordinates for a synthetic click. The same Terminal client remained attached to the disposable local session and the job retained its PID after a normal app quit. The first click attempt did not reach the button. The successful test used the unmodified packaged app launched with `open`.
- **Passed** — Codex 0.180.0 with GPT-6 Luna and reviewed hooks in a temporary profile. Two `--no-daemon` clients updated their own panes. The second emitted working → waiting → working → idle for an approved file write. Exit cleared only its own marker. A separate shared-daemon turn and exit left the original pane's sentinel untouched.
- **Partial** — Claude Code 2.1.358 with Haiku 5.5 returned the expected response and emitted idle → working → idle. Native agent notification clicks and suppression remain open.
- **Initial failure, resolved above** — OpenCode 2.0.27 returned the expected response but emitted no pane marker. Its loader required a default definition with an ID and a setup or effect function.

### Linux acceptance on 28 December 2026

Ubuntu 24.04.5 x86_64, tmux 3.4, Xvfb with Openbox, xterm 390 and notify-send 0.8.3. Local release build of `b8bc5ae` with the release scope edits above. Executable SHA-256 `3d39eac5f0141dff20ef181f9bc153501ecd90e89a2a7d2911817bf25478ac0f`. This package was not published.

- All 165 enabled Rust tests passed. The four ignored tests passed separately with fonts, private OpenSSH pipes and xterm. Hook, agent event, tmux, formatting, Clippy, release build, mock publishing and X11 focus checks passed. SSH recovery and input discard used simulated interruptions.
- The package passed checksum, executable comparison, temporary installation and reinstall. The installed app queried 30 panes in 0.20 seconds. All 30 jobs survived termination after the ten-second smoke test.
- In the packaged GUI, two local split terminals resized to 69 columns each. Typed and pasted markers reached only their focused panes. Copy screen returned the selected pane's text. One new local session appeared in 2.59 seconds on the virtual display. This sample excludes LAN and video load.
- External opened xterm. After Quit, the embedded clients detached, xterm still accepted input and all three job PIDs were unchanged. An earlier forced X server shutdown with the app open triggered a winit connection panic. Normal Quit passed.
- The packaged status helper injected a Codex waiting event in quiet mode and a Claude Code error after quiet mode was disabled. Only the error reached the private D-Bus notification service. The message excluded terminal content. Simulating Open followed by notification closure attached the correct session. Real provider turns, normal hook profiles and desktop notification clicks remain open.

### Live Linux agent acceptance on 28 December 2026

**Interactive Codex routing regression reproduced and fixed locally on Linux.** Tested on Ubuntu 24.04.5, tmux 3.4 and the local release build after the Claude progress-row change. Used temporary adapters, existing sign-ins and real provider turns. All three CLIs returned the requested marker and emitted idle → working → idle in single-turn command mode.

- Codex 0.180.0 with GPT-6 Luna passed in `codex exec` after normal hook review in a temporary profile containing the existing startup hooks. Interactive Codex displayed a file-write approval prompt and MuxRoost correctly alerted via screen detection. The hook marker was absent. To reproduce, start the shared Codex daemon from one tmux pane and run another interactive session in a second pane with the same Codex home. Submit a short prompt in each. Logging only the hook state and tmux target showed both sessions writing to the first pane. Both session-end events also targeted that pane. A stale daemon can target a previous socket. The original helper failed this check.

After the fix, two live `codex --no-daemon` clients updated independent markers. A second shared-daemon turn left the first pane’s marker unchanged. A separate direct client emitted waiting → working → idle during an approved disposable write and cleared only its own marker on exit. The helper now skips writes and clears when it cannot match the nearest Codex process to the pane terminal. Shared-daemon sessions rely on screen detection. The macOS run above confirmed the same routing behavior.
- Claude Code 2.1.358 with Haiku 5.5 requested approval for a disposable file. OpenCode 1.18.35 with `opencode-go/deepseek-v4.1-flash` requested permission to read it. Both emitted working → waiting → working → idle and completed after one-time approval. A separate Claude startup hook reported missing `mgrep`. The normal OpenCode configuration stalled during startup. The successful run used a temporary configuration retaining RTK and excluding other global plugins.
- On Xvfb, the app sent input alerts for all three agents through notify-send to a private D-Bus service. Messages identified the agent, session and display name without exposing prompt or file contents. Simulated Open actions attached the expected sessions. See the latest regression results above for subsequent native checks.

## 0.4.0-preview.3 release checks

Both preview 2 builds passed, but GitHub rejected the second platform upload after the release became immutable. Preview 3 requires both builds to pass and both archive checksums to match before publishing all four files together. Verify both downloads against their published checksums. Carry forward the manual checks in [#10](https://github.com/nathapp-io/muxroost/issues/10) and [#11](https://github.com/nathapp-io/muxroost/issues/11).

## 0.4.0-preview.2 release checks

Verification updated on 27 December 2026. The Desktop workflow for 73c7315 passed on Ubuntu and macOS. The secret scan for 73c7315 passed. The release workflow rebuilds and checks each platform from the version tag.

| Check | Evidence | Remaining work |
|---|---|---|
| Settings and privacy | Regression tests covered blocked profile edits, restored settings, invalid launch files and exclusion of temporary profile data, preview text and event history from saved preferences. | Check the packaged app with a clean profile and an existing profile. |
| Application and SSH | On Linux x86_64 at `73c7315`, 164 Rust tests passed in the regular suite. Both private OpenSSH tests, the font test and xterm handoff under Xvfb passed separately. Live tmux inventory and agent event checks passed. | Check physical X11, Wayland and macOS desktops, real SSH interruptions and agent turns in [#11](https://github.com/nathapp-io/muxroost/issues/11). |
| Distribution | CI verified the installed Linux package with 30 disposable panes and checked the installed macOS bundle and ad hoc signature. The release script passed against a mock publisher. | Check downloads on fresh machines, including Gatekeeper behavior, and verify the release tag and checksums in [#10](https://github.com/nathapp-io/muxroost/issues/10). |
| Performance | The 26 December Linux X11 build passed the 30-pane inventory, idle CPU (0.293% of one core) and job survival (30/30) checks. Median time for 100 headless frames over seven release runs was 6.44 ms for Mini with 30 simulated sessions and 12.54 ms for a 140 × 42 terminal. | Measure native idle CPU and preview latency on the release build. Complete a 24-hour soak to assess memory growth and job survival. |

### Native Linux idle check

On 26 December 2026, the Linux x86_64 candidate (SHA256 `550bde5ae9cbdce74fa8abba76070efc7916d505ca4c3b733365363ba7b96962`) ran on X11 with tmux 3.4. The installed binary had the same digest. The first inventory query completed in 0.60 seconds. During the 300-second measurement, main-process CPU averaged 0.293% of one logical core against a target below 2%. RSS started at 175.14 MiB and ended at 174.39 MiB. The run recorded 101 inventory queries including warmup. All 30 jobs survived app termination.

The separate 24-hour run was cancelled on request at 23:24 MYT on 26 December after about two minutes. Run `native-20261226-231747-iqieX2` provides no full-day stability verdict.

### Earlier performance evidence

PR 19 recorded three five-minute runs on Ubuntu 24.04 with Xvfb and software rendering. Main-process CPU fell from 6.403% to 3.693% to 1.273% of one core. All 30 tmux jobs survived each run. The last run recorded 101 inventory queries and RSS rose by 444 KiB. It met the idle CPU target in CI.

Four local monitoring logs from 25 December ended when their monitored process exited. The longest covered 3 hours 18 minutes. None recorded a complete 24-hour session or a candidate binary checksum. Keep the physical desktop and full-day checks open.

### Candidate smoke test

1. Verify the archive checksum, install the candidate and confirm the version in Settings. Check saved profiles and test a launch-file override followed by a normal launch.
2. Collapse a host in Mini and trigger a waiting session on it. Verify that the alert stays above the host list, shortcuts skip hidden rows and the disconnected host heading remains visible. Use disposable local and SSH sessions. Search in Mini, expanded and split views. Check clipboard input, Unicode, mouse scrolling and links. Rename a session and verify attached clients, protection and tab identity.
3. Exercise Codex, Claude Code, nax and OpenCode. Check permission prompts, completion and muted sessions. Confirm history opens the original session and clears on restart. Verify desktop clicks in both views. Check friendly host labels and agent badges on a Linux desktop that supports notification icons.
4. Follow the P0–P5 checks below, including physical display recovery, SSH interruption, job survival and the controlled soak. Record platform, build, pass or failure and remaining risks without terminal output or private host names.

## Implementation verification

On 27 December 2026, review of the merged work for #2–#9 confirmed successful Desktop runs for X11 focus and recovery, SSH recovery, tmux inventory and creation, terminal handoff and agent events. Record release-build reruns and the remaining P0–P4 checks below in [#11](https://github.com/nathapp-io/muxroost/issues/11).

## P0 desktop acceptance

Headless tests cover global shortcuts without focus requests, display shrink after minimize, and tray recovery during a confirmation. The isolated X11 check uses Openbox and a second client for typing, fullscreen, pinning and minimize/restore. These checks leave physical playback and compositor behavior open.

- [#2](https://github.com/nathapp-io/muxroost/issues/2) — On X11, Wayland and macOS Spaces, type in Chrome across several polls and toggle Mini and Pin. Verify the text and active window. Check playback, video controls, fullscreen and picture-in-picture. Record whether Mini stays visible and whether the tray fallback works.
- [#3](https://github.com/nathapp-io/muxroost/issues/3) — Drag the Mini count to a secondary monitor. Minimize, unplug the display and restore from the tray or Dock. Try Recover window, expand and relaunch. Check mixed scaling, equal-size monitors and a monitor left of the primary. Confirm the title bar is reachable and attached sessions survive.

## P1 SSH acceptance

Run `sh tests/ssh-probe.sh` on Linux with the OpenSSH client and server installed. It uses disposable keys and one-shot sshd processes over pipes. Checks cover unknown and changed keys, denied login, concurrent healthy and offline hosts, and recovery against a fixed inventory after 1 MiB of diagnostics. Mock probes check the 64 KiB output boundary and authentication errors after long diagnostics. Rust tests cover quoted aliases, retry delays, paused connections and simulated suspend.

For [#4](https://github.com/nathapp-io/muxroost/issues/4), verify two real SSH destinations on Linux and macOS. Interrupt one route, then suspend and restore the desktop. Record retry timing, unaffected host behavior, any prompts and tmux job survival. Confirm a manually disconnected host remains disconnected and no input is replayed.

## P2 inventory and creation acceptance

The disposable tmux test in `scripts/verify.sh` covers identical session names on two sockets, linked and unlinked panes, a 30-pane inventory, stale server IDs and creation while a control-mode client is attached. Local fixtures bound previews to 100 lines and 64 KiB and simulate a committed session with a missing acknowledgement. Confirm the same cases across two real SSH hosts with server restart and connection loss in [#11](https://github.com/nathapp-io/muxroost/issues/11) for the work from #5 and #6.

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

Headless tests cover Mini position requests, adaptive and saved list heights, expanded size recovery, tab cycling and the new-session shortcut. Compact terminal tests cover session switching across hosts, offline sessions and input queued during a switch. Verify placement and tab close control sizing on a physical desktop.

Codex, Claude Code, nax and OpenCode status detection now runs on the tmux host during polling. Simulated inventories cover foreground wrappers, visible prompts, fallback, event precedence and batch completion. Real turns over SSH and macOS process matching still need verification.

Headless tests cover Mini elapsed time, reuse of open terminals and rejection of outdated notification targets with the tray disabled. Verify actual notification clicks on Linux and the bundled macOS app.

Preview candidate 0.4.0-preview.1 includes a tray and menu bar, agent event sources, opt-in global shortcuts, saved group actions, configurable shortcut letters and notification preferences. Desktop integration runs in a child process with a private pipe. Closing the main app still quits. No desktop helper is installed on remote hosts.

Check registration, conflicts, minimize and restore on X11, portal consent on Wayland and Control+Option shortcuts on macOS. Test a live turn in each agent, including permission prompts, errors and muted sessions. Confirm group disconnect preserves tmux jobs.

## 0.3.0 redesign and terminal workspace

**Phases 1–5 shipped in [0.3.0-preview.1](https://github.com/nathapp-io/muxroost/releases/tag/v0.3.0-preview.1). Linux and macOS CI passed 52 tests each. Physical acceptance remains open.** Use the [interactive mockup](mockups/muxroost.html) for visual hierarchy and interactions. Follow the [implementation plan for phases 1–5](docs/superpowers/plans/2026-12-23-muxroost-redesign.md) in order. The mockup simulates hosts and restarts. Native behavior takes precedence over demo data.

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
