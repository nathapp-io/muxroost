# MuxRoost 0.4.0-preview.2 code review

Reviewed the working tree on 26 December 2026. The review covered the Rust desktop client, vendored terminal parser, shell inventory, native bridges and optional agent integrations. Git metadata was unavailable. Findings marked **measured** came from isolated Linux checks. Other findings follow from the source and include the conditions needed for impact.

## Remediation and verification

All ten findings below describe the original code. The changes in the working tree address them as follows. Source links point to the revised implementations.

| Finding | Change | Verification |
|---|---|---|
| 1 | [One nonblocking PTY worker](../src/terminal/pty.rs#L60) handles input, output and child cleanup without waiting for a frame. | Eight exited tabs left open returned to the baseline of 2 threads and 4 file descriptors. A separate test closes a blocked writer. |
| 2 | Insertions and downward scrolls rotate fixed-size slices within the affected region. | Oversized counts match a full-grid edit, including wide text. |
| 3 | Background SSH passes `-x`. Interactive SSH retains user settings. | OpenSSH reported `forwardx11 no` with forwarding enabled in the fixture. |
| 4 | [Guarded commands](../src/remote.rs#L458) check identity on the connection performing attach or path lookup. | Command arguments, shell quoting and stale directory lookup passed. Live tmux attachment still needs a socket-enabled environment. |
| 5 | A deque recycles link annotations one row at a time. | On the original benchmark the linked median fell from 183.15 ms to 4.00 ms, with 2.52 ms for plain text. |
| 6 | The embedded parser retains zero historical rows. Wheel and Find still use tmux snapshots. | Scrollback, selection and search tests passed. |
| 7 | [Local process groups](../src/remote.rs#L380) terminate on cancellation. | A delayed pipeline could not write its marker after cancellation. |
| 8 | Each inventory batches wrapper detection and reuses linked pane results. Four background polls can run simultaneously. | The fixture recorded one process scan and one capture for the linked pane. A manual refresh bypassed a saturated poll queue. |
| 9 | Views share [grouped sessions](../src/sessions.rs#L82) and counts. The desktop bridge checks its inputs before formatting the tray. | Cache reuse and invalidation, Mini and dashboard tests passed. |
| 10 | OpenCode tracks aggregate counts incrementally and coalesces pending writes on overflow. | A burst of 201 updates needed at most nine writes and ended in the expected waiting state. |

**Codex links.** The [terminal click handler](../src/terminal/links.rs) now shows a review on ordinary clicks. Tests cover plain and modified clicks, OSC 8 destinations, wrapped addresses, source references and restrictions on opening local paths from SSH tabs.

The updated Linux run passed 163 Rust tests with four ignored. Both private OpenSSH tests passed separately, as did Python hook tests, Node adapter tests, formatting, strict Clippy and the release build. The sandbox denied creation of a private tmux socket. Live Codex through tmux, desktop opener handoff, GUI soak and macOS behavior remain unverified.

## Original high-priority findings

### 1. Exited tabs retain processes, threads and descriptors — high, measured

In [Tab::spawn](../src/terminal.rs#L356), EOF sets a flag and requests a repaint. The writer blocks waiting for the next message before checking the flag. The tab owns the sender, PTY master and child. [Tab::live](../src/terminal.rs#L415) reaps a finished child when called, but leaves the writer and master alive. The [tab strip](../src/dashboard.rs#L1178) checks liveness while rendered. The [Mini list](../src/mini.rs#L806) can stay open without checking hidden tabs.

I used a temporary Rust test with eight short-lived /bin/true clients, a shared egui context and no user input. After 500 ms all eight children were zombies. Linux process counts were as follows.

| Stage | Threads | Open descriptors |
|---|---:|---:|
| Baseline | 2 | 4 |
| Child exits, tabs hidden | 10 | 20 |
| After checking every tab with live() | 10 | 20 |
| After dropping tabs | 2 | 4 |

The growth is per retained disconnected tab. Closing the tabs recovered the measured resources. I found no evidence here of a permanent heap leak after close.

**Fix** — Separate the live PTY resources from the last displayed screen. Have a supervisor reap the child and close the input channel and master when the client exits, independent of rendering. Handle blocked writes and reader failure as well as idle writers. Move synchronous kill and wait out of [Tab::drop](../src/terminal.rs#L325) on the UI thread. The locked portable-pty version can spend about 200 ms in its Unix termination grace period per resistant child.

**Regression check** — Leave Mini on its list, exit a batch of clients and keep their disconnected placeholders. Verify no zombies and a return to baseline worker and descriptor counts without selecting or closing tabs.

### 2. Terminal updates can consume excessive CPU and retain oversized rows — high, source review

[The decoder](../vendor/vt100/src/screen.rs#L1609) passes terminal counts into [grid operations](../vendor/vt100/src/grid.rs#L486). Character insertion repeatedly inserts into a vector at the same position and truncates only after the loop. Each insert shifts the growing suffix. [Row::truncate](../vendor/vt100/src/row.rs#L78) preserves vector capacity. Line insertion and downward scrolling also run the requested number of iterations even after the visible region has been replaced.

The app caps the display at 300 × 150, but these operations can far exceed that work. [The reader](../src/terminal.rs#L288) holds the same mutex needed by the renderer during parsing. A high-cost update can stall a frame and leave excess allocation in a row. This depends on the sequences reaching the PTY. I did not establish end-to-end delivery through tmux or test a hostile server.

**Fix** — Clamp counts to the remaining columns or affected scroll region before allocation. Shift once within fixed-size storage, clear the affected cells and preserve wide-character handling. Test equivalence with a full-region operation and assert stable row capacity.

### 3. Background SSH can inherit X11 forwarding — medium, configuration verified

[Host::execute_raw](../src/remote.rs#L654) disables agent and port forwarding but leaves X11 policy to the SSH configuration. With a temporary host entry enabling X11 and agent forwarding, local ssh -G evaluation of the polling arguments returned forwardx11 yes, forwardx11trusted yes and forwardagent no. No network connection was made. On a desktop with X11 available, an unattended poll can therefore request display access. The impact depends on user configuration and server support. See [OpenSSH forwarding settings](https://man.openbsd.org/ssh_config#ForwardX11).

**Fix** — Add -x to noninteractive SSH invocations. Test the effective configuration with forwarding enabled in a fixture. Document separately whether [interactive attachments](../src/terminal.rs#L142) should inherit user forwarding settings.

### 4. Attach and directory lookup can cross a server restart — medium, source review

[Host::guard](../src/remote.rs#L458) checks PID, start time and session ID through one tmux client. [Attach](../src/remote.rs#L636) and [local directory lookup](../src/remote.rs#L552) use another client. A replacement server at the same socket can reuse the numeric session ID between calls. The embedded capability probe adds another step. A user may type into the wrong session or review a relative path resolved against the wrong directory.

**Fix** — Resolve capabilities first and perform the check and action through the same server connection. Verify interactive attachment on supported tmux versions. Fail closed if the identity cannot be confirmed. Test with two disposable servers reusing a numeric ID. [Window creation](../src/remote.rs#L496) already demonstrates the same-connection approach for a noninteractive action.

## Performance and resource limits

### 5. Hyperlink scrolling rebuilds the full cell map — medium, measured

[Links::scroll](../src/terminal/osc.rs#L70) rehashes every linked cell on each scroll. A release-mode harness imported the current parser and fed 1,000 rows of 120 ASCII characters plus CRLF into a fresh 50 × 160 grid. For the linked case it enabled one OSC 8 link before timing the identical byte stream. Five alternating runs gave median times of **4.28 ms plain and 183.15 ms linked**, about **43×**. This measures parsing only. It does not predict typical UI frame rates. Hidden tabs also process the stream.

**Fix** — Keep links by row in a ring buffer and recycle the outgoing row. Preserve partial-region invalidation and tests for wide cells. Benchmark both sparse and dense links.

### 6. Two separate history stores increase memory per tab — medium, source review

[Parser::new](../src/terminal/osc.rs#L24) enables 1,000 rows of vt100 scrollback. [Wheel history](../src/terminal/scrollback.rs#L75) fetches a separate tmux snapshot. I found no application call that moves the vt100 scrollback offset. A cell measured 36 bytes in this build. With full primary-screen history at 300 columns, the cells alone occupy about **10.3 MiB per tab**. This is bounded and grows as rows scroll. Alternate-screen traffic may never fill it.

**Fix** — Set vt100 history to zero if tmux remains the only history provider. Check live rendering, selection, Find and wheel navigation on both screen modes and compare resident memory after sustained primary-screen output.

### 7. Local command cancellation can leave descendants running — medium, source review

[Local execution](../src/remote.rs#L654) launches a shell with kill_on_drop. [Inventory](../src/detect.sh#L50) uses another shell and pipelines, and preview cancellation [aborts the task](../src/main.rs#L210). Terminating the direct child does not guarantee that a stalled descendant exits. Repeated retries can accumulate helpers when a local wrapper hangs.

**Fix** — Give short-lived local probes their own process group, clean up that group on cancellation and reap the direct child. Keep persistent tmux servers and external terminals outside this cleanup policy. Test timeout and cancellation with a disposable delayed helper and verify existing jobs survive.

### 8. Inventory cost grows with pane count and concurrent hosts — medium, source review

[detect.sh](../src/detect.sh#L31) runs detection serially per eligible pane. Wrapper detection adds ps, awk and head. Recognized agents add a capture and classifier. Linked panes may repeat work. [App::sync](../src/main.rs#L989) dispatches every due host together. Slow inventories share an eight-second limit per request, so large hosts can repeatedly time out. The 64 KiB client output limit applies after the shell has collected the inventory.

**Fix** — Deduplicate work by pane ID per inventory while preserving session rows. Batch process inspection where practical. Stagger host schedules and reserve capacity for user actions. Measure command counts and poll duration with idle, agent-heavy and linked panes.

### 9. UI redraws repeatedly clone and sort unchanged inventories — medium, source review

[sessions::rows](../src/sessions.rs#L82) clones panes and their strings and sorts the groups. [Tray construction](../src/desktop.rs#L32) runs before comparison with the previous snapshot on each update. [Dashboard counts](../src/dashboard.rs#L256) and [Mini](../src/mini.rs#L806) repeat grouping. With the tray enabled, terminal repaints pay this cost even when inventory is unchanged.

**Fix** — Cache grouped rows and counts per host. Invalidate on inventory, connection state, favorites, mutes and display changes. Filter borrowed rows and build the tray menu only when its inputs change. Count rebuilds during a burst of terminal-only repaints.

### 10. Optional OpenCode adapter can queue stale status writes — medium, source review

[The plugin](../integrations/v1/muxroost.mjs#L83) appends every distinct aggregate state to a promise chain. Concurrent events arriving faster than the Python helper completes retain pending work and delay current status. Equal consecutive states are deduplicated, but alternating states are not. Every update also copies and scans all sessions.

**Fix** — Bound queued work and define which transitions must be preserved before coalescing intermediate states. Preserve outstanding permission requests and terminal outcomes. Extend the existing concurrent-event test with a delayed helper, a burst and assertions on backlog and final state.

## Original review verification and limits

- The original Linux Rust suite passed 156 tests with four ignored. Both ignored OpenSSH cases passed separately using the private pipe fixture. Clippy completed without warnings. The Python hook tests and Node OpenCode test passed.
- The external terminal fixture stopped at tmux socket creation with “Operation not permitted”. The disposable local-server test returns early without its fixture variables. The installed-font test, full GUI soak and macOS runtime were not verified.
- The parser benchmark and lifecycle probe used temporary harnesses. No production source or test files were changed. The review did not include a dependency advisory scan or a full heap profile.
- Existing controls worth keeping include strict destination and path validation, bounded command output, concurrent stderr draining, one retained preview sample, session identity checks on mutations and a bounded terminal input channel.
