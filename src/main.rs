mod alerts;
mod connect;
mod dashboard;
mod preferences;
mod remote;
mod terminal;

use eframe::egui::{self, ViewportCommand as Win};
use preferences::Preferences;
use remote::{Config, Host, Pane};
use std::{
    collections::{HashMap, HashSet},
    sync::mpsc,
    time::{Duration, Instant},
};
use terminal::Tab;

struct Server {
    host: Host,
    panes: Vec<Pane>,
    status: String,
    details: String,
    alerts: alerts::Alerts,
    muted: HashSet<u64>,
    favorites: HashSet<u64>,
    changes: HashSet<u64>,
    last_seen: Option<Instant>,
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
            panes: vec![],
            status: "Connecting".into(),
            details: String::new(),
            next: Instant::now(),
            paused: false,
            busy: false,
            pending: None,
            generation: 0,
            failures: 0,
            alerts: Default::default(),
            muted: HashSet::new(),
            favorites: HashSet::new(),
            changes: HashSet::new(),
            last_seen: None,
        }
    }
    fn online(&self) -> bool {
        matches!(self.status.as_str(), "Online" | "No server")
    }
    fn reset(&mut self) {
        if let Some(handle) = self.pending.take() {
            handle.abort();
        }
        let generation = self.generation + 1;
        *self = Self::new(self.host.clone());
        self.generation = generation;
    }
    fn receive(&mut self, rows: Vec<Pane>, quiet: bool) {
        let old: HashMap<_, _> = self.panes.iter().map(|p| (p.window, p.activity)).collect();
        if let (Some(a), Some(b)) = (self.panes.first(), rows.first()) {
            if (a.server, a.started) != (b.server, b.started) {
                self.favorites.clear();
                self.muted.clear();
                self.changes.clear();
            } else {
                for p in &rows {
                    if old.get(&p.window).is_some_and(|v| *v != p.activity) {
                        self.changes.insert(p.window);
                    }
                }
            }
        }
        self.changes
            .retain(|window| rows.iter().any(|p| p.window == *window));
        self.muted
            .retain(|session| rows.iter().any(|p| p.session == *session));
        self.favorites
            .retain(|session| rows.iter().any(|p| p.session == *session));
        if self.alerts.update(&rows, &self.muted, quiet) {
            alerts::notify();
        }
        self.panes = rows;
        self.status = "Online".into();
        self.last_seen = Some(Instant::now());
        self.failures = 0;
    }
}

enum Task {
    Poll,
    Refresh,
    Create(Option<Pane>),
    NewSession(String),
}
struct Reply {
    id: usize,
    generation: u64,
    rows: Result<Vec<Pane>, String>,
    message: Option<String>,
}
struct Capture {
    token: u64,
    text: Result<String, String>,
}
struct Watch {
    id: usize,
    pane: Pane,
    snapshot: String,
    at: Option<Instant>,
    next: Instant,
    paused: bool,
    pending: Option<tokio::task::AbortHandle>,
    token: u64,
}
impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(job) = self.pending.take() {
            job.abort();
        }
    }
}
#[derive(Default)]
struct Form {
    alias: String,
    username: String,
    socket: String,
    path: String,
    local: bool,
    remember: bool,
}

struct App {
    runtime: tokio::runtime::Runtime,
    tx: mpsc::Sender<Reply>,
    rx: mpsc::Receiver<Reply>,
    capture_tx: mpsc::Sender<Capture>,
    capture_rx: mpsc::Receiver<Capture>,
    watch: Option<Watch>,
    serial: u64,
    servers: Vec<Server>,
    prefs: Preferences,
    filter: String,
    aliases: Vec<String>,
    form: Form,
    active_host: Option<usize>,
    adding: bool,
    settings: bool,
    focused_only: bool,
    text: String,
    mini: bool,
    restore_size: egui::Vec2,
    tabs: Vec<Tab>,
    selected: Option<usize>,
    create: Option<usize>,
    name: String,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (tx, rx) = mpsc::channel();
        let (capture_tx, capture_rx) = mpsc::channel();
        let mut prefs = Preferences::load(cc);
        let mut text = String::new();
        let config = std::env::args_os()
            .nth(1)
            .map(|path| {
                std::fs::read_to_string(path)
                    .ok()
                    .and_then(|s| toml::from_str::<Config>(&s).ok())
                    .unwrap_or_else(|| {
                        text = "Could not read the requested TOML configuration.".into();
                        Config::default()
                    })
            })
            .unwrap_or_default();
        if let Some(term) = config.terminal {
            prefs.terminal = term;
        }
        if prefs.pinned {
            cc.egui_ctx
                .send_viewport_cmd(Win::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        }
        let mut app = Self {
            runtime: tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .unwrap(),
            tx,
            rx,
            capture_tx,
            capture_rx,
            watch: None,
            serial: 0,
            servers: vec![],
            prefs,
            filter: String::new(),
            aliases: connect::aliases(),
            form: Default::default(),
            active_host: None,
            adding: true,
            settings: false,
            focused_only: false,
            text,
            mini: false,
            restore_size: egui::vec2(980., 700.),
            tabs: vec![],
            selected: None,
            create: None,
            name: String::new(),
        };
        for h in config.hosts {
            app.add(h, false);
        }
        app
    }

    fn add(&mut self, mut host: Host, save: bool) {
        if host
            .tmux_path
            .as_deref()
            .is_some_and(|p| !remote::valid_tmux_path(p))
        {
            self.text =
                "Enter an absolute path ending in /tmux, without spaces or shell syntax.".into();
            return;
        }
        if !host.local() {
            host.alias = match remote::parse_destination(&host.alias, "") {
                Ok(alias) => alias,
                Err(e) => {
                    self.text = e;
                    return;
                }
            };
        }
        if host.socket.as_deref().is_some_and(|s| !remote::valid(s)) {
            self.text = "Use a tmux socket name such as work or leave it blank.".into();
            return;
        }
        let id = if let Some(id) = self
            .servers
            .iter()
            .position(|s| s.host.alias == host.alias && s.host.socket == host.socket)
        {
            let server = &mut self.servers[id];
            if server.busy {
                self.text = "A request is still running for this host.".into();
                return;
            }
            if server.host != host && self.tabs.iter().any(|t| t.server_id == id) {
                self.text = "Detach this host’s terminals before changing its tmux path.".into();
                return;
            }
            server.reset();
            server.host = host.clone();
            id
        } else {
            self.servers.push(Server::new(host.clone()));
            self.servers.len() - 1
        };
        if save {
            self.prefs.remember(&host);
        }
        self.active_host = Some(id);
        self.filter.clear();
        self.focused_only = false;
        self.watch = None;
        self.adding = false;
        self.form = Default::default();
    }

    fn disconnect(&mut self, id: usize) {
        let s = &mut self.servers[id];
        s.reset();
        s.paused = true;
        s.status = "Disconnected".into();
        self.tabs.retain(|tab| tab.server_id != id);
        self.selected = None;
        self.text.clear();
        if self.watch.as_ref().is_some_and(|w| w.id == id) {
            self.watch = None;
        }
        if self.create == Some(id) {
            self.create = None;
        }
    }

    fn start(&mut self, id: usize, task: Task, ctx: &egui::Context) {
        let s = &mut self.servers[id];
        if s.busy {
            return;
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
        s.pending = Some(
            self.runtime
                .spawn(async move {
                    let outcome = match task {
                        Task::Poll | Task::Refresh => None,
                        Task::Create(Some(p)) => Some(h.window(&p).await),
                        Task::Create(None) => Some(h.run("new-session -d").await),
                        Task::NewSession(name) if remote::valid(&name) && !name.contains('.') => {
                            Some(h.run(&format!("new-session -d -s {name}")).await)
                        }
                        Task::NewSession(_) => Some(Err("Invalid session name".into())),
                    };
                    let message = outcome.and_then(|result| result.err()).map(|e| {
                        format!(
                            "Creation unconfirmed. Check the list before retrying. {}",
                            e.lines().next().unwrap_or("")
                        )
                    });
                    let rows = h.list().await;
                    let _ = tx.send(Reply {
                        id,
                        generation,
                        rows,
                        message,
                    });
                    ctx.request_repaint();
                })
                .abort_handle(),
        );
    }

    fn watch(&mut self, id: usize, pane: Pane) {
        self.servers[id].changes.remove(&pane.window);
        self.serial += 1;
        self.watch = Some(Watch {
            id,
            pane,
            snapshot: String::new(),
            at: None,
            next: Instant::now(),
            paused: false,
            pending: None,
            token: self.serial,
        });
    }
    fn capture(&mut self, ctx: &egui::Context) {
        let Some(w) = self.watch.as_mut() else { return };
        while let Ok(reply) = self.capture_rx.try_recv() {
            if reply.token != w.token {
                continue;
            }
            w.pending = None;
            if w.paused {
                continue;
            }
            match reply.text {
                Ok(text) => {
                    w.snapshot = text;
                    w.at = Some(Instant::now());
                }
                Err(e) => {
                    w.snapshot = format!("Preview unavailable. {}", e.lines().next().unwrap_or(""));
                    w.at = None;
                    w.paused = true;
                }
            }
            w.next = Instant::now() + Duration::from_secs(2);
        }
        if w.pending.is_some() || w.paused || w.next > Instant::now() {
            return;
        }
        self.servers[w.id].changes.remove(&w.pane.window);
        let h = self.servers[w.id].host.clone();
        let pane = w.pane.clone();
        let tx = self.capture_tx.clone();
        let token = w.token;
        let ctx = ctx.clone();
        w.pending = Some(
            self.runtime
                .spawn(async move {
                    let text = h.preview(&pane).await;
                    let _ = tx.send(Capture { token, text });
                    ctx.request_repaint();
                })
                .abort_handle(),
        );
    }

    fn sync(&mut self, ctx: &egui::Context) {
        while let Ok(r) = self.rx.try_recv() {
            let s = &mut self.servers[r.id];
            if r.generation != s.generation {
                continue;
            }
            s.pending = None;
            s.busy = false;
            s.details.clear();
            match r.rows {
                Ok(rows) => s.receive(rows, self.prefs.quiet),
                Err(e) => {
                    let (reason, details) = e.split_once('\n').unwrap_or((e.as_str(), ""));
                    s.details = details.into();
                    s.status = reason.into();
                    s.paused = matches!(
                        reason,
                        "SSH authentication failed"
                            | "SSH host key unverified"
                            | "Remote tmux not found"
                            | "Unexpected inventory"
                            | "Cannot start ssh"
                    );
                    s.failures = if reason == "No server" {
                        0
                    } else {
                        (s.failures + 1).min(5)
                    };
                    s.panes.clear();
                    s.alerts = Default::default();
                    s.changes.clear();
                    s.muted.clear();
                    s.favorites.clear();
                }
            }
            if self
                .watch
                .as_ref()
                .is_some_and(|w| w.id == r.id && !s.panes.iter().any(|p| p.same(&w.pane)))
            {
                self.watch = None;
                self.text = "Preview closed because the target changed or disconnected.".into();
            }
            if let Some(m) = r.message {
                self.text = m;
            }
            let delay = if s.failures > 0 {
                (3u64 << s.failures).min(60)
            } else {
                self.prefs.interval
            };
            s.next = Instant::now()
                + Duration::from_secs(
                    if self.mini || ctx.input(|i| i.viewport().minimized == Some(true)) {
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
        if !self.mini
            && self.selected.is_none()
            && !self.settings
            && !self.adding
            && !ctx.input(|i| i.viewport().minimized == Some(true))
        {
            self.capture(ctx);
        }
    }
}

impl eframe::App for App {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "prefs-v1", &self.prefs);
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(500));
        self.sync(ctx);
        self.render(ctx);
    }
}
fn main() -> eframe::Result<()> {
    eframe::run_native(
        "MuxRoost",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([980., 700.])
                .with_active(false),
            ..Default::default()
        },
        Box::new(|cc| {
            dashboard::style(&cc.egui_ctx);
            Ok(Box::new(App::new(cc)))
        }),
    )
}
