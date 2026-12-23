# MuxRoost 0.3.0 Redesign Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver the approved desktop redesign through phase 5 while keeping local and remote jobs running across client detach and app exit.

**Architecture:** Keep the existing eframe application, Tokio host workers, capture tokens and PTY clients. Share one session model between the dashboard and Mini, track terminal focus by identity and authorize destructive operations separately from client cleanup. Each phase builds on the previous working application.

**Tech Stack:** Rust 2021, eframe/egui 0.31, Tokio 1, portable-pty 0.9, vt100 0.15, serde 1, TOML 0.8, OpenSSH and tmux.

**Spec:** [Master plan, 0.3.0](../../../MASTER_PLAN.md#030-redesign-and-terminal-workspace) and [approved interactive mockup](../../../mockups/muxroost.html). Open the HTML locally. Use its dashboard, tab, split, actions, settings and Mini states as visual references. Replace demo data with real inventory. Phase 6 and publishing are separate.

## Global Constraints

- Keep Rust/egui, system OpenSSH and tmux on Linux and macOS.
- Closing a tab, disconnecting a host or quitting only detaches owned clients. Never send exit, Ctrl+C or kill-session during cleanup.
- Require confirmation for every kill. Protection blocks killing through MuxRoost only.
- Restore open tabs by default. Automatic SSH reconnection and automatic protection of new sessions default to off.
- Quiet mode defaults to on. Suppress desktop notifications while retaining visible attention badges.
- Persist no terminal content, typed input or secrets. Save host profiles only by explicit choice.
- Keep startup inactive, strict host-key checks, bounded background work, separate interactive PTYs and stale-reply rejection. Never replay terminal input or infer successful completion from output.
- Use only disposable hosts and named sockets for lifecycle tests. Normal tmux persistence is assumed. Document the limits of server shutdown and `destroy-unattached`.

## Review Focus

- Changing split focus in a frame containing paste must send no bytes to either client (6).
- Identical IDs on separate sockets and linked panes must keep the correct session and unique pane totals (3).
- A restarted server reusing a session ID must invalidate confirmation and restoration (7, 9).
- A lost creation reply must leave an uncertain new session safe from accidental killing (8).
- A disappearing display and a long list must leave Mini controls reachable (10).

---

## Execution record

Phases 1–5 have source changes and a static review for each task. Checkboxes distinguish implemented work from pending verification. Commits refer to the isolated review copy. Rust compilation, passing Rust tests, disposable tmux and SSH runs, and native desktop checks remain outstanding. The Python hook tests and JavaScript syntax check passed.

## File map and execution

The slot and connection epoch are runtime-only. Treat a failed inventory as unknown and refuse destructive requests until the next authoritative inventory.

Run from the repo root with stable Rust, Cargo, tmux and the desktop prerequisites in [README](../../../README.md). Before task 1, run `cargo test --locked` and `cargo run --locked` to record baseline failures and capture the wide and compact layouts. Use a fresh test user or isolated app storage. Review each UI change against the mock at 1280×840, 980×700 and 400×600 logical points. Keep the native build number from Cargo until release preparation.

| File | Responsibility |
|---|---|
| `src/main.rs` | Register modules, own App state, schedule tasks and reconcile replies |
| `src/dashboard.rs` | Compose navigation, existing connect/settings forms, dashboard and preview |
| `src/theme.rs` (new) | Palette, icon painting and responsive metrics |
| `src/sessions.rs` (new) | Identity, grouping, filtering, activity samples and counts |
| `src/workspace.rs` (new) | Tab order, layout, focus and client selection |
| `src/terminal.rs` | PTY rendering, input, selection, paste review and client cleanup |
| `src/lifecycle.rs` (new) | Confirmation, protection and restoration decisions |
| `src/remote.rs` | Guarded tmux operations and disposable integration tests |
| `src/preferences.rs` | Backward-compatible preferences and saved tab metadata |
| `src/mini.rs` (new) | Compact layout and viewport transitions |
| `README.md` | Session behaviour, recovery and storage limits |

Use binary-crate modules registered by `mod` in `src/main.rs`. Give shared items crate visibility. Tests below are inline `#[cfg(test)]` tests with `use super::*` in the specified file. Each red run should fail on the named missing API or assertion, never a toolchain or dependency error. The green run also checks the full locked suite. Exercise the listed desktop check before committing.

### Task 1: Phase 1 · Theme and responsive shell

**Files:**
- Create: `src/theme.rs`
- Modify: `src/main.rs`, `src/dashboard.rs`
- Test: `src/theme.rs`

**Interfaces:**
- Consumes: `dashboard::style(ctx: &egui::Context)`, `App::render(&mut self, ctx: &egui::Context)`
- Produces: `theme::sidebar(width: f32) -> Option<f32>`, `theme::install(ctx: &egui::Context)`

- [x] **Step 1: Write the failing test in `src/theme.rs` and register the module in `src/main.rs`.**

```rust
#[test]
fn shell_breakpoints() {
    assert_eq!(sidebar(1101.), Some(222.));
    assert_eq!(sidebar(1100.), Some(195.));
    assert_eq!(sidebar(940.), None);
    assert_eq!(sidebar(400.), None);
}
```

- [ ] **Step 2: Run `cargo test --locked shell_breakpoints`.** Expect failure on the missing interface or the new assertion.

- [x] **Step 3: Implement the contract.** Move styling from `dashboard::style` to `theme::install` at startup. Set base #111418, sidebar #171b21, borders #2b3038, text #eff4fa, secondary #a1acbb, mint #66e3be and amber #ffc16d. Use 24/14/12 pt heading, body and caption, 36 pt buttons and 7 pt corners. Preserve the user’s monospace size.

- [x] **Step 4: Integrate it.** Use `sidebar` in `App::render` with the tested inclusive boundaries. Draw the terminal mark from `assets/muxroost.svg` and 17 pt line icons with egui Painter, with text labels or tooltips. Provide a dismissible host drawer at ≤940 pt.

- [ ] **Step 5: Run `cargo test --locked shell_breakpoints` again.** Expect one matching test passed.

- [ ] **Step 6: Verify behaviour.** Resize across both boundaries with Settings open. Check readable contrast, keyboard focus, and access to Add host, Pin and Minimize without activating another window.

- [ ] **Step 7: Run `cargo test --all-targets --locked`.** Expect zero failures.

- [x] **Step 8: Commit.**

```bash
git add src/theme.rs src/main.rs src/dashboard.rs
git commit -m "apply responsive MuxRoost theme"
```

### Task 2: Phase 1 · Navigation and preferences

**Files:**
- Modify: `src/dashboard.rs`, `src/main.rs`
- Test: `src/dashboard.rs`

**Interfaces:**
- Consumes: `theme::sidebar(width: f32) -> Option<f32>`, `App::home(&mut self, id: Option<usize>)`
- Produces: `dashboard::Scope { All, Attention, Pinned, Host(usize) }`, `Scope::includes(self, host: usize, pinned: bool, needs: bool) -> bool`

- [x] **Step 1: Write the failing test in `src/dashboard.rs`.**

```rust
#[test]
fn navigation_filters() {
    assert!(Scope::All.includes(1, false, false));
    assert!(Scope::Attention.includes(1, false, true));
    assert!(!Scope::Attention.includes(1, true, false));
    assert!(Scope::Pinned.includes(0, true, false));
    assert!(!Scope::Host(1).includes(0, true, true));
}
```

- [ ] **Step 2: Run `cargo test --locked navigation_filters`.** Expect failure on the missing interface or the new assertion.

- [x] **Step 3: Implement the contract.** Replace `focused_only` with a single `Scope` defaulting to All. Derive the host filter from Scope and migrate existing `active_host` uses. Route “All sessions”, “Needs attention”, “Pinned” and each host through `home`, clearing obsolete search and preview state on navigation.

- [x] **Step 4: Integrate it.** Apply the filter to the existing grouped cards until task 4. Use the same sidebar and drawer content, including counts, host status, Add host, Quiet mode, Settings and native Quit. Keep saved profiles, retry, disconnect, diagnostics, Mini and native minimize accessible. Quiet mode edits only `prefs.quiet`.

- [ ] **Step 5: Run `cargo test --locked navigation_filters` again.** Expect one matching test passed.

- [ ] **Step 6: Verify behaviour.** Toggle quiet with a waiting pane. The attention badge remains. Verify an empty host still offers connect and creation controls and opening settings leaves terminal clients alive.

- [ ] **Step 7: Run `cargo test --all-targets --locked`.** Expect zero failures.

- [x] **Step 8: Commit.**

```bash
git add src/dashboard.rs src/main.rs
git commit -m "unify desktop navigation and quiet controls"
```

### Task 3: Phase 2 · Session inventory and activity

**Files:**
- Create: `src/sessions.rs`
- Modify: `src/main.rs`, `src/dashboard.rs`
- Test: `src/sessions.rs`

**Interfaces:**
- Consumes: `remote::Pane::state(&self) -> &str`, `Server::receive(&mut self, rows: Vec<Pane>, quiet: bool)`
- Produces: `sessions::Key { host: usize, pid: u64, started: u64, session: u64 }`, `Key::of(host: usize, p: &Pane) -> Key`, `sessions::rows(host: usize, server: &Server, query: &str) -> Vec<Row>`, `sessions::unique_panes(rows: &[Row]) -> usize`

- [x] **Step 1: Write the failing test in `src/sessions.rs` and register the module in `src/main.rs`.**

```rust
#[test]
fn inventory_identity() {
    let mut s = Server::new(Host { alias: ":local".into(), socket: Some("one".into()), tmux_path: None });
    let p = Pane { server: 7, started: 8, session: 1, window: 3, pane: 4, activity: 10, attached: false, title: "API".into(), command: "bash".into(), event: "waiting:a".into() };
    s.receive(vec![p.clone(), Pane { session: 2, ..p.clone() }], true);
    let r = rows(0, &s, "api");
    assert_eq!((r.len(), unique_panes(&r)), (2, 1));
    assert_ne!(Key::of(0, &p), Key::of(1, &p));
    assert!(r[0].needs);
    s.muted.insert(1);
    assert!(!rows(0, &s, "bash")[0].needs);
    assert!(rows(0, &s, "absent").is_empty());
}
```

- [ ] **Step 2: Run `cargo test --locked inventory_identity`.** Expect failure on the missing interface or the new assertion.

- [x] **Step 3: Implement the contract.** Derive Copy, Eq, Hash, Debug and PartialEq for Key. Host is the stable server slot for a validated profile. In `App::add`, preserve the existing path-change refusal with live tabs. When replacing a slot’s tmux path, invalidate its cached Keys, pending confirmations and captures before reuse. Retain safety locks until authoritative inventory can reconcile identities. Never reuse pending actions across replacement. Rebind persisted records only on complete Host equality. Group by Key into `Row { key: Key, panes: Vec<Pane>, pinned: bool, needs: bool, state: String }`. Count unique (host, pid, started, pane) across linked windows. Sort pinned first then host and session ID.

- [x] **Step 4: Integrate it.** Search case-insensitively across host label, title, command, agent, status and pane ID, retaining all panes in matching groups. Use error > waiting > working > done > idle > unknown, with needs limited to unmuted error/waiting. On each successful receive keep 32 change bits per Key from window activity comparisons. Start with an empty history, drop vanished keys and clear on reset. Use the rows for sidebar counts.

- [ ] **Step 5: Run `cargo test --locked inventory_identity` again.** Expect one matching test passed.

- [ ] **Step 6: Verify behaviour.** Create two named sockets with identical numeric IDs. Each host filter must show only its own sessions. A quiet waiting session remains visible and activity alone never shows Done.

- [ ] **Step 7: Run `cargo test --all-targets --locked`.** Expect zero failures.

- [x] **Step 8: Commit.**

```bash
git add src/sessions.rs src/main.rs src/dashboard.rs
git commit -m "group sessions and bound activity history"
```

### Task 4: Phase 2 · Table and shared preview

**Files:**
- Modify: `src/dashboard.rs`, `src/main.rs`, `src/sessions.rs`
- Test: `src/dashboard.rs`

**Interfaces:**
- Consumes: `sessions::rows(host: usize, server: &Server, query: &str) -> Vec<Row>`, `App::watch(&mut self, id: usize, pane: Pane)`, `Scope::includes(self, host: usize, pinned: bool, needs: bool) -> bool`
- Produces: `dashboard::selection(current: Option<Key>, visible: &[Key]) -> Option<Key>`, `App::open_tab(&mut self, id: usize, pane: &Pane, ctx: &egui::Context)`

- [x] **Step 1: Write the failing test in `src/dashboard.rs`.**

```rust
#[test]
fn preview_selection() {
    let a = Key { host: 0, pid: 2, started: 3, session: 4 };
    let b = Key { host: 1, ..a };
    assert_eq!(selection(Some(b), &[a,b]), Some(b));
    assert_eq!(selection(Some(b), &[a]), Some(a));
    assert_eq!(selection(Some(a), &[]), None);
}
```

- [ ] **Step 2: Run `cargo test --locked preview_selection`.** Expect failure on the missing interface or the new assertion.

- [x] **Step 3: Implement the contract.** Replace the repeating cards with the mock’s session, host, command, status, activity, star and actions columns. Collapse command/activity at ≤720 pt and host at ≤510 pt. Keep status text, ellipsis and full-name hover. Bind / to search only on an idle dashboard. Provide Show all for zero matches. Preserve host controls, named creation and detached + Window.

- [x] **Step 4: Integrate it.** Use `selection` to retain or fall back to the first visible Key. Start one watch only on target change. Include a window/pane picker and cancel obsolete captures. Keep the two-second preview, pause, copy output, external, copy attach, pin and mute. Extract existing guarded tab open/reuse into `open_tab` for double-click and Open here. A single click only changes the preview.

- [ ] **Step 5: Run `cargo test --locked preview_selection` again.** Expect one matching test passed.

- [ ] **Step 6: Verify behaviour.** Change filter and pane while capture is pending. The late snapshot must never appear under the new title. Confirm a double-click opens only one tab and search does not send input.

- [ ] **Step 7: Run `cargo test --all-targets --locked`.** Expect zero failures.

- [x] **Step 8: Commit.**

```bash
git add src/dashboard.rs src/main.rs src/sessions.rs
git commit -m "replace session cards with table and shared preview"
```

### Task 5: Phase 3 · Stable terminal tabs

**Files:**
- Create: `src/workspace.rs`
- Modify: `src/main.rs`, `src/dashboard.rs`, `src/terminal.rs`
- Test: `src/workspace.rs`

**Interfaces:**
- Consumes: `Key::of(host: usize, p: &Pane) -> Key`, `App::open_tab(&mut self, id: usize, pane: &Pane, ctx: &egui::Context)`
- Produces: `workspace::Workspace::open(&mut self, key: Key)`, `Workspace::detach(&mut self, key: Key)`, `Workspace::dashboard(&mut self)`, `App::detach(&mut self, key: Key)`

- [x] **Step 1: Write the failing test in `src/workspace.rs` and register the module in `src/main.rs`.**

```rust
#[test]
fn tab_identity() {
    let a = Key { host: 0, pid: 2, started: 3, session: 4 };
    let b = Key { host: 1, ..a };
    let mut w = Workspace::default();
    for k in [a,b,b] { w.open(k); }
    assert_eq!(w.order, vec![a,b]);
    w.detach(a);
    assert_eq!(w.primary, Some(b));
    w.dashboard();
    assert_eq!(w.primary, None);
    assert_eq!(w.order, vec![b]);
}
```

- [ ] **Step 2: Run `cargo test --locked tab_identity`.** Expect failure on the missing interface or the new assertion.

- [x] **Step 3: Implement the contract.** Replace `App.selected` with default-empty `Workspace { order: Vec<Key>, primary: Option<Key> }` and index live clients by `HashMap<Key, Tab>`. Insert after successful `Tab::open`, reuse only live exact matches and handle a closed child as disconnected. Dashboard clears view selection only. Remove the matching client on detach and choose the last remaining tab when necessary.

- [x] **Step 4: Integrate it.** Build a scrollable Dashboard strip with host tooltips, status dots, + chooser and × labelled Detach. Keep the sidebar available with a workspace expand toggle. Render `Tab::show` in the full central area. On host disconnect remove only its keys and watch, leaving other clients intact. Preserve external handoff independence.

- [ ] **Step 5: Run `cargo test --locked tab_identity` again.** Expect one matching test passed.

- [ ] **Step 6: Verify behaviour.** Open two same-named sessions from different hosts, switch through Dashboard and disconnect one. Verify the survivor still receives input and the disconnected tmux session remains listed after reconnect. Start a counter in each disposable local and SSH session, record server PID, start time, session ID and counter, then close tabs, reopen, quit and relaunch. Require the same identities and advancing counters after each action.

- [ ] **Step 7: Run `cargo test --all-targets --locked`.** Expect zero failures.

- [x] **Step 8: Commit.**

```bash
git add src/workspace.rs src/main.rs src/dashboard.rs src/terminal.rs
git commit -m "identify terminal tabs by tmux session"
```

### Task 6: Phase 3 · Split layout and input isolation

**Files:**
- Modify: `src/workspace.rs`, `src/dashboard.rs`, `src/terminal.rs`, `src/main.rs`
- Test: `src/workspace.rs`

**Interfaces:**
- Consumes: `Workspace::open(&mut self, key: Key)`, `Workspace::detach(&mut self, key: Key)`, `Tab::show(&mut self, ui: &mut egui::Ui, active: bool, font_size: f32)`
- Produces: `Workspace::split(&mut self, key: Key)`, `Workspace::input_target(&self, before: Option<Key>, blocked: bool) -> Option<Key>`

- [x] **Step 1: Write the failing test in `src/workspace.rs`.**

```rust
#[test]
fn split_input() {
    let a = Key { host: 0, pid: 1, started: 2, session: 3 };
    let b = Key { session: 4, ..a };
    let mut w = Workspace::default();
    w.open(a);
    w.split(a);
    assert_eq!(w.secondary, None);
    w.split(b);
    assert_eq!(w.input_target(Some(a), false), None);
    assert_eq!(w.input_target(Some(b), true), None);
    assert_eq!(w.input_target(Some(b), false), Some(b));
    w.detach(a);
    assert_eq!((w.primary, w.secondary, w.focus), (Some(b), None, Some(b)));
}
```

- [ ] **Step 2: Run `cargo test --locked split_input`.** Expect failure on the missing interface or the new assertion.

- [x] **Step 3: Implement the contract.** Add `secondary: Option<Key>` and `focus: Option<Key>`. Split opens or reuses a distinct tab and focuses the second pane. Single pane keeps both tabs. Promote the survivor on detach. Dashboard clears focus. On each frame determine clicked pane before either terminal renders, with distinct egui IDs per Key. Stack vertically at ≤720 pt.

- [x] **Step 4: Integrate it.** Pass active only to the unchanged focused Key when the window is focused, no modal, drawer or text field owns events and no layout transition occurred. Gate keyboard, paste confirmation and copy shortcuts together. Retain per-tab paste review, resizing, selection and scrollback. Never queue events for later delivery after focus changes.

- [ ] **Step 5: Run `cargo test --locked split_input` again.** Expect one matching test passed.

- [ ] **Step 6: Verify behaviour.** Paste a multiline marker during a focus switch between two disposable shells. Neither must receive it. Paste again and approve in one pane, then verify only that pane received the marker. Check independent scroll and selection.

- [ ] **Step 7: Run `cargo test --all-targets --locked`.** Expect zero failures.

- [x] **Step 8: Commit.**

```bash
git add src/workspace.rs src/dashboard.rs src/terminal.rs src/main.rs
git commit -m "isolate PTY input across split panes"
```

### Task 7: Phase 4 · Protection and explicit termination

**Files:**
- Create: `src/lifecycle.rs`
- Modify: `src/main.rs`, `src/dashboard.rs`, `src/remote.rs`, `src/workspace.rs`
- Test: `src/lifecycle.rs`

**Interfaces:**
- Consumes: `Host::guard(&self, p: &Pane) -> String`, `App::start(&mut self, id: usize, task: Task, ctx: &egui::Context)`, `App::detach(&mut self, key: Key)`
- Produces: `lifecycle::allowed(confirmed: Option<Key>, live: Key, protected: bool, online: bool) -> bool`, `Host::kill_session(&self, p: &Pane) -> Result<String, String> (async)`

- [x] **Step 1: Write the failing test in `src/lifecycle.rs` and register the module in `src/main.rs`.**

```rust
#[test]
fn kill_authorization() {
    let a = Key { host: 1, pid: 2, started: 3, session: 4 };
    assert!(!allowed(None, a, false, true));
    assert!(!allowed(Some(a), a, true, true));
    assert!(!allowed(Some(a), a, false, false));
    assert!(!allowed(Some(a), Key { started: 5, ..a }, false, true));
    assert!(allowed(Some(a), a, false, true));
}
```

- [ ] **Step 2: Run `cargo test --locked kill_authorization`.** Expect failure on the missing interface or the new assertion.

- [x] **Step 3: Implement the contract.** Store protection independently of open tabs in a set of Keys. Add lock indicators and the same actions menu to rows and panes. Separate Detach and Disconnect from Kill session. Disable kill for protected, busy, offline or stale targets. A modal names host, socket and session, warns about jobs and defaults to Cancel. Consume confirmation once and revalidate current Key and a separate connection epoch (change on reset/disconnect, never on routine polling) before dispatch.

- [x] **Step 4: Integrate it.** Add `Task::Kill(Pane)` only on the affirmative path. Use the same destination guard and execution helper as `Host::window` with exactly one numeric session target, never a display name. Use a single tmux command queue with a destination-side PID, start time and session ID condition, returning an explicit failure on mismatch. Never run a second connection after validation. Refresh inventory on completion, distinguish unconfirmed kill from creation errors, never retry automatically and handle last-session server exit without acting on stale rows. Keep `Tab::drop` scoped to its own child.

- [ ] **Step 5: Run `cargo test --locked kill_authorization` again.** Expect one matching test passed.

- [ ] **Step 6: Verify behaviour.** Extend `src/remote.rs` test `disposable_local_server` after the 32-row assertion and before fixture cleanup with the following checks.

```rust
assert!(host.kill_session(&pane).await.is_err());
assert_eq!(host.list().await.unwrap().len(), 32);
pane.started -= 1;
host.kill_session(&pane).await.unwrap();
let remaining = host.list().await.unwrap();
assert!(!remaining.is_empty());
assert!(remaining.iter().all(|p| p.title == "other"));
```

- [ ] **Step 6a: Verify the disposable target.** Run `MUXROOST_DISPOSABLE=1 TMUX_TMPDIR="$(mktemp -d)" cargo test --locked disposable_local_server` and require one pass. Verify Cancel sends no request.

- [ ] **Step 7: Run `cargo test --all-targets --locked`.** Expect zero failures.

- [x] **Step 8: Commit.**

```bash
git add src/lifecycle.rs src/main.rs src/dashboard.rs src/remote.rs src/workspace.rs
git commit -m "guard explicit session termination and protect sessions"
```

### Task 8: Phase 4 · Creation and protection defaults

**Files:**
- Modify: `src/lifecycle.rs`, `src/preferences.rs`, `src/main.rs`, `src/dashboard.rs`, `src/remote.rs`
- Test: `src/lifecycle.rs`

**Interfaces:**
- Consumes: `Key::of(host: usize, p: &Pane) -> Key`, `App::start(&mut self, id: usize, task: Task, ctx: &egui::Context)`
- Produces: `lifecycle::creation_lock(requested: bool, returned: Option<Key>, candidate: Key) -> bool`, `Host::create_session(&self, name: Option<&str>) -> Result<String, String> (async)`

- [x] **Step 1: Write the failing test in `src/lifecycle.rs`.**

```rust
#[test]
fn creation_safety() {
    let a = Key { host: 0, pid: 1, started: 2, session: 3 };
    let b = Key { session: 4, ..a };
    assert!(creation_lock(true, Some(a), a));
    assert!(!creation_lock(true, Some(a), b));
    assert!(creation_lock(true, None, b));
    assert!(!creation_lock(false, None, a));
}
```

- [ ] **Step 2: Run `cargo test --locked creation_safety`.** Expect failure on the missing interface or the new assertion.

- [x] **Step 3: Implement the contract.** Add `Preferences.protect_new: bool` default false and the Settings switch. Route both named and unnamed detached creation through `create_session` using existing validation and tmux `new-session -d -P -F` returning PID, start time and numeric session ID. Leave window creation unchanged.

- [x] **Step 4: Integrate it.** Snapshot pre-existing Keys and the requested setting before dispatch. Carry the returned identity in Reply. Apply `creation_lock` only to newly observed candidates on that host. On uncertain protected creation, keep protecting new candidates through later inventories. Block kill until a returned identity matches or the user explicitly reviews a refreshed list or empty socket. Never silently retry. Keep existing locks. Never guess by title, duplicate a request or silently retry.

- [ ] **Step 5: Run `cargo test --locked creation_safety` again.** Expect one matching test passed.

- [ ] **Step 6: Verify behaviour.** With a delayed disposable host, interrupt the creation reply. Verify the UI shows uncertainty, reconnect reveals at most one requested session and a possibly created protected session requires explicit unlock.

- [ ] **Step 7: Run `cargo test --all-targets --locked`.** Expect zero failures.

- [x] **Step 8: Commit.**

```bash
git add src/lifecycle.rs src/preferences.rs src/main.rs src/dashboard.rs src/remote.rs
git commit -m "protect newly created sessions across uncertain replies"
```

### Task 9: Phase 4 · Restore tabs without implicit SSH

**Files:**
- Modify: `src/lifecycle.rs`, `src/preferences.rs`, `src/main.rs`, `src/dashboard.rs`, `src/workspace.rs`
- Test: `src/lifecycle.rs`

**Interfaces:**
- Consumes: `Preferences::load(cc: &eframe::CreationContext<'_>) -> Self`, `App::add(&mut self, host: Host, save: bool)`, `Workspace::open(&mut self, key: Key)`
- Produces: `lifecycle::startup(local: bool, configured: bool, saved: bool, reconnect: bool) -> bool`, `lifecycle::matches_session(saved: &SavedKey, host: &Host, p: &Pane) -> bool`

- [x] **Step 1: Write the failing test in `src/lifecycle.rs`.**

```rust
#[test]
fn restore_policy() {
    let prefs: Preferences = toml::from_str("quiet = false").unwrap();
    assert!(prefs.restore_tabs && !prefs.reconnect && !prefs.protect_new && !prefs.quiet);
    assert!(!startup(false, false, true, false));
    assert!(!startup(false, false, false, true));
    assert!(startup(false, true, false, false));
    assert!(startup(false, false, true, true));
    assert!(startup(true, false, false, false));
    let host = Host { alias: ":local".into(), socket: None, tmux_path: None };
    let saved = SavedKey { host: host.clone(), pid: 3, started: 7, session: 2 };
    let mut p = Pane { server: 3, started: 7, session: 2, window: 4, pane: 5, title: String::new(), command: String::new(), activity: 0, attached: false, event: String::new() };
    assert!(matches_session(&saved, &host, &p));
    p.started += 1;
    assert!(!matches_session(&saved, &host, &p));
}
```

- [ ] **Step 2: Run `cargo test --locked restore_policy`.** Expect failure on the missing interface or the new assertion.

- [x] **Step 3: Implement the contract.** Add serde-defaulted `restore_tabs: bool` true, `reconnect: bool` false and two `Vec<SavedKey>` fields for ordered tabs and locks to Preferences. Define serializable `preferences::SavedKey { host: Host, pid: u64, started: u64, session: u64 }`. Save only explicitly remembered profiles and the built-in default local host. Forgetting a profile purges dependent records. Exclude unsaved custom destinations, transient slot IDs, titles and terminal data. Keep protection independent of tab restoration.

- [x] **Step 4: Integrate it.** Expose both switches and explain exclusions in Settings. On startup consider only supplied config, remembered profiles and eligible local records. Reuse `App::add` validation and deduplicate. Keep disconnected references separate from live PTYs. Opening a saved placeholder must require an explicit Connect action before initiating any SSH unless authorized for startup. After successful inventory remap by complete Host equality and exact PID, start time and session. Restore locks before enabling actions. Keep restored tabs lazy until deliberate activation, never launch a prompting PTY in the background. A mismatch stays unavailable with a dismiss action. Do not resurrect explicitly detached tabs.

- [ ] **Step 5: Run `cargo test --locked restore_policy` again.** Expect one matching test passed.

- [ ] **Step 6: Verify behaviour.** Use a saved disposable SSH profile and local session. Quit with both open, restart with reconnect off and confirm no SSH attempt, then manually connect. Repeat with opt-in and stale IDs. Verify locks survive and a forgotten profile disappears. Confirm an explicit startup config still works.

- [ ] **Step 7: Run `cargo test --all-targets --locked`.** Expect zero failures.

- [x] **Step 8: Commit.**

```bash
git add src/lifecycle.rs src/preferences.rs src/main.rs src/dashboard.rs src/workspace.rs
git commit -m "restore trusted session references without background attachment"
```

### Task 10: Phase 5 · Mini monitor and return to workspace

**Files:**
- Create: `src/mini.rs`
- Modify: `src/main.rs`, `src/dashboard.rs`, `src/sessions.rs`, `README.md`
- Test: `src/mini.rs`

**Interfaces:**
- Consumes: `sessions::rows(host: usize, server: &Server, query: &str) -> Vec<Row>`, `App::resize(&mut self, ctx: &egui::Context)`, `App::watch(&mut self, id: usize, pane: Pane)`
- Produces: `mini::bounds(rows: usize, available: egui::Vec2) -> egui::Vec2`, `App::mini_view(&mut self, ctx: &egui::Context)`

- [x] **Step 1: Write the failing test in `src/mini.rs` and register the module in `src/main.rs`.**

```rust
#[test]
fn mini_bounds() {
    use egui::vec2;
    assert_eq!(bounds(0, vec2(1280., 800.)), vec2(380., 100.));
    assert_eq!(bounds(6, vec2(1280., 800.)), vec2(380., 320.));
    assert_eq!(bounds(100, vec2(320., 240.)), vec2(320., 240.));
    assert_eq!(bounds(100, vec2(1280., 800.)), vec2(380., 408.));
}
```

- [ ] **Step 2: Run `cargo test --locked mini_bounds`.** Expect failure on the missing interface or the new assertion.

- [x] **Step 3: Implement the contract.** Replace the 380×64 toolbar-only path with a 56 pt fixed header and 44 pt scrollable rows, one empty-state row minimum and eight visible rows maximum. Clamp to available monitor size. Use unfiltered session rows, pinned first, per-session state text, host, lock, unmuted attention count, pin and expand. Keep `prefs.pinned` separate from favorites. Keep sync and alerts running without terminal input.

- [x] **Step 4: Integrate it.** Snapshot normal geometry before shrinking. Restore within the current monitor on expand and preserve split state. Row selection instead expands to the chosen dashboard preview. Keep Pin best effort, never request focus on poll, and support native minimize/recovery. Update `README.md` with gestures, defaults, private storage limits, protection scope, tmux survival assumptions and reconnect behaviour.

- [ ] **Step 5: Run `cargo test --locked mini_bounds` again.** Expect one matching test passed.

- [ ] **Step 6: Verify behaviour.** With an active split, enter Mini, disconnect a host, remove a monitor or reduce available bounds, and expand. Verify reachable controls and surviving tab identity. Run `python3 -B tests/hooks.py`, `node --check integrations/v1/muxroost.mjs` and `sh tests/tmux.sh`. Require exit 0 for each. Record physical checks still outstanding for phase 6.

- [ ] **Step 7: Run `cargo test --all-targets --locked`.** Expect zero failures.

- [x] **Step 8: Commit.**

```bash
git add src/mini.rs src/main.rs src/dashboard.rs src/sessions.rs README.md
git commit -m "add session-aware Mini view and preserve desktop state"
```

