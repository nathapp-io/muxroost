use crate::remote::Pane;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::mpsc::Sender,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Policy {
    pub waiting: bool,
    pub errors: bool,
    pub finished: bool,
    pub cooldown: u64,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            waiting: true,
            errors: true,
            finished: false,
            cooldown: 10,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Notice {
    Finished,
    Waiting,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    kind: Notice,
    agent: &'static str,
    session: String,
    target: (u64, u64, u64),
}

// Some desktops interpret markup in the notification body.
fn notification_text(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .map(without_markup)
        .take(64)
        .collect()
}

fn without_markup(c: char) -> char {
    match c {
        '<' => '‹',
        '>' => '›',
        '&' => '＆',
        _ => c,
    }
}

impl Alert {
    fn desktop_message(&self, host: &str) -> String {
        format!("{} · {}", self.message(), notification_text(host))
    }

    #[cfg(target_os = "linux")]
    fn icon(&self) -> String {
        let base = match self.agent {
            "Claude Code" => "muxroost-agent-claude",
            "Codex" => "muxroost-agent-codex",
            "OpenCode" => "muxroost-agent-opencode",
            "nax" => "muxroost-agent-nax",
            _ => "muxroost",
        };
        match self.kind {
            Notice::Waiting | Notice::Error => format!("{base}-attention"),
            Notice::Finished => base.to_owned(),
        }
    }

    pub fn action(&self, slot: usize, epoch: u64) -> String {
        let (pid, started, session) = self.target;
        format!("notice/{slot}/{epoch}/{pid}/{started}/{session}")
    }

    fn from_pane(notice: Notice, pane: &Pane) -> Self {
        let agent = if pane.event.is_empty() {
            // The only notification on return to a shell is a completed nax run.
            "nax"
        } else {
            match pane.agent() {
                "Codex" => "Codex",
                "Claude Code" => "Claude Code",
                "nax" => "nax",
                "OpenCode" => "OpenCode",
                _ => "Agent",
            }
        };
        let session = notification_text(&pane.title);
        Self {
            target: (pane.server, pane.started, pane.session),
            kind: notice,
            agent,
            session,
        }
    }

    pub(crate) fn key(&self, host: usize) -> crate::sessions::Key {
        let (pid, started, session) = self.target;
        crate::sessions::Key {
            host,
            pid,
            started,
            session,
        }
    }

    pub(crate) fn message(&self) -> String {
        let action = match self.kind {
            Notice::Waiting => "needs your input",
            Notice::Error => "reported an error",
            Notice::Finished => "turn ended",
        };
        format!("{} {action} · {}", self.agent, self.session)
    }
}

pub(crate) const HISTORY_LIMIT: usize = 100;
pub(crate) struct Entry {
    pub at: Instant,
    pub key: crate::sessions::Key,
    pub epoch: u64,
    pub message: String,
}

struct Sample {
    event: String,
    source: Option<&'static str>,
}

#[derive(Default)]
pub struct Alerts {
    seen: HashMap<(u64, u64, u64), Sample>,
    last: Option<(Instant, Notice)>,
    last_finished: Option<Instant>,
    pub policy: Policy,
    pub(crate) events: VecDeque<Alert>,
}

impl Alerts {
    pub(crate) fn reset_baseline(&mut self) {
        self.seen.clear();
    }

    fn cooling_down(&self, notice: Notice, now: Instant) -> bool {
        let cooldown = Duration::from_secs(self.policy.cooldown.clamp(1, 300));
        match notice {
            Notice::Finished => self
                .last_finished
                .is_some_and(|t| now.duration_since(t) < cooldown),
            _ => self
                .last
                .is_some_and(|(t, last)| last >= notice && now.duration_since(t) < cooldown),
        }
    }

    pub fn update(&mut self, panes: &[Pane], muted: &HashSet<u64>, quiet: bool) -> Option<Alert> {
        let now = Instant::now();
        self.events.clear();
        let mut recorded = HashSet::new();
        let mut selected: Option<(Notice, &Pane)> = None;
        let mut current = HashMap::new();
        for pane in panes {
            let id = (pane.server, pane.started, pane.pane);
            current.insert(
                id,
                Sample {
                    event: if pane.state().is_empty() {
                        String::new()
                    } else {
                        pane.event.clone()
                    },
                    source: pane.source(),
                },
            );
            let Some(previous) = self.seen.get(&id) else {
                continue;
            };
            if muted.contains(&pane.session) || previous.event == pane.event {
                continue;
            }
            let next = match pane.state() {
                "waiting" => Notice::Waiting,
                "error" => Notice::Error,
                // A batch run returns directly to its shell without an idle footer.
                "" if pane.event.is_empty()
                    && matches!(
                        previous.event.as_str(),
                        "working:nax-run-auto" | "waiting:nax-run-auto"
                    )
                    && matches!(
                        pane.command.rsplit('/').next(),
                        Some("sh" | "bash" | "zsh" | "fish" | "dash")
                    ) =>
                {
                    Notice::Finished
                }
                "done" => Notice::Finished,
                "idle"
                    if previous.source == pane.source()
                        && (previous.event.starts_with("working:")
                            || previous.event.starts_with("background:")
                            || previous.event.starts_with("waiting:")
                            || previous.event.starts_with("error:")) =>
                {
                    Notice::Finished
                }
                _ => continue,
            };
            // History includes quiet and rate-limited events. A linked pane
            // appears once, using the first unmuted session that contains it.
            if recorded.insert(id) {
                if self.events.len() == HISTORY_LIMIT {
                    self.events.pop_front();
                }
                self.events.push_back(Alert::from_pane(next, pane));
            }
            let enabled = match next {
                Notice::Waiting => self.policy.waiting,
                Notice::Error => self.policy.errors,
                Notice::Finished => self.policy.finished,
            };
            if !enabled {
                continue;
            }
            // A suppressed error must not consume an eligible turn ending.
            if !self.cooling_down(next, now) && selected.is_none_or(|(kind, _)| next > kind) {
                selected = Some((next, pane));
            }
        }
        // Advance even while muted so unmuting cannot replay a previous event.
        self.seen = current;
        let (notice, pane) = selected?;
        if quiet {
            return None;
        }
        if notice == Notice::Finished {
            self.last_finished = Some(now);
        } else {
            self.last = Some((now, notice));
        }
        Some(Alert::from_pane(notice, pane))
    }
}

// Said when the installed update does not reopen.
pub(crate) fn reopen_notification(macos: bool) -> std::process::Command {
    update_notification(macos, "The update is installed. Open MuxRoost again.")
}

// For news about an update that must arrive without a window: one may be gone by
// then, and from a launcher nobody sees stderr.
pub(crate) fn update_notification(macos: bool, message: &str) -> std::process::Command {
    if !macos {
        let message: String = message.chars().map(without_markup).collect();
        return notification_command("muxroost", &message, false).into_std();
    }
    let mut command = std::process::Command::new("osascript");
    command.args([
        "-e",
        "on run argv",
        "-e",
        r#"display notification (item 1 of argv) with title "MuxRoost""#,
        "-e",
        "end run",
        message,
    ]);
    command
}

fn notification_command(icon: &str, message: &str, actions: bool) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new("notify-send");
    cmd.kill_on_drop(true).args([
        "--app-name=MuxRoost",
        "--hint=string:desktop-entry:muxroost",
        "--icon",
        icon,
    ]);
    if actions {
        cmd.args([
            "--action=default=Open terminal",
            "--action=open=Open terminal",
        ]);
    }
    cmd.args(["MuxRoost", message]);
    cmd
}

#[cfg(target_os = "linux")]
pub async fn notify(
    alert: Alert,
    host: String,
    action: String,
    tx: Sender<String>,
    ctx: eframe::egui::Context,
) {
    let message = alert.desktop_message(&host);
    let icon = alert.icon();
    let mut cmd = notification_command(&icon, &message, true);
    match tokio::time::timeout(Duration::from_secs(120), cmd.output()).await {
        Ok(Ok(out)) if out.status.success() => {
            if matches!(out.stdout.trim_ascii(), b"default" | b"open") {
                let _ = tx.send(action);
                ctx.request_repaint();
            }
        }
        Ok(Ok(_)) => {
            // Older libnotify versions do not understand --action.
            let _ = notification_command(&icon, &message, false).status().await;
        }
        _ => {}
    }
}

#[cfg(target_os = "macos")]
pub async fn notify(
    alert: Alert,
    host: String,
    action: String,
    tx: Sender<String>,
    ctx: eframe::egui::Context,
) {
    use std::{
        ffi::{c_char, CStr, CString},
        sync::OnceLock,
    };
    static BRIDGE: OnceLock<(Sender<String>, eframe::egui::Context)> = OnceLock::new();
    extern "C" fn clicked(value: *const c_char) {
        if let Some((tx, ctx)) = BRIDGE.get() {
            // The native delegate supplies a live, NUL-terminated identifier.
            let action = unsafe { CStr::from_ptr(value) }.to_string_lossy();
            let _ = tx.send(action.into_owned());
            ctx.request_repaint();
        }
    }
    extern "C" {
        fn mux_notify(
            body: *const c_char,
            action: *const c_char,
            callback: extern "C" fn(*const c_char),
        ) -> i32;
    }
    let _ = BRIDGE.set((tx, ctx));
    let message = alert.desktop_message(&host);
    let (Ok(body), Ok(id)) = (CString::new(message.as_str()), CString::new(action)) else {
        return;
    };
    // Native code copies both strings before returning.
    if unsafe { mux_notify(body.as_ptr(), id.as_ptr(), clicked) } == 0 {
        // Standalone CLI builds lack the app bundle required by UserNotifications.
        let _ = tokio::process::Command::new("osascript")
            .args([
                "-e",
                "on run argv",
                "-e",
                r#"display notification (item 1 of argv) with title "MuxRoost""#,
                "-e",
                "end run",
            ])
            .arg(message)
            .status()
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_notifications_keep_the_owl_with_and_without_actions() {
        for (kind, icon) in [
            (Notice::Waiting, "muxroost-attention"),
            (Notice::Error, "muxroost-attention"),
            (Notice::Finished, "muxroost"),
        ] {
            for actions in [true, false] {
                let mut alert = Alert::from_pane(kind, &pane());
                alert.agent = "Agent";
                let cmd = notification_command(&alert.icon(), "test session", actions);
                let args: Vec<_> = cmd
                    .as_std()
                    .get_args()
                    .map(|arg| arg.to_str().unwrap())
                    .collect();
                assert!(args.windows(2).any(|pair| pair == ["--icon", icon]));
                assert!(args.contains(&"--app-name=MuxRoost"));
                assert!(args.contains(&"--hint=string:desktop-entry:muxroost"));
                assert_eq!(args.contains(&"--action=default=Open terminal"), actions);
                assert_eq!(args.contains(&"--action=open=Open terminal"), actions);
                assert!(args.ends_with(&["MuxRoost", "test session"]));
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn notification_icons_match_mini_agents_and_attention_state() {
        for agent in ["codex", "claude", "opencode", "nax"] {
            let mut p = pane();
            p.event = format!("waiting:{agent}-auto");
            for kind in [Notice::Waiting, Notice::Error, Notice::Finished] {
                let alert = Alert::from_pane(kind, &p);
                let suffix = if kind == Notice::Finished {
                    ""
                } else {
                    "-attention"
                };
                assert_eq!(alert.icon(), format!("muxroost-agent-{agent}{suffix}"));
            }
        }
    }

    #[test]
    fn desktop_message_limits_and_escapes_host_without_changing_history() {
        let alert = Alert::from_pane(Notice::Waiting, &pane());
        assert_eq!(
            alert.desktop_message("Mac <Mini> & Lab\n"),
            "Codex needs your input · test · Mac ‹Mini› ＆ Lab"
        );
        assert_eq!(alert.message(), "Codex needs your input · test");
        assert_eq!(notification_text(&"界".repeat(80)).chars().count(), 64);
    }

    fn pane() -> Pane {
        Pane {
            server: 9,
            started: 1,
            session: 1,
            window: 1,
            pane: 1,
            activity: 1,
            attached: false,
            title: "test".into(),
            command: "codex".into(),
            work: Default::default(),
            event: "working:1".into(),
        }
    }

    fn expected(kind: Notice) -> Option<Alert> {
        Some(Alert {
            kind,
            agent: "Codex",
            target: (9, 1, 1),
            session: "test".into(),
        })
    }

    #[test]
    fn update_text_is_one_whole_argument_on_each_system() {
        // Longer than an alert may be: the end of a path matters.
        let text = format!(
            "Its backup is at /a <b> & $(c) \"d\"{}/muxroost",
            "/e".repeat(60)
        );
        let last = |macos| {
            let command = update_notification(macos, &text);
            command
                .get_args()
                .last()
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned()
        };
        assert_eq!(last(true), text);
        // Some Linux desktops read markup in the body.
        let plain = text.replace('<', "‹").replace('>', "›").replace('&', "＆");
        assert_eq!(last(false), plain);
    }

    #[test]
    fn a_failed_reopen_is_announced_on_each_system() {
        let built = |macos| {
            let command = reopen_notification(macos);
            let mut words = vec![command.get_program().to_owned()];
            words.extend(command.get_args().map(std::ffi::OsStr::to_owned));
            words
        };
        assert_eq!(
            built(false),
            [
                "notify-send",
                "--app-name=MuxRoost",
                "--hint=string:desktop-entry:muxroost",
                "--icon",
                "muxroost",
                "MuxRoost",
                "The update is installed. Open MuxRoost again.",
            ]
        );
        assert_eq!(
            built(true),
            [
                "osascript",
                "-e",
                "on run argv",
                "-e",
                r#"display notification (item 1 of argv) with title "MuxRoost""#,
                "-e",
                "end run",
                "The update is installed. Open MuxRoost again.",
            ]
        );
    }

    #[test]
    fn hook_turns_use_numeric_targets_and_never_include_command_or_event_text() {
        for (source, label) in [
            ("codex", "Codex"),
            ("claude", "Claude Code"),
            ("opencode", "OpenCode"),
        ] {
            let mut alerts = Alerts::default();
            alerts.policy.finished = true;
            let mut p = pane();
            p.command = "private-command".into();
            p.title = "demo <qa>&\n".into();
            let mut poll = |event: &str, muted: &[u64], quiet: bool| {
                p.event = event.to_owned();
                alerts.update(
                    std::slice::from_ref(&p),
                    &muted.iter().copied().collect(),
                    quiet,
                )
            };
            assert_eq!(poll(&format!("idle:{source}-1"), &[], false), None);
            assert_eq!(poll(&format!("working:{source}-2"), &[], false), None);
            let waiting = format!("waiting:{source}-3");
            let alert = poll(&waiting, &[], false).unwrap();
            assert_eq!(
                alert.message(),
                format!("{label} needs your input · demo ‹qa›＆")
            );
            assert_eq!(alert.action(2, 5), "notice/2/5/9/1/1");
            assert_eq!(poll(&waiting, &[], false), None);
            assert_eq!(poll(&format!("working:{source}-4"), &[], false), None);
            let idle = format!("idle:{source}-5");
            assert_eq!(
                poll(&idle, &[], false).unwrap().message(),
                format!("{label} turn ended · demo ‹qa›＆")
            );
            assert_eq!(poll(&idle, &[], false), None);
            let error = format!("error:{source}-6");
            assert_eq!(poll(&error, &[1], false), None);
            assert_eq!(poll(&error, &[], false), None);
            let quiet = format!("error:{source}-7");
            assert_eq!(poll(&quiet, &[], true), None);
            assert_eq!(poll(&quiet, &[], false), None);
        }
    }

    #[test]
    fn cooled_error_cannot_hide_an_independent_completion() {
        let mut alerts = Alerts::default();
        alerts.policy.finished = true;
        let mut a = pane();
        let mut b = Pane {
            pane: 2,
            session: 2,
            event: "working:claude-1".into(),
            ..pane()
        };
        let mut poll =
            |a: &Pane, b: &Pane| alerts.update(&[a.clone(), b.clone()], &HashSet::new(), false);
        assert_eq!(poll(&a, &b), None);
        a.event = "error:codex-1".into();
        assert_eq!(poll(&a, &b), expected(Notice::Error));
        a.event = "error:codex-2".into();
        b.event = "idle:claude-2".into();
        let ended = poll(&a, &b).unwrap();
        assert_eq!(ended.message(), "Claude Code turn ended · test");
        assert_eq!(ended.target, (9, 1, 2));
        assert_eq!(poll(&a, &b), None);
    }

    #[test]
    fn an_agent_switch_does_not_end_the_new_agents_turn() {
        let mut alerts = Alerts::default();
        alerts.policy.finished = true;
        let mut p = pane();
        let mut poll = |event: &str| {
            p.event = event.into();
            alerts.update(std::slice::from_ref(&p), &HashSet::new(), false)
        };
        assert_eq!(poll("working:claude-1"), None);
        assert_eq!(poll("idle:codex-2"), None);
        assert_eq!(poll("working:codex-auto"), None);
        assert_eq!(poll("idle:codex-3"), expected(Notice::Finished));
    }

    #[test]
    fn linked_attention_targets_an_unmuted_session_only_once() {
        let mut alerts = Alerts::default();
        let mut rows = [
            pane(),
            Pane {
                session: 2,
                ..pane()
            },
        ];
        let muted = HashSet::from([1]);
        assert_eq!(alerts.update(&rows, &muted, false), None);
        for p in &mut rows {
            p.event = "waiting:opencode-33".into();
        }
        let alert = alerts.update(&rows, &muted, false).unwrap();
        assert_eq!(alert.target, (9, 1, 2));
        alerts.last = None;
        rows.reverse();
        assert_eq!(alerts.update(&rows, &HashSet::new(), false), None);
    }

    #[test]
    fn notification_target_uses_identity_instead_of_title() {
        let mut alerts = Alerts::default();
        let mut p = pane();
        alerts.update(&[p.clone()], &HashSet::new(), false);
        p.event = "waiting:2".into();
        p.title = "test/0/1".into();
        let alert = alerts.update(&[p], &HashSet::new(), false).unwrap();
        assert_eq!(alert.action(3, 4), "notice/3/4/9/1/1");
    }

    #[test]
    fn completion_waits_for_background_work_to_clear() {
        let mut alerts = Alerts::default();
        alerts.policy.finished = true;
        let mut p = pane();
        let mut poll = |event: &str| {
            p.event = event.into();
            alerts.update(std::slice::from_ref(&p), &HashSet::new(), false)
        };
        assert_eq!(poll("working:codex-auto"), None);
        assert_eq!(poll("background:codex-auto"), None);
        assert_eq!(poll("background:codex-auto"), None);
        assert_eq!(poll("idle:codex-auto"), expected(Notice::Finished));
        assert_eq!(poll("idle:codex-auto"), None);
    }

    #[test]
    fn notification_identifies_the_highest_priority_agent_and_session() {
        let mut alerts = Alerts::default();
        let mut first = pane();
        let mut second = pane();
        second.pane = 2;
        second.title = "build <main>".into();
        let muted = HashSet::new();
        assert!(alerts
            .update(&[first.clone(), second.clone()], &muted, false)
            .is_none());
        first.event = "waiting:codex-auto".into();
        second.event = "error:claude-auto".into();
        let alert = alerts.update(&[first, second], &muted, false).unwrap();
        assert_eq!(
            alert.message(),
            "Claude Code reported an error · build ‹main›"
        );
    }

    #[test]
    fn batch_return_to_shell_notifies_once() {
        let mut alerts = Alerts::default();
        alerts.policy.finished = true;
        let mut p = pane();
        p.event = "working:nax-run-auto".into();
        let mut poll = |p: &Pane| alerts.update(std::slice::from_ref(p), &HashSet::new(), false);
        assert_eq!(poll(&p), None);
        p.command = "zsh".into();
        p.event.clear();
        assert_eq!(poll(&p).unwrap().message(), "nax turn ended · test");
        assert_eq!(poll(&p), None);
    }

    #[test]
    fn simulated_error_to_idle_has_an_independent_turn_cooldown() {
        let mut alerts = Alerts::default();
        alerts.policy.finished = true;
        let mut p = pane();
        let mut push = |event: &str| {
            p.event = event.into();
            alerts.update(std::slice::from_ref(&p), &HashSet::new(), false)
        };
        assert_eq!(push("working:codex-1"), None);
        assert_eq!(push("waiting:codex-2"), expected(Notice::Waiting));
        assert_eq!(push("error:codex-3"), expected(Notice::Error));
        assert_eq!(push("idle:codex-4"), expected(Notice::Finished));
        assert_eq!(push("idle:codex-5"), None);
        assert_eq!(push("working:codex-6"), None);
        assert_eq!(push("idle:codex-7"), None);
        assert_eq!(push("error:codex-8"), None);
    }

    #[test]
    fn muted_events_and_restart_do_not_replay() {
        let mut alerts = Alerts::default();
        let mut p = pane();
        let empty = HashSet::new();
        assert_eq!(alerts.update(&[p.clone()], &empty, false), None);
        p.event = "waiting:1".into();
        assert_eq!(
            alerts.update(&[p.clone()], &HashSet::from([1]), false),
            None
        );
        assert_eq!(alerts.update(&[p.clone()], &empty, false), None);
        p.event = "idle:1".into();
        alerts.policy.finished = true;
        assert_eq!(
            alerts.update(&[p.clone(), p.clone()], &empty, false),
            expected(Notice::Finished)
        );
        p.event = "waiting:2".into();
        assert_eq!(
            alerts.update(&[p.clone()], &empty, false),
            expected(Notice::Waiting)
        );
        p.event = "error:2".into();
        assert_eq!(
            alerts.update(&[p.clone()], &empty, false),
            expected(Notice::Error)
        );
        p.event = "error:3".into();
        assert_eq!(alerts.update(&[p.clone()], &empty, false), None);
        alerts.last = None;
        p.event = "waiting:4".into();
        assert_eq!(alerts.update(&[p.clone()], &empty, true), None);
        assert_eq!(alerts.update(&[p.clone()], &empty, false), None);
        alerts.policy.errors = false;
        p.event = "error:5".into();
        assert_eq!(alerts.update(&[p.clone()], &empty, false), None);
        p.started = 2;
        p.event = "done:3".into();
        assert_eq!(alerts.update(&[p], &empty, false), None);
    }
}
