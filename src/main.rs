mod alerts;
mod connect;
mod dashboard;
mod desktop;
mod empty;
mod find;
mod fonts;
mod lifecycle;
mod mini;
mod notice;
mod preferences;
mod preview;
mod remote;
mod sessions;
mod sidebar;
mod split;
mod terminal;
mod theme;
mod update;
mod workspace;

use dashboard::Scope;
use eframe::egui::{self, ViewportCommand as Win};
use preferences::{Preferences, SavedCreation, SavedKey};
use remote::{Config, Host, Pane};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::mpsc,
    time::{Duration, Instant, SystemTime},
};
use terminal::Tab;

// Also names the storage directory.
const APP_NAME: &str = "MuxRoost";

// A nonzero delay requests one egui frame and coalesces nearby replies.
const REPLY_DELAY: Duration = Duration::from_millis(32);

// A stuck notification service must not keep a closed app running.
const NOTIFY_LIMIT: Duration = Duration::from_secs(5);

// Presence snapshots the opt-in at dispatch. Keep it through disconnects
// and failed inventories, even when the worker never returns a reply.
struct ProtectedCreation {
    before: HashSet<sessions::Key>,
    returned: Option<sessions::Key>,
}

struct Server {
    creation: Option<ProtectedCreation>,
    host: Host,
    slot: usize,
    timers: HashMap<sessions::Key, (String, Instant)>,
    history: HashMap<sessions::Key, VecDeque<bool>>,
    panes: Vec<Pane>,
    inventory: std::cell::RefCell<Option<std::rc::Rc<sessions::Inventory>>>,
    status: String,
    details: String,
    alerts: alerts::Alerts,
    muted: HashSet<u64>,
    server_identity: Option<(u64, u64)>,
    favorites: HashSet<u64>,
    last_seen: Option<Instant>,
    // Set when the profile is forgotten, so its pins stay visible but unsaved.
    forgotten: bool,
    epoch: u64,
    generation: u64,
    failures: u32,
    paused: bool,
    busy: bool,
    next: Instant,
    pending: Option<tokio::task::AbortHandle>,
}

impl Server {
    fn new(host: Host) -> Self {
        Self {
            host,
            slot: 0,
            creation: None,
            timers: HashMap::new(),
            history: HashMap::new(),
            panes: vec![],
            inventory: Default::default(),
            status: "Connecting".into(),
            details: String::new(),
            next: Instant::now(),
            paused: false,
            busy: false,
            pending: None,
            epoch: 0,
            generation: 0,
            failures: 0,
            alerts: Default::default(),
            muted: HashSet::new(),
            server_identity: None,
            favorites: HashSet::new(),
            last_seen: None,
            forgotten: false,
        }
    }
    fn online(&self) -> bool {
        matches!(self.status.as_str(), "Online" | "No server")
    }
    // The last inventory outlives a failed poll for display only. Every
    // action still requires online().
    fn stale(&self) -> bool {
        !self.online() && !self.panes.is_empty()
    }
    // Pins and mutes belong to one tmux server process.
    fn adopt(&mut self, identity: Option<(u64, u64)>) {
        if self.server_identity != identity {
            self.favorites.clear();
            self.muted.clear();
            self.server_identity = identity;
        }
    }
    fn can_rename(&self, pane: &Pane, name: &str) -> bool {
        self.online()
            && !self.paused
            && !self.busy
            && self.creation.is_none()
            && remote::session_name(name)
            && !self.panes.iter().any(|p| p.title == name)
            && self.panes.iter().any(|p| {
                sessions::Key::of(self.slot, p) == sessions::Key::of(self.slot, pane)
                    && p.title == pane.title
            })
    }

    fn retry_status(&self, now: Instant) -> Option<String> {
        if self.online() || self.status == "Disconnected" || self.busy {
            return None;
        }
        if self.paused {
            return Some("Automatic retries paused".into());
        }
        if self.failures == 0 {
            return None;
        }
        if self.pending.is_some() || self.next <= now {
            return Some("Retrying…".into());
        }
        let seconds = self.next.duration_since(now).as_secs_f64().ceil() as u64;
        Some(format!("Retry in {seconds}s"))
    }

    fn reconcile_creation(&mut self) {
        // Explicit user acknowledgement only. Keep all existing locks.
        if self.online() && !self.busy && !self.paused {
            self.creation = None;
        }
    }
    fn reset(&mut self) {
        if let Some(handle) = self.pending.take() {
            handle.abort();
        }
        let epoch = self.epoch + 1;
        let generation = self.generation + 1;
        let slot = self.slot;
        let creation = self.creation.take();
        let forgotten = self.forgotten;
        *self = Self::new(self.host.clone());
        self.forgotten = forgotten;
        self.creation = creation;
        self.slot = slot;
        self.epoch = epoch;
        self.generation = generation;
    }
    fn receive(&mut self, rows: Vec<Pane>, quiet: bool) -> Option<alerts::Alert> {
        if !self.online() {
            // Nothing was observed during the outage. Start activity and
            // timers again instead of comparing across the gap.
            self.panes.clear();
            self.history.clear();
            self.timers.clear();
        }
        sessions::update_history(self.slot, &self.panes, &rows, &mut self.history);
        let identity = rows.first().map(|p| (p.server, p.started));
        self.adopt(identity);
        self.muted
            .retain(|session| rows.iter().any(|p| p.session == *session));
        self.favorites
            .retain(|session| rows.iter().any(|p| p.session == *session));
        let notice = self.alerts.update(&rows, &self.muted, quiet);
        self.inventory.get_mut().take();
        self.panes = rows;
        self.status = "Online".into();
        let now = Instant::now();
        self.last_seen = Some(now);
        self.failures = 0;
        self.timers = sessions::rows(self.slot, self, "")
            .into_iter()
            .map(|row| {
                let since = self
                    .timers
                    .get(&row.key)
                    .filter(|(state, _)| *state == row.state)
                    .map_or(now, |(_, since)| *since);
                (row.key, (row.state.clone(), since))
            })
            .collect();
        notice
    }
}

enum Task {
    Poll,
    Refresh,
    Create(Option<Pane>),
    NewSession(String),
    Kill(Pane),
    Rename(Pane, String),
}
struct Reply {
    created: Option<sessions::Key>,
    id: usize,
    generation: u64,
    rows: Result<Vec<Pane>, String>,
    message: Option<String>,
}
struct Capture {
    at: Instant,
    text: Result<String, String>,
}

// Only the current selection owns the receiver. Dropping it cancels the
// in-flight command or sleep, and late replies cannot reach another pane.
struct PreviewWorker {
    latest: tokio::sync::watch::Receiver<Option<Capture>>,
    job: tokio::task::AbortHandle,
}

impl Drop for PreviewWorker {
    fn drop(&mut self) {
        self.job.abort();
    }
}

fn publish_preview(tx: &tokio::sync::watch::Sender<Option<Capture>>, capture: Capture) -> bool {
    let changed = tx
        .borrow()
        .as_ref()
        .is_none_or(|prev| prev.text != capture.text);
    // Keep the timestamp fresh even if no frame is needed. Retain one sample.
    tx.send_replace(Some(capture));
    changed
}

struct Watch {
    id: usize,
    pane: Pane,
    snapshot: String,
    at: Option<Instant>,
    paused: bool,
    // The last capture failed. Keep its text and try again after a good poll.
    failed: bool,
    worker: Option<PreviewWorker>,
    token: u64,
}
#[derive(Default)]
struct Form {
    display_name: String,
    alias: String,
    username: String,
    socket: String,
    path: String,
    local: bool,
    port: String,
    group: String,
    original: Option<Host>,
}

struct App {
    bridge: Option<desktop::Bridge>,
    runtime: tokio::runtime::Runtime,
    polls: std::sync::Arc<tokio::sync::Semaphore>,
    tx: mpsc::Sender<Reply>,
    rx: mpsc::Receiver<Reply>,
    handoff_errors: (mpsc::Sender<()>, mpsc::Receiver<()>),
    // The desktop opener could not show a release page.
    page_errors: (mpsc::Sender<()>, mpsc::Receiver<()>),
    updates: update::Updater,
    watch: Option<Watch>,
    preview_key: Option<sessions::Key>,
    navigation: dashboard::Navigation,
    serial: u64,
    servers: Vec<Server>,
    prefs: Preferences,
    launch_terminal: Option<String>,
    filter: String,
    aliases: Vec<String>,
    form: Form,
    scope: Scope,
    adding: bool,
    host_drawer: bool,
    settings: bool,
    notice: notice::Notice,
    mini: Option<mini::Desktop>,
    dashboard_monitor: Option<egui::Vec2>,
    mini_position: Option<(egui::Pos2, egui::Vec2)>,
    focus_until: Option<Instant>,
    #[cfg(target_os = "macos")]
    joined_spaces: Option<bool>,
    first_frame: bool,
    last_tick: (Instant, SystemTime),
    tabs: HashMap<sessions::Key, Tab>,
    workspace: workspace::Workspace,
    terminal_layout: Option<dashboard::TerminalLayout>,
    visible_tab: Option<sessions::Key>,
    notifications: VecDeque<alerts::Entry>,
    dialog: Option<dashboard::Dialog>,
    confirmation: Option<lifecycle::Confirmation>,
    chooser_open: bool,
    expanded: bool,
    create: Option<usize>,
    name: String,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let prefs = Preferences::load(cc);
        let config = std::env::args_os()
            .nth(1)
            .map(|path| Config::read(std::path::Path::new(&path)))
            .transpose();
        let (config, text) = match config {
            Ok(config) => (config.unwrap_or_default(), String::new()),
            Err(why) => (Config::default(), format!("Launch file ignored. {why}")),
        };
        if prefs.pinned {
            cc.egui_ctx
                .send_viewport_cmd(Win::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        }
        let mut app = Self::empty(prefs, connect::aliases(), text);
        app.launch_terminal = config.terminal;
        app.startup(config.hosts);
        app.prepare_updates();
        app.bridge = Some(desktop::Bridge::new(&app.runtime, cc.egui_ctx.clone()));
        app
    }

    // `main` keeps the other end, and launches what an update leaves there.
    fn share_reopen(&mut self, reopen: &update::Reopen) {
        self.updates.reopen = reopen.clone();
    }

    // Without a home or a data directory there is no copy an update may replace.
    fn prepare_updates(&mut self) {
        // Made absolute now, before anything can change the directory. Should the
        // current directory be unknown, the arguments are kept as they are.
        let cwd = std::env::current_dir().unwrap_or_default();
        let args = std::env::args_os().skip(1);
        self.updates.args = update::install::absolute_args(args, &cwd);
        let absolute = |name| {
            std::env::var_os(name)
                .map(std::path::PathBuf::from)
                .filter(|path| path.is_absolute())
        };
        let (Some(home), Some(data), Ok(exe)) = (
            absolute("HOME"),
            eframe::storage_dir(APP_NAME),
            std::env::current_exe(),
        ) else {
            return;
        };
        let share = absolute("XDG_DATA_HOME");
        let places = update::install::Places { home, share, data };
        self.updates.find_installed(&exe, places);
    }

    fn update_tick(&mut self, ctx: &egui::Context) {
        self.updates.receive();
        // The restart question is asked in Settings. Left unanswered off screen,
        // it would hold back the automatic checks.
        if self.updates.phase == update::Phase::Confirm && !self.settings_shown() {
            self.updates.phase = update::Phase::Idle;
        }
        // A normal close saves preferences and stops the desktop bridge.
        if self.updates.schedule_restart() {
            ctx.send_viewport_cmd(Win::Close);
        }
        let (enabled, since_start) = (self.prefs.check_updates, self.updates.started.elapsed());
        let now = SystemTime::now();
        if self.updates.due(enabled, since_start, now) {
            self.updates.check(&self.runtime, ctx);
        }
        // An idle app must wake to check. The repaint clock can stop during
        // sleep, so a long wait is taken an hour at a time.
        if let Some(wait) = self.updates.wait(enabled, since_start, now) {
            ctx.request_repaint_after(wait.min(Duration::from_secs(60 * 60)));
        }
    }

    fn empty(prefs: Preferences, aliases: Vec<String>, text: String) -> Self {
        let mut notice = notice::Notice::default();
        notice.warn(text);
        let (tx, rx) = mpsc::channel();
        Self {
            bridge: None,
            polls: std::sync::Arc::new(tokio::sync::Semaphore::new(4)),
            runtime: tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .unwrap(),
            tx,
            rx,
            handoff_errors: mpsc::channel(),
            page_errors: mpsc::channel(),
            updates: Default::default(),
            watch: None,
            preview_key: None,
            navigation: Default::default(),
            serial: 0,
            servers: vec![],
            prefs,
            launch_terminal: None,
            filter: String::new(),
            aliases,
            form: Default::default(),
            scope: Scope::default(),
            adding: true,
            host_drawer: false,
            settings: false,
            notice,
            mini: None,
            dashboard_monitor: None,
            mini_position: None,
            focus_until: None,
            #[cfg(target_os = "macos")]
            joined_spaces: None,
            first_frame: true,
            last_tick: (Instant::now(), SystemTime::now()),
            tabs: HashMap::new(),
            workspace: workspace::Workspace::default(),
            terminal_layout: None,
            visible_tab: None,
            notifications: VecDeque::new(),
            dialog: None,
            confirmation: None,
            chooser_open: false,
            expanded: false,
            create: None,
            name: String::new(),
        }
    }

    fn startup(&mut self, configured: Vec<Host>) {
        // References alone never grant permission to connect or save a profile.
        let mut tabs = Vec::new();
        if self.prefs.restore_tabs {
            for tab in std::mem::take(&mut self.prefs.tabs) {
                if self.prefs.trusted(&tab.host) && !tabs.contains(&tab) {
                    tabs.push(tab);
                }
            }
        }
        self.prefs.tabs = tabs;
        let locks = std::mem::take(&mut self.prefs.locks);
        self.prefs.locks = self.prefs.allowed_records(locks);
        let pins = std::mem::take(&mut self.prefs.pins);
        self.prefs.pins = self.prefs.allowed_records(pins);
        let mutes = std::mem::take(&mut self.prefs.mutes);
        self.prefs.mutes = self.prefs.allowed_records(mutes);
        let creations = std::mem::take(&mut self.prefs.creations);
        self.prefs.creations = creations
            .into_iter()
            .filter_map(|mut r| {
                r.host = self.prefs.protection_host(&r.host)?;
                Some(r)
            })
            .collect();

        let local = self
            .prefs
            .tabs
            .iter()
            .chain(&self.prefs.locks)
            .map(|r| &r.host)
            .chain(self.prefs.creations.iter().map(|r| &r.host))
            .find(|h| h.local() && h.socket.is_none() && h.tmux_path.is_none())
            .cloned();
        let profiles = self.prefs.saved.clone();
        for (host, explicit) in configured
            .into_iter()
            .map(|h| (h, true))
            .chain(profiles.into_iter().chain(local).map(|h| (h, false)))
        {
            if lifecycle::startup(
                host.local(),
                explicit,
                self.prefs.saved.contains(&host),
                self.prefs.reconnect,
            ) && !self.servers.iter().any(|s| s.host.same_destination(&host))
            {
                self.add(host, false);
            }
        }
        self.scope = Scope::default();
    }

    fn forget(&mut self, host: &Host) {
        if let Some(id) = self
            .servers
            .iter()
            .position(|s| s.host.same_destination(host))
        {
            self.servers[id].forgotten = true;
            let w = &mut self.workspace;
            // A saved lock can still be awaiting the first good inventory.
            // Forget persistence without dropping protection in this workspace.
            w.protected.extend(
                self.prefs
                    .locks
                    .iter()
                    .filter(|saved| &saved.host == host)
                    .map(|saved| saved.key(id)),
            );
            w.forgotten_tabs
                .extend(w.order.iter().copied().filter(|k| k.host == id));
            w.forgotten_locks
                .extend(w.protected.iter().copied().filter(|k| k.host == id));
        }
        self.prefs.forget(host);
    }

    fn reference(&self, key: sessions::Key) -> SavedKey {
        SavedKey {
            host: self.servers[key.host].host.clone(),
            pid: key.pid,
            started: key.started,
            session: key.session,
        }
    }

    fn snapshot(&self) -> Preferences {
        // prefs.tabs holds the original ordered placeholders, including those
        // now activated. Only append new tabs. Pending locks survive offline saves.
        let mut prefs = self.prefs.clone();
        for id in 0..self.servers.len() {
            self.save_marks(id, &mut prefs);
        }
        prefs.expanded_on_launch = self.mini.as_ref().map(mini::Desktop::expanded);
        let w = &self.workspace;
        if prefs.restore_tabs {
            for &key in &w.order {
                if w.forgotten_tabs.contains(&key) {
                    continue;
                }
                let saved = self.reference(key);
                if prefs.trusted(&saved.host) && !prefs.tabs.contains(&saved) {
                    prefs.tabs.push(saved);
                }
            }
        } else {
            prefs.tabs.clear();
        }
        for &key in w.protected.difference(&w.forgotten_locks) {
            // Save the numeric restriction even before a replacement profile
            // responds. It grants no connection or attachment permission.
            let mut saved = self.reference(key);
            if let Some(host) = prefs.protection_host(&saved.host) {
                saved.host = host;
                if !prefs.locks.contains(&saved) {
                    prefs.locks.push(saved);
                }
            }
        }
        for server in &self.servers {
            if let Some(pending) = &server.creation {
                if let Some(host) = prefs.protection_host(&server.host) {
                    prefs.creations.push(SavedCreation {
                        host,
                        before: pending.before.iter().copied().map(Into::into).collect(),
                        returned: pending.returned.map(Into::into),
                    });
                }
            }
        }
        prefs
    }

    // Copy pins and mutes into preferences for hosts that may persist state.
    fn save_marks(&self, id: usize, prefs: &mut Preferences) {
        let s = &self.servers[id];
        let Some((pid, started)) = s.server_identity else {
            return;
        };
        if s.forgotten && !prefs.saved.contains(&s.host) {
            return;
        }
        let Some(host) = prefs.protection_host(&s.host) else {
            return;
        };
        for (marks, saved) in [
            (&s.favorites, &mut prefs.pins),
            (&s.muted, &mut prefs.mutes),
        ] {
            for &session in marks {
                let record = SavedKey {
                    host: host.clone(),
                    pid,
                    started,
                    session,
                };
                if !saved.contains(&record) {
                    saved.push(record);
                }
            }
        }
    }

    // Resetting a host drops its live marks. Hand them to preferences first.
    fn keep_marks(&mut self, id: usize) {
        let mut prefs = std::mem::take(&mut self.prefs);
        self.save_marks(id, &mut prefs);
        self.prefs = prefs;
    }

    fn add(&mut self, mut host: Host, save: bool) -> bool {
        if let Err(error) = host.validate() {
            self.notice.error(error);
            return false;
        }
        let id = if let Some(id) = self
            .servers
            .iter()
            .position(|s| s.host.same_destination(&host))
        {
            let server = &self.servers[id];
            if server.busy {
                self.notice
                    .warn("A request is still running for this host.");
                return false;
            }
            if server.host != host && self.tabs.keys().any(|key| key.host == id) {
                self.notice
                    .warn("Detach this host’s terminals before changing its tmux path.");
                return false;
            }
            // A different executable may reach the same server. Keep locks
            // until authoritative inventory identifies the surviving keys.
            if server.host != host {
                // A temporary override must leave the previous profile's locks
                // pending even when its inventory differs from the original.
                if !save && self.prefs.trusted(&server.host) {
                    for saved in self.snapshot().locks {
                        if saved.host == server.host && !self.prefs.locks.contains(&saved) {
                            self.prefs.locks.push(saved);
                        }
                    }
                }
            }
            if save {
                self.prefs.remember_host(&host);
            }
            self.keep_marks(id);
            let server = &mut self.servers[id];
            server.reset();
            server.host = host.clone();
            if self.create == Some(id) {
                self.create = None;
                self.name.clear();
            }
            id
        } else {
            let mut server = Server::new(host.clone());
            server.slot = self.servers.len();
            self.servers.push(server);
            self.servers.len() - 1
        };
        // Take the offline record into the live server before any request
        // can run, even when a configured path overrides the saved one.
        if let Some(index) = self
            .prefs
            .creations
            .iter()
            .position(|c| c.host.same_destination(&host))
        {
            let saved = self.prefs.creations.remove(index);
            self.servers[id].creation = Some(ProtectedCreation {
                before: saved
                    .before
                    .into_iter()
                    .map(|identity| identity.key(id))
                    .collect(),
                returned: saved.returned.map(|identity| identity.key(id)),
            });
        }
        if save {
            self.prefs.remember_host(&host);
        }
        self.scope = Scope::Host(id);
        self.filter.clear();
        self.watch = None;
        self.adding = false;
        self.form = Default::default();
        true
    }

    fn protected(&self, key: sessions::Key) -> bool {
        self.workspace.protected.contains(&key)
            || self.prefs.locks.iter().any(|saved| {
                self.servers[key.host].host.same_destination(&saved.host)
                    && saved.key(key.host) == key
            })
    }

    pub(crate) fn detach(&mut self, key: sessions::Key) {
        let saved = self.reference(key);
        self.prefs.tabs.retain(|r| r != &saved);
        self.workspace.detach(key);
        if let Some(mini) = &mut self.mini {
            mini.detach(key);
        }
        self.tabs.remove(&key);
    }

    fn disconnect(&mut self, id: usize) {
        self.keep_marks(id);
        let s = &mut self.servers[id];
        s.reset();
        s.paused = true;
        s.status = "Disconnected".into();
        self.prefs.tabs.retain(|r| r.host != s.host);
        for key in self.workspace.order.clone() {
            if key.host == id {
                self.detach(key);
            }
        }
        self.notice.clear();
        if self.watch.as_ref().is_some_and(|w| w.id == id) {
            self.watch = None;
        }
        if self.create == Some(id) {
            self.create = None;
            self.name.clear();
        }
    }

    fn start(&mut self, id: usize, task: Task, ctx: &egui::Context) {
        let s = &mut self.servers[id];
        if s.busy {
            return;
        }
        let creating = matches!(&task, Task::Create(None) | Task::NewSession(_));
        let expected = s.panes.first().map(|pane| (pane.server, pane.started));
        if creating && (s.paused || !s.online() || (expected.is_none() && s.status != "No server"))
        {
            self.notice
                .warn("Refresh this host before creating a session.");
            return;
        }
        if let Task::Create(Some(pane)) = &task {
            if s.paused || !s.online() || !s.panes.iter().any(|live| live.same(pane)) {
                self.notice
                    .warn("Refresh this host before creating a window.");
                return;
            }
        }
        if let Task::Rename(pane, name) = &task {
            if !s.can_rename(pane, name) {
                self.notice
                    .warn("Rename cancelled. Refresh the host and check the session name.");
                return;
            }
        }
        if s.creation.is_some() && !matches!(&task, Task::Poll | Task::Refresh) {
            return;
        }
        if creating && self.prefs.protect_new {
            s.creation = Some(ProtectedCreation {
                before: s.panes.iter().map(|p| sessions::Key::of(id, p)).collect(),
                returned: None,
            });
        }
        if let Some(job) = s.pending.take() {
            job.abort();
        }
        s.generation += 1;
        let generation = s.generation;
        s.busy = !matches!(&task, Task::Poll) || s.status == "Connecting";
        s.paused = false;
        let h = s.host.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let polls = self.polls.clone();
        s.pending = Some(
            self.runtime
                .spawn(async move {
                    // Only periodic polls queue. A manual request can abort a
                    // queued poll and starts immediately, even under load.
                    let _permit = if matches!(task, Task::Poll) {
                        Some(
                            polls
                                .acquire()
                                .await
                                .expect("app poll semaphore stays open"),
                        )
                    } else {
                        None
                    };
                    let operation = match &task {
                        Task::Kill(_) => "Kill",
                        Task::Rename(_, _) => "Rename",
                        _ => "Creation",
                    };
                    let outcome = match task {
                        Task::Rename(p, name) => h.rename_session(&p, &name).await.map(|_| None),
                        Task::Kill(p) => h.kill_session(&p).await.map(|_| None),
                        Task::Poll | Task::Refresh => Ok(None),
                        Task::Create(Some(p)) => h.window(&p).await.map(|_| None),
                        Task::Create(None) => h.create_session(id, None, expected).await.map(Some),
                        Task::NewSession(name) => {
                            h.create_session(id, Some(&name), expected).await.map(Some)
                        }
                    };
                    let (created, message) = match outcome {
                        Ok(key) => (key, None),
                        Err(error) => (
                            None,
                            Some(format!(
                                "{operation} unconfirmed. Check the list before retrying. {}",
                                error.lines().next().unwrap_or("")
                            )),
                        ),
                    };
                    // Even after a lost reply, only read inventory. Never replay a write.
                    let rows = h.list().await;
                    let _ = tx.send(Reply {
                        id,
                        generation,
                        created,
                        rows,
                        message,
                    });
                    ctx.request_repaint_after(REPLY_DELAY);
                })
                .abort_handle(),
        );
    }

    fn can_preview(&self, id: usize, pane: &Pane) -> bool {
        self.servers
            .get(id)
            .is_some_and(|s| s.online() && !s.paused && s.panes.iter().any(|p| p.same(pane)))
    }

    fn watch(&mut self, id: usize, pane: Pane) {
        if !self.can_preview(id, &pane) {
            self.watch = None;
            return;
        }
        self.serial += 1;
        self.watch = Some(Watch {
            id,
            pane,
            snapshot: String::new(),
            at: None,
            paused: false,
            failed: false,
            worker: None,
            token: self.serial,
        });
    }

    fn capture(&mut self) {
        if let Some(w) = &mut self.watch {
            let s = &self.servers[w.id];
            if s.stale() && s.panes.iter().any(|p| p.same(&w.pane)) {
                w.worker = None;
                return;
            }
        }
        if self
            .watch
            .as_ref()
            .is_some_and(|w| !self.can_preview(w.id, &w.pane))
        {
            self.watch = None;
            return;
        }
        let Some(w) = self.watch.as_mut() else { return };
        let Some(worker) = &mut w.worker else { return };
        let latest = worker.latest.borrow_and_update();
        if !latest.has_changed() {
            return;
        }
        let Some(reply) = latest.as_ref() else { return };
        match &reply.text {
            Ok(text) => {
                w.snapshot.clone_from(text);
                w.at = Some(reply.at);
                w.failed = false;
            }
            Err(_) if w.at.is_some() => w.failed = true,
            Err(e) => {
                w.snapshot = format!("Preview unavailable. {}", e.lines().next().unwrap_or(""));
                w.failed = true;
            }
        }
    }

    fn update_preview_worker(&mut self, ctx: &egui::Context, minimized: bool) {
        let visible = self.preview_visible(minimized);
        let Some(w) = self.watch.as_mut() else { return };
        if w.paused || !visible || self.servers[w.id].stale() {
            w.worker = None;
            return;
        }
        if w.worker.is_some() {
            return;
        }
        let host = self.servers[w.id].host.clone();
        let pane = w.pane.clone();
        let ctx = ctx.clone();
        let (tx, latest) = tokio::sync::watch::channel(None);
        let job = self
            .runtime
            .spawn(async move {
                loop {
                    let text = host.preview(&pane).await;
                    let failed = text.is_err();
                    if publish_preview(
                        &tx,
                        Capture {
                            text,
                            at: Instant::now(),
                        },
                    ) {
                        ctx.request_repaint_after(REPLY_DELAY);
                    }
                    if failed {
                        break;
                    }
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
            })
            .abort_handle();
        w.worker = Some(PreviewWorker { latest, job });
    }

    // On systems where Instant stops during suspend, a long sleep can leave
    // a full retry interval on the clock. Only bring forward idle inventory polls.
    fn check_resume(&mut self, now: Instant, wall: SystemTime) {
        let (previous, previous_wall) = std::mem::replace(&mut self.last_tick, (now, wall));
        let elapsed = now.saturating_duration_since(previous);
        let suspended = wall
            .duration_since(previous_wall)
            .unwrap_or_default()
            .saturating_sub(elapsed);
        if suspended >= Duration::from_secs(5) {
            for server in &mut self.servers {
                if !server.host.local()
                    && !server.paused
                    && !server.busy
                    && server.pending.is_none()
                {
                    server.next = now;
                }
            }
        }
    }

    fn sync(&mut self, ctx: &egui::Context) {
        self.check_resume(Instant::now(), SystemTime::now());
        if self.notice.is_empty() && self.handoff_errors.1.try_recv().is_ok() {
            self.notice.error(terminal::HANDOFF_ERROR);
        }
        if self.notice.is_empty() && self.page_errors.1.try_recv().is_ok() {
            self.notice.error("Could not open the release page");
        }
        while let Ok(r) = self.rx.try_recv() {
            let s = &mut self.servers[r.id];
            if r.generation != s.generation {
                continue;
            }
            s.pending = None;
            s.busy = false;
            s.details.clear();
            if let Some(pending) = &mut s.creation {
                pending.returned = r.created.or(pending.returned);
            }
            let mut message = r.message;
            let previous_identity = s.server_identity;
            match r.rows {
                Ok(rows) => {
                    for pane in &rows {
                        if let Some(tab) = self.tabs.get_mut(&sessions::Key::of(r.id, pane)) {
                            if tab.name != pane.title {
                                tab.name.clone_from(&pane.title);
                            }
                        }
                    }
                    let live: HashSet<_> =
                        rows.iter().map(|p| sessions::Key::of(r.id, p)).collect();
                    // Restore saved marks before alerts see this sample, so a
                    // muted session stays silent after a restart.
                    let slot = s.slot;
                    s.adopt(rows.first().map(|p| (p.server, p.started)));
                    for (saved, marks) in [
                        (&mut self.prefs.pins, &mut s.favorites),
                        (&mut self.prefs.mutes, &mut s.muted),
                    ] {
                        saved.retain(|r| {
                            if !s.host.same_destination(&r.host) {
                                return true;
                            }
                            if live.contains(&r.key(slot)) {
                                marks.insert(r.session);
                                return false;
                            }
                            // A temporary override may reach another server.
                            // It cannot invalidate the saved profile's marks.
                            r.host != s.host
                        });
                    }
                    self.workspace
                        .protected
                        .retain(|key| key.host != r.id || live.contains(key));
                    self.workspace
                        .forgotten_locks
                        .retain(|key| key.host != r.id || live.contains(key));
                    // Consume pending protection only after an authoritative reply.
                    // Subsequent unlocks must not be undone by the next poll.
                    let protected = &mut self.workspace.protected;
                    self.prefs.locks.retain(|saved| {
                        if !s.host.same_destination(&saved.host) {
                            return true;
                        }
                        let key = saved.key(r.id);
                        if live.contains(&key) {
                            protected.insert(key);
                        }
                        // A temporary override cannot invalidate a saved
                        // profile's locks. Explicit unlock clears both copies.
                        saved.host != s.host
                    });
                    if let Some(pending) = &mut s.creation {
                        self.workspace.protected.extend(
                            live.difference(&pending.before).copied().filter(|key| {
                                lifecycle::creation_lock(true, pending.returned, *key)
                            }),
                        );
                        if pending.returned.is_some_and(|key| live.contains(&key)) {
                            s.creation = None;
                        } else {
                            // Another actor can create sessions before a delayed
                            // command runs. No candidate proves which was ours.
                            if pending.returned.is_none() && !live.is_subset(&pending.before) {
                                message = Some(format!(
                                    "{} · Creation unconfirmed. Newly observed sessions were protected. Review this host before retrying.",
                                    s.host.label()
                                ));
                            }
                            pending.before = live;
                        }
                    }
                    s.alerts.policy = self.prefs.notifications;
                    let notification = s.receive(rows, self.prefs.quiet);
                    if let Some(w) = self.watch.as_mut().filter(|w| w.id == r.id && w.failed) {
                        w.failed = false;
                        w.worker = None;
                    }
                    for event in s.alerts.events.drain(..) {
                        self.notifications.push_front(alerts::Entry {
                            at: Instant::now(),
                            key: event.key(s.slot),
                            epoch: s.epoch,
                            message: event.message(),
                        });
                        self.notifications.truncate(alerts::HISTORY_LIMIT);
                    }
                    if let Some(alert) = notification {
                        if let Some(bridge) = &self.bridge {
                            let action = alert.action(s.slot, s.epoch);
                            self.runtime.spawn(alerts::notify(
                                alert,
                                self.prefs.notification_host(&s.host, s.slot),
                                action,
                                bridge.actions.clone(),
                                ctx.clone(),
                            ));
                        }
                    }
                }
                Err(e) => {
                    let (reason, details) = e.split_once('\n').unwrap_or((e.as_str(), ""));
                    s.details = details.into();
                    s.status = reason.into();
                    s.paused = matches!(
                        reason,
                        "SSH authentication failed"
                            | "SSH configuration error"
                            | "SSH host key unverified"
                            | "Remote tmux not found"
                            | "Local tmux not found"
                            | "Cannot start local shell"
                            | "Unexpected inventory"
                            | "Cannot start ssh"
                    );
                    s.failures = if reason == "No server" {
                        0
                    } else {
                        (s.failures + 1).min(5)
                    };
                    // A failed poll is not evidence that a session ended. Retain
                    // mutes and cooldowns, but baseline the first recovered sample.
                    // The last rows stay visible as stale until a poll succeeds.
                    s.alerts.reset_baseline();
                    s.timers.clear();
                    if reason == "No server" {
                        s.inventory.get_mut().take();
                        s.panes.clear();
                        s.history.clear();
                        s.server_identity = None;
                        s.muted.clear();
                        s.favorites.clear();
                    }
                }
            }
            // A draft opened for one tmux server must never be submitted
            // against its replacement, including a newly empty socket.
            if self.create == Some(r.id) && previous_identity != s.server_identity {
                self.create = None;
                self.name.clear();
                message.get_or_insert_with(|| {
                    format!(
                    "{} · The tmux server changed. Review the session list and reopen + Session.",
                    s.host.label()
                )
                });
            }
            if self
                .watch
                .as_ref()
                .is_some_and(|w| w.id == r.id && !s.panes.iter().any(|p| p.same(&w.pane)))
            {
                self.watch = None;
                self.notice
                    .warn("Preview closed because the target changed or disconnected.");
            }
            if let Some(m) = message {
                self.notice.warn(m);
            }
            let delay = if s.failures > 0 {
                (3u64 << s.failures).min(60)
            } else {
                self.prefs.interval
            };
            s.next = Instant::now()
                + Duration::from_secs(
                    if self.mini.is_some() || ctx.input(|i| i.viewport().minimized == Some(true)) {
                        delay.max(10)
                    } else {
                        delay
                    },
                );
        }
        for id in 0..self.servers.len() {
            let s = &self.servers[id];
            if s.pending.is_none() && !s.paused && s.next <= Instant::now() {
                self.start(id, Task::Poll, ctx);
            }
        }
        self.capture();
    }

    fn preview_visible(&self, minimized: bool) -> bool {
        self.mini.is_none()
            && self.workspace.primary.is_none()
            && !self.settings
            && !self.adding
            && !minimized
    }

    fn next_repaint(&self, now: Instant, minimized: bool) -> Duration {
        // Keep checking for sleep/resume and asynchronous launcher errors even
        // when all hosts are offline. Only the Mini list has elapsed-time labels.
        let mut delay = if !minimized && self.mini.as_ref().is_some_and(|m| m.terminal.is_none()) {
            Duration::from_secs(1)
        } else {
            Duration::from_secs(5)
        };
        for server in &self.servers {
            if !server.paused && server.pending.is_none() {
                delay = delay.min(server.next.saturating_duration_since(now));
            }
        }
        delay
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        self.navigation_input(ctx, input);
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        if self.mini.is_some() && self.prefs.pinned {
            [0.; 4]
        } else {
            egui::Rgba::from(theme::BG).to_array()
        }
    }
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "prefs-v1", &self.snapshot());
    }
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // eframe shows the native window after painting its first frame.
        // Frame timing is absent until then, even on additional layout passes.
        self.restore_after_paint(ctx, frame.info().cpu_usage.is_some());
        self.sync(ctx);
        // Not from render, so that view tests never reach the network.
        self.update_tick(ctx);
        self.retry_focus(ctx);
        self.desktop_update(ctx);
        self.render(ctx);
        #[cfg(target_os = "macos")]
        self.sync_spaces();
        // Rendering can select a new pane or reconnect a host. Schedule after
        // those changes. egui subtracts one predicted frame from delayed requests.
        let (minimized, frame_time) = ctx.input(|i| {
            (
                i.viewport().minimized == Some(true),
                Duration::from_secs_f32(i.predicted_dt),
            )
        });
        self.update_preview_worker(ctx, minimized);
        ctx.request_repaint_after(self.next_repaint(Instant::now(), minimized) + frame_time);
    }
}
// The builder hook runs after eframe has applied persisted window geometry.
// Avoid creating an oversized or already maximized transparent GL surface on
// Linux. Apply the saved geometry once the window has been mapped instead.
fn startup_viewport(
    mut viewport: egui::ViewportBuilder,
    pending: &std::cell::Cell<Option<([f32; 2], bool)>>,
) -> egui::ViewportBuilder {
    if viewport.fullscreen == Some(true) {
        return viewport;
    }
    let default = egui::vec2(980., 700.);
    let size = viewport.inner_size.unwrap_or(default);
    let maximized = viewport.maximized == Some(true);
    let initial = size.min(default);
    if maximized || size != initial {
        // The size recorded for a maximized window is its monitor-sized client
        // area. Keep a usable normal size for the next unmaximize.
        let normal = if maximized { initial } else { size };
        pending.set(Some(([normal.x, normal.y], maximized)));
        viewport = viewport.with_inner_size(initial).with_maximized(false);
    }
    viewport
}

impl App {
    fn restore_after_paint(&mut self, ctx: &egui::Context, painted: bool) {
        if !self.first_frame {
            return;
        }
        if !painted {
            ctx.request_repaint();
            return;
        }
        self.first_frame = false;
        if self.mini.is_none() {
            self.restore_dashboard(ctx);
            ctx.request_repaint();
        }
    }
}

fn main() -> eframe::Result<()> {
    let first = std::env::args_os().nth(1);
    // Answers without a display, so scripts can identify an installed binary.
    if first.as_ref().is_some_and(|arg| arg == "--version") {
        println!("muxroost {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if first.is_some_and(|arg| arg == "--desktop-bridge") {
        desktop::run_bridge();
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn mux_enable_key_repeat();
        }
        // SAFETY: called once on the main thread, before the window exists.
        unsafe { mux_enable_key_repeat() };
    }
    let pending = std::rc::Rc::new(std::cell::Cell::new(None));
    let window_geometry = pending.clone();
    let reopen = update::Reopen::default();
    let app_reopen = reopen.clone();
    let result = eframe::run_native(
        APP_NAME,
        eframe::NativeOptions {
            window_builder: cfg!(target_os = "linux").then(|| {
                Box::new(move |viewport| startup_viewport(viewport, &window_geometry))
                    as eframe::WindowBuilderHook
            }),
            // winit otherwise activates on every launch, even from a terminal.
            // launchd is the parent when Finder, the Dock or open starts the app.
            // Only a window created by an accessory application can later join
            // fullscreen Spaces. mux_join_spaces restores the Dock icon.
            #[cfg(target_os = "macos")]
            event_loop_builder: Some(Box::new(|builder| {
                use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
                builder
                    .with_activation_policy(ActivationPolicy::Accessory)
                    .with_activate_ignoring_other_apps(std::os::unix::process::parent_id() == 1);
            })),
            viewport: egui::ViewportBuilder::default()
                .with_icon(theme::window_icon())
                .with_transparent(true)
                .with_inner_size([980., 700.])
                .with_active(false),
            ..Default::default()
        },
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            fonts::install(&cc.egui_ctx);
            let mut app = App::new(cc);
            app.share_reopen(&app_reopen);
            // Closing in Mini preserves the previous dashboard geometry separately.
            app.prefs.expanded_on_launch = app.prefs.expanded_on_launch.or(pending.take());
            Ok(Box::new(app))
        }),
    );
    // eframe drops the app before returning, so nothing of this version is left running.
    match after_window(result, &reopen, update::install::launch) {
        Ok(result) => result,
        Err(why) => {
            eprintln!("The update is installed, but MuxRoost could not reopen: {why}");
            // It answers the user's own click, so quiet mode does not apply.
            let notification = alerts::reopen_notification(cfg!(target_os = "macos"));
            update::install::succeeds_within(notification, NOTIFY_LIMIT);
            std::process::exit(1);
        }
    }
}

// Launches the new version if an update left one to launch. `Ok` is how `main` ends,
// and `Err` is why the new version did not start.
fn after_window(
    result: eframe::Result<()>,
    reopen: &update::Reopen,
    launch: impl FnOnce(std::process::Command) -> std::io::Result<()>,
) -> std::io::Result<eframe::Result<()>> {
    let Some(command) = reopen.take() else {
        return Ok(result);
    };
    // The update is installed, so it starts even after an error. That is said first,
    // because on Linux a successful start never comes back.
    if let Err(why) = result {
        eprintln!("MuxRoost closed with an error: {why}");
    }
    launch(command).map(Ok)
}

#[cfg(test)]
mod sidebar_tests;
#[cfg(test)]
mod split_tests;
#[cfg(test)]
mod text_tests;
#[cfg(test)]
mod trust_tests;
#[cfg(test)]
mod view_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_host_uses_only_friendly_names() {
        let mut prefs = Preferences::default();
        let mut host = ssh_fixture("user@private.example").host;
        host.port = std::num::NonZeroU16::new(2222);
        host.socket = Some("private-socket".into());
        assert_eq!(prefs.notification_host(&host, 1), "Host 2");
        prefs.saved.push(host.clone());
        prefs.set_display_name(&host, "Mac Mini");
        assert_eq!(prefs.notification_host(&host, 1), "Mac Mini");
        assert_eq!(
            prefs.notification_host(&ssh_fixture(":local").host, 0),
            "This computer"
        );
    }

    fn ssh_fixture(alias: &str) -> Server {
        Server::new(Host {
            alias: alias.into(),
            socket: None,
            port: None,
            tmux_path: None,
        })
    }

    #[test]
    fn an_idle_app_checks_for_updates_when_due() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        // Nothing here may reach the network.
        app.updates.source.curl = "/missing/curl".into();
        let ctx = egui::Context::default();
        app.update_tick(&ctx);
        assert_eq!(app.updates.phase, update::Phase::Idle);
        app.updates.started -= Duration::from_secs(10);
        app.prefs.check_updates = false;
        app.update_tick(&ctx);
        assert_eq!(app.updates.phase, update::Phase::Idle);
        app.prefs.check_updates = true;
        app.update_tick(&ctx);
        assert_eq!(app.updates.phase, update::Phase::Checking);
    }

    #[test]
    fn manual_refresh_bypasses_queued_background_polls() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let mut server = ssh_fixture(":local");
        server.host.tmux_path =
            Some(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/history/tmux").into());
        server.status = "Online".into();
        app.servers.push(server);
        let gate = app.polls.clone();
        let _held = gate.try_acquire_many(4).unwrap();
        let ctx = egui::Context::default();
        app.start(0, Task::Poll, &ctx);
        assert!(app.rx.recv_timeout(Duration::from_millis(100)).is_err());
        app.start(0, Task::Refresh, &ctx);
        let reply = app.rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(reply.generation, app.servers[0].generation);
        assert_eq!(reply.rows.unwrap()[0].title, "renamed");
    }

    #[test]
    fn sleep_expires_only_idle_ssh_timers_without_replaying_actions() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let now = Instant::now();
        let wall = SystemTime::now();
        let later = now + Duration::from_secs(55);
        for alias in ["recover", "paused", "disconnected", "pending", ":local"] {
            let mut server = ssh_fixture(alias);
            server.next = later;
            app.servers.push(server);
        }
        app.servers[0].failures = 5;
        app.servers[1].paused = true;
        app.disconnect(2);
        app.servers[2].next = later;
        app.servers[3].pending = Some(
            app.runtime
                .spawn(std::future::pending::<()>())
                .abort_handle(),
        );
        app.last_tick = (now, wall);
        app.check_resume(now, wall - Duration::from_secs(10));
        assert!(app.servers.iter().all(|s| s.next == later));
        app.last_tick = (now, wall);
        app.check_resume(
            now + Duration::from_secs(10),
            wall + Duration::from_secs(10),
        );
        assert!(app.servers.iter().all(|s| s.next == later));
        app.check_resume(
            now + Duration::from_secs(10),
            wall + Duration::from_secs(310),
        );
        assert_eq!(app.servers[0].next, now + Duration::from_secs(10));
        assert!(app.servers[1..].iter().all(|s| s.next == later));
        assert_eq!(app.servers[0].failures, 5);
        assert!(app.servers[3].pending.is_some());
    }

    #[test]
    fn retries_are_isolated_capped_and_reset_by_inventory() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let ctx = egui::Context::default();
        let later = Instant::now() + Duration::from_secs(120);
        for alias in ["offline", "healthy", "untrusted"] {
            let mut server = ssh_fixture(alias);
            server.next = later;
            app.servers.push(server);
        }
        for reason in [
            "SSH host key unverified",
            "SSH authentication failed",
            "SSH configuration error",
        ] {
            app.tx
                .send(Reply {
                    id: 2,
                    generation: 0,
                    created: None,
                    rows: Err(reason.into()),
                    message: None,
                })
                .unwrap();
            app.sync(&ctx);
            assert!(app.servers[2].paused);
            assert_eq!(
                app.servers[2].retry_status(Instant::now()).as_deref(),
                Some("Automatic retries paused")
            );
        }
        for seconds in [6, 12, 24, 48, 60, 60] {
            let before = Instant::now();
            app.tx
                .send(Reply {
                    id: 0,
                    generation: 0,
                    created: None,
                    rows: Err("SSH timed out".into()),
                    message: None,
                })
                .unwrap();
            app.sync(&ctx);
            let server = &app.servers[0];
            let delay = Duration::from_secs(seconds);
            assert!(
                !server.paused
                    && server.next >= before + delay
                    && server.next <= Instant::now() + delay
            );
            assert_eq!(
                server.retry_status(server.next - delay),
                Some(format!("Retry in {seconds}s"))
            );
            assert_eq!(app.servers[1].next, later);
            assert!(app.servers[2].pending.is_none());
        }
        app.tx
            .send(Reply {
                id: 0,
                generation: 0,
                created: None,
                rows: Ok(vec![]),
                message: None,
            })
            .unwrap();
        app.sync(&ctx);
        assert_eq!(app.servers[0].failures, 0);
        assert!(app.servers[0].retry_status(Instant::now()).is_none());
    }

    #[test]
    fn maximize_only_after_the_first_painted_frame() {
        let pending = std::cell::Cell::new(None);
        let viewport = startup_viewport(
            egui::ViewportBuilder::default()
                .with_inner_size([2126., 1164.])
                .with_maximized(true)
                .with_transparent(true),
            &pending,
        );
        assert_eq!(viewport.maximized, Some(false));
        assert_eq!(viewport.transparent, Some(true));
        assert_eq!(viewport.inner_size, Some(egui::vec2(980., 700.)));
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.prefs.expanded_on_launch = pending.take();
        let ctx = egui::Context::default();
        for (painted, expected) in [(false, false), (false, false), (true, true), (true, false)] {
            let output = ctx.run(Default::default(), |ctx| {
                app.restore_after_paint(ctx, painted)
            });
            assert_eq!(
                output.viewport_output[&egui::ViewportId::ROOT]
                    .commands
                    .iter()
                    .any(|cmd| matches!(cmd, Win::Maximized(true))),
                expected
            );
        }
    }

    #[test]
    fn normal_and_fullscreen_launch_geometry() {
        let pending = std::cell::Cell::new(None);
        for (size, fullscreen) in [([820., 600.], false), ([1800., 1000.], true)] {
            let v = startup_viewport(
                egui::ViewportBuilder::default()
                    .with_inner_size(size)
                    .with_fullscreen(fullscreen),
                &pending,
            );
            assert_eq!(v.inner_size, Some(size.into()));
            assert_eq!(pending.take(), None);
        }
        let _ = startup_viewport(
            egui::ViewportBuilder::default().with_inner_size([1280., 800.]),
            &pending,
        );
        assert_eq!(pending.take(), Some(([1280., 800.], false)));
    }

    #[test]
    fn lost_creation_reply_only_refreshes_inventory() {
        use std::{fs, os::unix::fs::PermissionsExt};
        let root = std::env::temp_dir().join(format!("muxroost-write-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let executable = root.join("tmux");
        fs::write(
            &executable,
            r#"#!/bin/sh
dir=${0%/*}
if [ "$1" = -u ]; then shift; fi
echo "$1" >> "$dir/requests"
case "$1" in
    new-session) exit 0 ;; # committed, but no acknowledgement arrived
    list-panes) echo '/dev/pts/1|0|%3|bash||321 $0 @1 %3 10 20 0		bash	created' ;;
    *) exit 1 ;;
esac
"#,
        )
        .unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
        let ctx = egui::Context::default();
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.add(
            Host {
                alias: ":local".into(),
                socket: None,
                port: None,
                tmux_path: Some(executable.to_str().unwrap().into()),
            },
            false,
        );
        app.servers[0].status = "No server".into();
        // Off by default. Even without creation protection, never replay the write.
        for task in [Task::NewSession("created".into()), Task::Poll] {
            app.start(0, task, &ctx);
            let deadline = Instant::now() + Duration::from_secs(5);
            while app.servers[0].pending.is_some() {
                app.sync(&ctx);
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let requests = fs::read_to_string(root.join("requests")).unwrap();
        fs::remove_dir_all(root).unwrap();
        assert_eq!(requests, "new-session\nlist-panes\nlist-panes\n");
        assert!(app.notice.text().contains("Creation unconfirmed"));
        assert_eq!(app.servers[0].panes[0].title, "created");
        app.disconnect(0);
        app.start(0, Task::Create(None), &ctx);
        assert!(app.servers[0].pending.is_none());
    }

    #[test]
    fn failed_first_creation_requires_explicit_empty_socket_recovery() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.add(
            Host {
                alias: ":local".into(),
                port: None,
                socket: Some("fixture-empty-socket".into()),
                tmux_path: None,
            },
            false,
        );
        app.servers[0].creation = Some(ProtectedCreation {
            before: HashSet::new(),
            returned: None,
        });
        let ctx = egui::Context::default();
        for reason in ["SSH timed out", "No server"] {
            app.tx
                .send(Reply {
                    id: 0,
                    generation: app.servers[0].generation,
                    rows: Err(reason.into()),
                    message: None,
                    created: None,
                })
                .unwrap();
            app.sync(&ctx);
            assert!(app.servers[0].creation.is_some());
            app.servers[0].reconcile_creation();
            assert_eq!(app.servers[0].creation.is_none(), reason == "No server");
            assert!(app.servers[0].pending.is_none());
        }
    }

    #[test]
    fn interrupted_creation_survives_disconnect_and_failed_inventory() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.add(
            Host {
                alias: ":local".into(),
                port: None,
                socket: Some("fixture-lost-reply".into()),
                tmux_path: None,
            },
            false,
        );
        let pane = Pane {
            server: 42,
            started: 53,
            session: 4,
            window: 0,
            pane: 1,
            attached: false,
            activity: 0,
            title: "work".into(),
            command: "sh".into(),
            work: Default::default(),
            event: String::new(),
        };
        let old = sessions::Key::of(0, &pane);
        let first = sessions::Key { session: 5, ..old };
        let second = sessions::Key { session: 6, ..old };
        let other = sessions::Key { host: 1, ..old };
        app.workspace.protected.insert(other);
        app.servers[0].creation = Some(ProtectedCreation {
            before: HashSet::from([old]),
            returned: None,
        });
        let stale = app.servers[0].generation;
        app.disconnect(0);
        let generation = app.servers[0].generation;
        let ctx = egui::Context::default();
        app.tx
            .send(Reply {
                id: 0,
                generation: stale,
                rows: Ok(vec![pane.clone()]),
                message: None,
                created: Some(first),
            })
            .unwrap();
        app.tx
            .send(Reply {
                id: 0,
                generation,
                rows: Err("SSH timed out".into()),
                message: None,
                created: None,
            })
            .unwrap();
        app.sync(&ctx);
        assert!(app.servers[0].creation.is_some());
        app.servers[0].reconcile_creation();
        assert!(app.servers[0].creation.is_some());
        app.tx
            .send(Reply {
                id: 0,
                generation,
                rows: Ok(vec![pane.clone()]),
                message: None,
                created: None,
            })
            .unwrap();
        app.sync(&ctx);
        assert!(app.servers[0].creation.is_some());
        assert!(!app.workspace.protected.contains(&old));
        app.tx
            .send(Reply {
                id: 0,
                generation,
                rows: Ok(vec![
                    Pane {
                        session: 5,
                        ..pane.clone()
                    },
                    Pane {
                        session: 6,
                        ..pane.clone()
                    },
                    pane,
                ]),
                message: None,
                created: None,
            })
            .unwrap();
        app.sync(&ctx);
        assert!(app.servers[0].creation.is_some());
        assert!(app.workspace.protected.contains(&first));
        app.servers[0].reconcile_creation();
        assert!(app.servers[0].creation.is_none());
        assert_eq!(
            app.workspace.protected,
            HashSet::from([other, first, second])
        );
        assert!(app.notice.text().contains("Creation unconfirmed"));
    }

    #[test]
    fn temporary_tmux_path_preserves_original_saved_lock() {
        let host = Host {
            alias: ":local".into(),
            port: None,
            socket: Some("fixture-temporary-path".into()),
            tmux_path: None,
        };
        let saved = SavedKey {
            host: host.clone(),
            pid: 42,
            started: 53,
            session: 4,
        };
        let mut prefs = Preferences::default();
        prefs.remember(&host);
        prefs.locks.push(saved.clone());
        let inventory = |app: &mut App, started| {
            app.tx
                .send(Reply {
                    id: 0,
                    generation: app.servers[0].generation,
                    rows: Ok(vec![Pane {
                        server: 42,
                        started,
                        session: 4,
                        window: 0,
                        pane: 1,
                        attached: false,
                        activity: 0,
                        title: "work".into(),
                        command: "sh".into(),
                        work: Default::default(),
                        event: String::new(),
                    }]),
                    message: None,
                    created: None,
                })
                .unwrap();
            app.sync(&egui::Context::default());
        };
        let mut app = App::empty(prefs, vec![], String::new());
        app.startup(vec![]);
        inventory(&mut app, 53);
        assert!(app.prefs.locks.is_empty());
        assert!(app.workspace.protected.contains(&saved.key(0)));

        app.add(
            Host {
                tmux_path: Some("/usr/bin/tmux".into()),
                ..host.clone()
            },
            false,
        );
        assert!(app.snapshot().locks == [saved.clone()]);
        for started in [53, 54] {
            inventory(&mut app, started);
            assert!(app.snapshot().locks == [saved.clone()]);
        }
        let mut restarted = App::empty(app.snapshot(), vec![], String::new());
        restarted.startup(vec![]);
        assert!(restarted.servers[0].host == host);
        inventory(&mut restarted, 53);
        assert!(restarted.workspace.protected.contains(&saved.key(0)));
    }

    #[test]
    fn equivalent_tmux_path_preserves_detached_session_lock() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let mut host = Host {
            alias: ":local".into(),
            port: None,
            socket: Some("fixture-path-edit".into()),
            tmux_path: None,
        };
        app.add(host.clone(), true);
        let pane = Pane {
            server: 42,
            started: 53,
            session: 4,
            window: 0,
            pane: 1,
            attached: false,
            activity: 0,
            title: "work".into(),
            command: "sh".into(),
            work: Default::default(),
            event: String::new(),
        };
        let key = sessions::Key::of(0, &pane);
        app.servers[0].receive(vec![pane.clone()], true);
        app.workspace.open(key);
        app.workspace.protected.insert(key);
        app.detach(key);

        let epoch = app.servers[0].epoch;
        host.tmux_path = Some("/usr/bin/tmux".into());
        app.add(host, true);
        assert!(app.snapshot().locks == [app.reference(key)]);
        assert_eq!(app.servers.len(), 1);
        assert_ne!(app.servers[0].epoch, epoch);
        assert!(app.workspace.protected.contains(&key));

        // Inject inventory replies without starting any tmux processes.
        for (started, retained) in [(53, true), (54, false)] {
            app.tx
                .send(Reply {
                    id: 0,
                    generation: app.servers[0].generation,
                    rows: Ok(vec![Pane {
                        started,
                        ..pane.clone()
                    }]),
                    message: None,
                    created: None,
                })
                .unwrap();
            app.sync(&egui::Context::default());
            assert_eq!(app.workspace.protected.contains(&key), retained);
            assert_eq!(app.snapshot().locks.contains(&app.reference(key)), retained);
        }
    }
}
