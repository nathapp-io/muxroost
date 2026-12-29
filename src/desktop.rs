// Desktop integration runs on its own native event loop. Only labels, states
// and opaque numeric targets cross the pipe, never commands or terminal text.
use super::*;
use crate::empty::plural;
use std::{fmt::Write, process::Stdio};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::watch,
};

const FOCUS_RETRY: Duration = Duration::from_secs(2);

#[derive(Clone, Default, PartialEq)]
struct Snapshot {
    tray: bool,
    keys: String,
    menu: String,
}

impl Snapshot {
    fn from_app(app: &App) -> Self {
        let keys = if app.prefs.global_shortcuts {
            app.prefs.shortcuts[..2].iter().collect()
        } else {
            String::new()
        };
        let mut view = Self {
            tray: app.prefs.tray,
            keys,
            menu: String::new(),
        };
        if !view.tray {
            return view;
        }
        let mut rows: Vec<_> = app
            .servers
            .iter()
            .enumerate()
            .filter(|(_, s)| s.stale() || (s.online() && !s.paused))
            .flat_map(|(id, s)| sessions::rows(id, s, ""))
            .collect();
        rows.sort_by_key(|r| (!r.needs, !r.pinned));
        let needs = rows.iter().filter(|r| r.needs).count();
        // Stale rows keep their alerts. They are no evidence of current work.
        let live = |state: &str| {
            rows.iter()
                .filter(|r| r.state == state && !app.servers[r.key.host].stale())
                .count()
        };
        let working = live("working");
        let background = live("background");
        let active = live("active");
        let icon = if needs > 0 {
            "attention"
        } else if working + active + background > 0 {
            "busy"
        } else {
            "idle"
        };
        let badge = if needs > 0 {
            format!("!{needs}")
        } else {
            format!("{}", working + active + background)
        };
        let quiet = if app.prefs.quiet {
            "Turn off quiet mode"
        } else {
            "Turn on quiet mode"
        };
        view.menu = format!("{icon}\t{badge}\t-\t{} · {working} working · {active} active · {background} background · {}\tmini\tOpen Mini\tdashboard\tDashboard\trecover\tRecover window",plural(rows.len(), "session"),plural(needs, "alert"));
        for row in rows.iter().take(30) {
            let k = row.key;
            let s = &app.servers[k.host];
            let title = clean(&row.panes[0].title);
            let source = row
                .panes
                .iter()
                .find(|p| p.state() == row.state)
                .and_then(Pane::source)
                .map(|s| format!("{s} "))
                .unwrap_or_default();
            let host = clean(&app.prefs.host_label(&s.host));
            if s.stale() {
                // Nothing can be attached until the host is back.
                let _ = write!(
                    view.menu,
                    "\tdashboard\t{source}{} (stale) · {title} / {host}",
                    row.state
                );
                continue;
            }
            let _ = write!(
                view.menu,
                "\topen/{}/{}/{}/{}/{}\t{source}{} · {title} / {host}",
                k.host, s.epoch, k.pid, k.started, k.session, row.state
            );
        }
        if rows.len() > 30 {
            view.menu.push_str("\tdashboard\tShow all sessions");
        }
        let _ = write!(view.menu, "\tquiet\t{quiet}\tquit\tQuit MuxRoost");
        view
    }
}

fn clean(label: &str) -> String {
    label.chars().filter(|c| !c.is_control()).take(48).collect()
}

// Compare cheap handles before formatting and sorting the tray menu.
#[derive(PartialEq)]
struct TrayInputs {
    tray: bool,
    shortcuts: Option<[char; 3]>,
    quiet: bool,
    hosts: Vec<(usize, u64, bool, String, View)>,
}

struct View(std::rc::Rc<sessions::Inventory>);
impl PartialEq for View {
    fn eq(&self, other: &Self) -> bool {
        std::rc::Rc::ptr_eq(&self.0, &other.0)
    }
}

impl TrayInputs {
    fn current(app: &App) -> Self {
        Self {
            tray: app.prefs.tray,
            shortcuts: app.prefs.global_shortcuts.then_some(app.prefs.shortcuts),
            quiet: app.prefs.quiet,
            hosts: app
                .servers
                .iter()
                .enumerate()
                .filter(|(_, s)| app.prefs.tray && (s.stale() || (s.online() && !s.paused)))
                .map(|(id, s)| {
                    (
                        id,
                        s.epoch,
                        s.stale(),
                        app.prefs.host_label(&s.host),
                        View(sessions::inventory(id, s)),
                    )
                })
                .collect(),
        }
    }
}

pub struct Bridge {
    inputs: Option<TrayInputs>,
    tx: watch::Sender<Snapshot>,
    pub(crate) actions: mpsc::Sender<String>,
    rx: mpsc::Receiver<String>,
    tray_status: String,
    key_status: String,
}

impl Bridge {
    pub fn new(runtime: &tokio::runtime::Runtime, ctx: egui::Context) -> Self {
        let (tx, mut state) = watch::channel(Snapshot::default());
        let (send, rx) = mpsc::channel();
        let actions = send.clone();
        runtime.spawn(async move {
            let report = |message: String| {
                let _ = send.send(message);
                ctx.request_repaint();
            };
            loop {
                if state.has_changed().is_err() {
                    break;
                }
                let initial = state.borrow_and_update().clone();
                if !initial.tray && initial.keys.is_empty() {
                    if state.changed().await.is_err() {
                        break;
                    }
                    continue;
                }
                report("reset".into());
                if serve(&initial, &mut state, &report).await.is_err() {
                    report("failed".into());
                    // Wait for a configuration change instead of respawning on each poll.
                    while state.changed().await.is_ok() {
                        let next = state.borrow();
                        if next.tray != initial.tray || next.keys != initial.keys {
                            break;
                        }
                    }
                }
            }
        });
        Self {
            inputs: None,
            tx,
            actions,
            rx,
            tray_status: String::new(),
            key_status: String::new(),
        }
    }
}

async fn serve(
    first: &Snapshot,
    state: &mut watch::Receiver<Snapshot>,
    report: &impl Fn(String),
) -> std::io::Result<()> {
    let mut child = tokio::process::Command::new(std::env::current_exe()?)
        .args([
            "--desktop-bridge",
            if first.tray { "tray" } else { "off" },
            &first.keys,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut menu = first.menu.clone();
    loop {
        if !menu.is_empty() {
            menu.push('\n');
            input.write_all(menu.as_bytes()).await?;
            menu.clear();
        }
        tokio::select! {
            result=state.changed()=>{
                if result.is_err() {break;}
                let next=state.borrow_and_update();
                if next.tray!=first.tray || next.keys!=first.keys {break;}
                menu.clone_from(&next.menu);
            }
            line=lines.next_line()=>match line? {
                Some(msg)=>report(msg),
                None=>return Err(std::io::Error::other("Desktop bridge stopped")),
            }
        }
    }
    drop(input);
    if tokio::time::timeout(Duration::from_secs(1), child.wait())
        .await
        .is_err()
    {
        let _ = child.kill().await;
    }
    Ok(())
}

impl App {
    pub(crate) fn desktop_update(&mut self, ctx: &egui::Context) {
        let Some(bridge) = &self.bridge else { return };
        let messages: Vec<_> = bridge.rx.try_iter().collect();
        for message in messages {
            self.desktop_action(ctx, &message);
        }
        let inputs = TrayInputs::current(self);
        if self.bridge.as_ref().and_then(|b| b.inputs.as_ref()) == Some(&inputs) {
            return;
        }
        let next = Snapshot::from_app(self);
        if let Some(bridge) = &mut self.bridge {
            bridge.inputs = Some(inputs);
            bridge.tx.send_if_modified(|old| {
                if next == *old {
                    false
                } else {
                    *old = next;
                    true
                }
            });
        }
    }

    // Focus requests are ignored on macOS while a minimized window is still
    // leaving the Dock. Repeat an intentional request until it takes effect.
    pub(crate) fn request_focus(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(Win::Focus);
        if cfg!(target_os = "macos") {
            self.focus_until = Some(Instant::now() + FOCUS_RETRY);
            ctx.request_repaint();
        }
    }

    pub(crate) fn retry_focus(&mut self, ctx: &egui::Context) {
        let Some(deadline) = self.focus_until else {
            return;
        };
        if ctx.input(|i| i.focused) || Instant::now() >= deadline {
            self.focus_until = None;
            return;
        }
        ctx.send_viewport_cmd(Win::Focus);
        ctx.request_repaint_after(Duration::from_millis(50));
    }

    // Pinning alone keeps a window out of other applications' fullscreen Spaces.
    #[cfg(target_os = "macos")]
    pub(crate) fn sync_spaces(&mut self) {
        unsafe extern "C" {
            fn mux_join_spaces(join: i32) -> i32;
        }
        if self.joined_spaces == Some(self.prefs.pinned) {
            return;
        }
        // Runs on the main thread and returns 0 until the window exists.
        if unsafe { mux_join_spaces(self.prefs.pinned.into()) } != 0 {
            self.joined_spaces = Some(self.prefs.pinned);
        }
    }

    fn desktop_action(&mut self, ctx: &egui::Context, msg: &str) {
        if let Some(b) = &mut self.bridge {
            if let Some(status) = msg.strip_prefix("tray ") {
                b.tray_status = status.into();
                return;
            }
            if let Some(status) = msg.strip_prefix("keys ") {
                b.key_status = status.into();
                return;
            }
            if matches!(msg, "reset" | "failed") {
                b.tray_status = if msg == "failed" {
                    "Unavailable".into()
                } else {
                    "Starting…".into()
                };
                b.key_status.clone_from(&b.tray_status);
                return;
            }
        }
        let notice = msg.strip_prefix("notice/");
        if notice.is_none() && !self.prefs.tray && !matches!(msg, "toggle" | "pin") {
            return;
        }
        if !self.prefs.global_shortcuts && matches!(msg, "toggle" | "pin") {
            return;
        }
        match msg {
            "pin" => {
                self.toggle_pin(ctx);
                return;
            }
            "quiet" => {
                self.prefs.quiet = !self.prefs.quiet;
                return;
            }
            "quit" => {
                ctx.send_viewport_cmd(Win::Close);
                return;
            }
            _ => {}
        }
        // Recovery only changes geometry, even if a confirmation is blocking navigation.
        if msg == "recover" {
            self.recover_window(ctx, None);
            return;
        }
        if let Some(area) = msg.strip_prefix("recover/") {
            if let Ok(parts) = area
                .split('/')
                .map(str::parse::<i32>)
                .collect::<Result<Vec<_>, _>>()
            {
                if let [x, y, w, h] = parts[..] {
                    self.recover_window(ctx, Some([x, y, w, h]));
                }
            }
            return;
        }
        if self.confirmation.is_some() || self.dialog.is_some() {
            return;
        }
        match msg {
            "dashboard" => {
                if self.mini.is_some() {
                    self.resize(ctx);
                }
                self.home(None);
            }
            "mini" => {
                if self.mini.is_none() {
                    self.resize(ctx);
                } else {
                    self.back_to_list(ctx);
                }
            }
            "toggle" => {
                self.resize(ctx);
                // A global shortcut may be used while typing in another application.
                if ctx.input(|i| i.viewport().minimized == Some(true)) {
                    ctx.send_viewport_cmd(Win::Minimized(false));
                }
                return;
            }
            _ => {
                let Some(target) = notice.or_else(|| msg.strip_prefix("open/")) else {
                    return;
                };
                let Ok(parts) = target
                    .split('/')
                    .map(str::parse::<u64>)
                    .collect::<Result<Vec<_>, _>>()
                else {
                    return;
                };
                let [id, epoch, pid, started, session] = parts[..] else {
                    return;
                };
                let id = id as usize;
                let Some(server) = self
                    .servers
                    .get(id)
                    .filter(|s| s.epoch == epoch && s.online() && !s.paused)
                else {
                    return;
                };
                let key = sessions::Key {
                    host: id,
                    pid,
                    started,
                    session,
                };
                let Some(pane) = server
                    .panes
                    .iter()
                    .find(|p| sessions::Key::of(id, p) == key)
                    .cloned()
                else {
                    return;
                };
                if notice.is_some() && self.mini.is_none() {
                    self.open_tab(id, &pane, ctx);
                } else {
                    if self.mini.is_none() {
                        self.resize(ctx);
                    }
                    self.open_compact(key, &pane, ctx);
                }
            }
        }
        ctx.send_viewport_cmd(Win::Minimized(false));
        self.request_focus(ctx);
    }

    pub(crate) fn desktop_settings(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.heading("Desktop and shortcuts");
        ui.checkbox(&mut self.prefs.tray, "Show system tray / menu bar");
        if let Some(b) = &self.bridge {
            if self.prefs.tray {
                ui.weak(&b.tray_status);
            }
        }
        ui.checkbox(
            &mut self.prefs.global_shortcuts,
            "Enable global Mini and Pin shortcuts",
        );
        if self.prefs.global_shortcuts {
            ui.weak(format!(
                "Ctrl+Alt+{} toggles Mini · Ctrl+Alt+{} toggles Pin",
                self.prefs.shortcuts[0], self.prefs.shortcuts[1]
            ));
            if let Some(b) = &self.bridge {
                ui.weak(&b.key_status);
            }
        }
        ui.horizontal_wrapped(|ui| {
            for (i, label) in ["Mini / Expand", "Pin", "Back to list"]
                .into_iter()
                .enumerate()
            {
                ui.label(label);
                egui::ComboBox::from_id_salt(("binding", i))
                    .width(128.)
                    .selected_text(self.shortcut(i))
                    .show_ui(ui, |ui| {
                        for key in 'A'..='Z' {
                            if !self.prefs.shortcuts.contains(&key)
                                || self.prefs.shortcuts[i] == key
                            {
                                ui.selectable_value(
                                    &mut self.prefs.shortcuts[i],
                                    key,
                                    key.to_string(),
                                );
                            }
                        }
                    });
            }
            if ui.button("Reset keys").clicked() {
                self.prefs.shortcuts = Preferences::default().shortcuts;
            }
        });
        ui.checkbox(
            &mut self.prefs.cycle_tabs,
            "Ctrl+Tab and Ctrl+Shift+Tab cycle tabs or Mini sessions",
        );
        ui.weak(format!("{0}+Shift+{1} opens the new session form. {0}+Shift+{2} detaches the current tab. Shift+Tab goes to the terminal.", mini::OPEN_MOD, self.session_key(), self.close_key()));
        ui.weak(format!("In Mini, {}+1–9 opens or switches terminals. Global shortcuts also work outside MuxRoost where supported.",mini::OPEN_MOD));
        ui.separator();
    }
}

pub fn run_bridge() {
    let args: Vec<_> = std::env::args().skip(2).collect();
    let [tray, keys] = &args[..] else { return };
    let mut keys = keys.bytes();
    let a = keys.next().unwrap_or_default();
    let b = keys.next().unwrap_or_default();
    if (a, b) != (0, 0) && !(a.is_ascii_uppercase() && b.is_ascii_uppercase() && a != b) {
        return;
    }
    unsafe extern "C" {
        fn mux_desktop(tray: i32, mini: i32, pin: i32);
    }
    // Only simple scalar arguments cross the FFI boundary. Native loops run
    // on the helper process's main thread and exit on stdin EOF.
    unsafe {
        mux_desktop(i32::from(tray == "tray"), a.into(), b.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app_with_session() -> App {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let mut server = Server::new(Host {
            alias: "build.invalid".into(),
            port: None,
            socket: None,
            tmux_path: None,
        });
        server.receive(
            vec![Pane {
                server: 12,
                started: 31,
                session: 7,
                window: 0,
                pane: 1,
                activity: 1,
                attached: false,
                command: "private-command".into(),
                work: Default::default(),
                event: "waiting:codex-111".into(),
                title: "work\nquit\topen/0".into(),
            }],
            true,
        );
        app.servers.push(server);
        app
    }
    #[test]
    fn global_shortcuts_leave_keyboard_focus_with_the_other_application() {
        let mut app = app_with_session();
        app.prefs.global_shortcuts = true;
        let ctx = egui::Context::default();
        for msg in ["toggle", "pin", "toggle", "pin", "keys Ready", "tray Ready"] {
            let output = ctx.run(
                egui::RawInput {
                    focused: false,
                    ..Default::default()
                },
                |ctx| {
                    app.desktop_action(ctx, msg);
                },
            );
            let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
            assert!(
                !commands
                    .iter()
                    .any(|c| matches!(c, Win::Focus | Win::Minimized(false))),
                "{msg}: {commands:?}"
            );
            if msg == "pin" {
                let expected = if app.prefs.pinned {
                    egui::WindowLevel::AlwaysOnTop
                } else {
                    egui::WindowLevel::Normal
                };
                assert!(commands.contains(&Win::WindowLevel(expected)));
            }
        }
        assert!(app.mini.is_none() && !app.prefs.pinned);
    }

    #[test]
    fn intentional_focus_is_retried_until_the_window_is_focused() {
        let mut app = app_with_session();
        app.prefs.global_shortcuts = true;
        let ctx = egui::Context::default();
        let frame = |app: &mut App, focused: bool, action: Option<&str>| {
            let output = ctx.run(
                egui::RawInput {
                    focused,
                    ..Default::default()
                },
                |ctx| {
                    if let Some(action) = action {
                        app.desktop_action(ctx, action);
                    }
                    app.retry_focus(ctx);
                },
            );
            output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&Win::Focus)
        };
        // macOS ignores a focus request while the window leaves the Dock.
        let retries = cfg!(target_os = "macos");
        for action in ["dashboard", "mini", "recover"] {
            assert!(frame(&mut app, false, Some(action)), "{action}");
            assert_eq!(frame(&mut app, false, None), retries, "{action}");
            assert!(!frame(&mut app, true, None));
            assert!(!frame(&mut app, false, None), "{action} stole focus back");
        }
        for action in ["toggle", "pin"] {
            assert!(!frame(&mut app, false, Some(action)));
            assert!(!frame(&mut app, false, None));
        }
        assert!(frame(&mut app, false, Some("dashboard")));
        app.focus_until = Some(Instant::now() - Duration::from_millis(1));
        assert!(!frame(&mut app, false, None));
        assert!(app.focus_until.is_none());
    }

    #[test]
    fn tray_recovers_offscreen_window_on_primary_without_losing_confirmation() {
        let mut app = app_with_session();
        assert!(Snapshot::from_app(&app)
            .menu
            .contains("\trecover\tRecover window"));
        let key = sessions::Key::of(0, &app.servers[0].panes[0]);
        app.confirmation = Some(lifecycle::Confirmation { key, epoch: 0 });
        app.mini_position = Some((egui::pos2(2600., 40.), egui::vec2(1920., 1080.)));
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        let view = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
        view.minimized = Some(true);
        view.fullscreen = Some(true);
        let output = ctx.run(input, |ctx| {
            app.desktop_action(ctx, "recover/-800/30/800/570")
        });
        let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(commands.contains(&Win::Minimized(false)));
        assert!(commands.contains(&Win::Fullscreen(false)));
        assert!(commands.contains(&Win::Focus));
        assert!(commands.iter().any(
            |c| matches!(c, Win::OuterPosition(p) if (-800.0..0.).contains(&p.x) && p.y >= 30.)
        ));
        assert!(commands
            .iter()
            .any(|c| matches!(c, Win::InnerSize(s) if s.x <= 800. && s.y <= 570.)));
        assert!(app.mini_position.is_none());
        assert_eq!(app.confirmation.unwrap().key, key);
    }

    #[test]
    fn tray_distinguishes_hook_evidence_from_unconfirmed_activity() {
        let mut app = app_with_session();
        let snapshot = Snapshot::from_app(&app);
        assert!(snapshot.keys.is_empty());
        assert!(snapshot.menu.starts_with("attention\t!1\t"));
        assert!(snapshot
            .menu
            .contains("open/0/0/12/31/7\tCodex waiting · workquitopen/0"));
        assert!(!snapshot.menu.contains("private-command"));
        assert!(!snapshot.menu.contains('\n'));
        assert_eq!(
            snapshot.menu.split('\t').filter(|f| *f == "quit").count(),
            1
        );
        app.servers[0].muted.insert(7);
        assert!(Snapshot::from_app(&app).menu.starts_with("idle\t0\t"));
        let mut pane = app.servers[0].panes[0].clone();
        pane.event.clear();
        pane.activity += 1;
        app.servers[0].receive(vec![pane], true);
        assert!(Snapshot::from_app(&app)
            .menu
            .contains("0 working · 1 active"));
        app.prefs.tray = false;
        app.prefs.global_shortcuts = true;
        app.prefs.shortcuts = ['X', 'Z', 'B'];
        let snapshot = Snapshot::from_app(&app);
        assert_eq!(snapshot.keys, "XZ");
        assert!(snapshot.menu.is_empty());
    }
    #[test]
    fn stale_menu_events_cannot_open_a_replacement_session() {
        let mut app = app_with_session();
        let ctx = egui::Context::default();
        app.servers[0].epoch += 1;
        app.desktop_action(&ctx, "open/0/0/12/31/7");
        app.desktop_action(&ctx, "open/0/1/12/32/7");
        app.desktop_action(&ctx, "open/0/1/12/31/8");
        app.desktop_action(&ctx, "open/1/1/12/31/7");
        app.desktop_action(&ctx, "toggle");
        assert!(app.mini.is_none() && app.tabs.is_empty());
        app.prefs.global_shortcuts = true;
        app.desktop_action(&ctx, "toggle");
        assert!(app.mini.is_some());
        app.desktop_action(&ctx, "pin");
        assert!(app.prefs.pinned);
        app.desktop_action(&ctx, "dashboard");
        assert!(app.mini.is_none() && app.workspace.primary.is_none());
    }
    #[test]
    fn detected_agent_alerts_reuse_the_same_session_in_both_views() {
        for agent in ["codex", "claude", "nax", "opencode"] {
            let mut app = app_with_session();
            app.prefs.tray = false;
            app.servers[0].alerts.policy.finished = true;
            let ctx = egui::Context::default();
            let mut pane = app.servers[0].panes[0].clone();
            let key = sessions::Key::of(0, &pane);
            app.tabs.insert(key, Tab::test_client(ctx.clone()));
            let mut sample = |app: &mut App, state: &str| {
                pane.event = format!("{state}:{agent}-auto");
                app.servers[0].receive(vec![pane.clone()], false)
            };
            assert!(sample(&mut app, "working").is_none());
            let action = sample(&mut app, "waiting").unwrap().action(0, 0);
            assert!(sample(&mut app, "waiting").is_none());
            app.desktop_action(&ctx, &action);
            assert_eq!(app.workspace.primary, Some(key));
            app.resize(&ctx);
            app.desktop_action(&ctx, &action);
            assert_eq!(app.mini.as_ref().and_then(|m| m.terminal), Some(key));
            assert_eq!(app.tabs.len(), 1);
            assert!(sample(&mut app, "background").is_none());
            assert_eq!(sample(&mut app, "idle").unwrap().action(0, 0), action);
            assert!(sample(&mut app, "idle").is_none());
        }
    }

    #[test]
    fn notification_reuses_tab_without_tray_and_ignores_stale_clicks() {
        let mut app = app_with_session();
        app.prefs.tray = false;
        let ctx = egui::Context::default();
        let key = sessions::Key::of(0, &app.servers[0].panes[0]);
        app.tabs.insert(key, Tab::test_client(ctx.clone()));
        for stale in [
            "notice/0/1/12/31/7",
            "notice/0/0/12/32/7",
            "notice/0/0/12/31/8",
        ] {
            app.desktop_action(&ctx, stale);
            assert!(app.workspace.order.is_empty());
        }
        app.desktop_action(&ctx, "notice/0/0/12/31/7");
        assert_eq!(app.workspace.primary, Some(key));
        assert!(app.mini.is_none());
        app.resize(&ctx);
        app.desktop_action(&ctx, "notice/0/0/12/31/7");
        assert!(app.mini.is_some());
        assert_eq!(app.workspace.order, vec![key]);
    }

    #[test]
    fn tray_selects_the_existing_compact_terminal() {
        let mut app = app_with_session();
        let ctx = egui::Context::default();
        let key = sessions::Key::of(0, &app.servers[0].panes[0]);
        app.tabs.insert(key, Tab::test_client(ctx.clone()));
        app.desktop_action(&ctx, "open/0/0/12/31/7");
        assert!(app.mini.is_some());
        assert_eq!(app.workspace.order, vec![key]);
        assert_eq!(app.tabs.len(), 1);
    }
}
