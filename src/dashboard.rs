use super::*;
use egui::{vec2, Color32 as Color, Frame, RichText as Text, ScrollArea, Stroke, Ui};

use theme::{BG, CARD, DIM, EDGE, GOLD, MINT, RED};

use sessions::{Key, Row};

pub(crate) fn selection(current: Option<Key>, visible: &[Key]) -> Option<Key> {
    current
        .filter(|key| visible.contains(key))
        .or_else(|| visible.first().copied())
}

// Width breakpoints use the viewport, while cell widths use the actual panel.
fn columns(viewport: f32, width: f32) -> [f32; 5] {
    let extra = viewport > 720.;
    let host = viewport > 510.;
    let status = 86.;
    let flexible = (width - status).max(0.);
    let activity = if extra { 110. } else { 0. };
    let unit = (flexible - activity).max(0.) / if extra { 3.6 } else { 2.6 };
    let host = if host { unit } else { 0. };
    let command = if extra { unit } else { 0. };
    [
        flexible - activity - host - command,
        host,
        command,
        status,
        activity,
    ]
}

fn table_cells(
    ui: &mut Ui,
    prefs: &Preferences,
    row: Option<(&Row, &Server, bool)>,
    selected: bool,
) -> egui::Response {
    let viewport = ui.ctx().screen_rect().width();
    let width = (ui.available_width() - 88.).max(1.);
    let height = if row.is_none() { 36. } else { 54. };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), egui::Sense::click());
    let painter = ui.painter();
    let background = if selected {
        ui.visuals().selection.bg_fill
    } else if response.hovered() || row.is_none() {
        CARD
    } else {
        BG
    };
    painter.rect_filled(rect, 0, background);
    painter.hline(rect.x_range(), rect.bottom(), Stroke::new(1_f32, EDGE));
    if selected {
        painter.vline(rect.left() + 2., rect.y_range(), Stroke::new(3_f32, MINT));
    }
    let mut x = rect.left() + 10.;
    let y = rect.center().y;
    let mut cell = |text: &str, width: f32, color, size| {
        if width > 0. {
            let mut job = egui::text::LayoutJob::simple_singleline(
                text.to_owned(),
                egui::FontId::proportional(size),
                color,
            );
            job.wrap.max_width = (width - 10.).max(1.);
            job.wrap.max_rows = 1;
            job.wrap.overflow_character = Some('…');
            job.wrap.break_anywhere = true;
            let galley = painter.layout_job(job);
            painter.galley(egui::pos2(x, y - galley.size().y / 2.), galley, color);
            x += width;
        }
    };
    let widths = columns(viewport, width - 10.);
    let Some((row, server, protected)) = row else {
        for (name, width) in ["Session", "Host", "Command", "Status", "Activity"]
            .into_iter()
            .zip(widths)
        {
            cell(name, width, DIM, 12.);
        }
        return response;
    };
    let pane = &row.panes[0];
    let host = prefs.host_label(&server.host);
    let color = tone(&row.state);
    let title = if protected {
        format!("🔒 {}", pane.title)
    } else {
        pane.title.clone()
    };
    cell(&title, widths[0], theme::INK, 14.);
    cell(&host, widths[1], DIM, 13.);
    cell(&pane.command, widths[2], DIM, 13.);
    cell(&format!("● {}", row.state), widths[3], color, 13.);
    if widths[4] > 0. {
        if let Some(samples) = server.history.get(&row.key).filter(|s| !s.is_empty()) {
            for (i, changed) in samples.iter().rev().enumerate() {
                let h = if *changed { 9. } else { 1.5 };
                painter.vline(
                    rect.right() - 12. - i as f32 * 3.,
                    y - h..=y + h,
                    Stroke::new(2_f32, color),
                );
            }
        } else {
            cell("—", widths[4], DIM, 13.);
        }
    }
    let attached = if pane.attached {
        "Attached"
    } else {
        "Detached"
    };
    response.on_hover_text(format!(
        "{}\n{host} · {attached}\n{}",
        pane.title, pane.command
    ))
}

fn card() -> Frame {
    Frame::new()
        .inner_margin(12)
        .corner_radius(7)
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, EDGE))
}
fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(Text::new(text).color(BG).strong())
        .fill(MINT)
        .min_size(vec2(108., 36.))
}
fn field(ui: &mut Ui, label: &str, value: &mut String, placeholder: &str) -> bool {
    let title = ui.label(Text::new(label).strong());
    let r = Frame::new()
        .fill(BG)
        .stroke(Stroke::new(1.0_f32, EDGE))
        .corner_radius(7)
        .inner_margin(9)
        .show(ui, |ui| {
            let width = ui.available_width();
            ui.add(
                egui::TextEdit::singleline(value)
                    .desired_width(width)
                    .frame(false)
                    .hint_text(Text::new(placeholder).color(DIM)),
            )
        })
        .inner
        .labelled_by(title.id);
    r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}
fn toggle(set: &mut HashSet<u64>, id: u64) {
    if !set.remove(&id) {
        set.insert(id);
    }
}
fn age(time: Instant) -> String {
    let n = time.elapsed().as_secs();
    if n < 5 {
        "now".into()
    } else if n < 60 {
        format!("{n}s ago")
    } else {
        format!("{}m ago", n / 60)
    }
}
pub(crate) fn tone(state: &str) -> Color {
    match state {
        "Online" | "working" | "active" => MINT,
        "done" => Color::from_rgb(144, 186, 255),
        "waiting" | "No server" => GOLD,
        "Disconnected" | "idle" | "watching" | "quiet" | "unknown" | "" | "Connecting" => DIM,
        _ => RED,
    }
}
fn tab_status(key: Key, server: &Server, live: bool) -> &str {
    if !live {
        return "Disconnected";
    }
    server
        .panes
        .iter()
        .filter(|p| Key::of(server.slot, p) == key)
        .map(Pane::state)
        .filter(|state| !state.is_empty())
        .max_by_key(|state| sessions::priority(state))
        .unwrap_or_else(|| {
            if server.online() {
                sessions::activity(server, key)
            } else {
                &server.status
            }
        })
}

fn count(id: usize, s: &Server) -> usize {
    sessions::unique_panes(&sessions::rows(id, s, ""))
}
fn attention(id: usize, s: &Server) -> usize {
    sessions::rows(id, s, "")
        .iter()
        .filter(|row| row.needs)
        .count()
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub(crate) enum Scope {
    #[default]
    All,
    Attention,
    Pinned,
    Host(usize),
}

impl Scope {
    pub(crate) fn includes(self, host: usize, pinned: bool, needs: bool) -> bool {
        match self {
            Self::All => true,
            Self::Attention => needs,
            Self::Pinned => pinned,
            Self::Host(id) => id == host,
        }
    }

    fn host(self) -> Option<usize> {
        match self {
            Self::Host(id) => Some(id),
            _ => None,
        }
    }

    fn can_clear(self, filter: &str) -> bool {
        self != Self::All || !filter.trim().is_empty()
    }

    fn count(self, id: usize, s: &Server) -> usize {
        sessions::rows(id, s, "")
            .iter()
            .filter(|row| self.includes(id, row.pinned, row.needs))
            .count()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct TerminalLayout {
    primary: Key,
    secondary: Option<Key>,
    area: egui::Rect,
    stacked: bool,
}

fn terminal_id() -> egui::Id {
    egui::Id::new("terminal-input")
}

pub(crate) fn other_keyboard_focus(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.focused().is_some_and(|id| id != terminal_id()))
}

// A focusable, non-interactive owner keeps keyboard navigation keys in
// the PTY without intercepting pointer events from pane widgets.
pub(crate) fn terminal_focus(ui: &mut Ui, area: egui::Rect, overlay: bool) -> bool {
    let id = terminal_id();
    if overlay {
        ui.memory_mut(|m| m.surrender_focus(id));
        return false;
    }
    ui.interact(area, id, egui::Sense::focusable_noninteractive());
    if ui.memory(|m| m.focused().is_none()) {
        ui.memory_mut(|m| m.request_focus(id));
        // egui installs the lock only after a frame of continuous focus.
        ui.ctx().request_repaint();
    }
    ui.memory_mut(|m| {
        m.set_focus_lock_filter(
            id,
            egui::EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            },
        );
        m.has_focus(id)
    })
}

impl TerminalLayout {
    fn input_target(
        self,
        workspace: &mut workspace::Workspace,
        before: Option<Key>,
        overlay: bool,
        mut suppress_input: bool,
        events: &[egui::Event],
    ) -> Option<Key> {
        if overlay {
            return None;
        }
        // Resolve every press before either client can inspect this frame's events.
        for event in events {
            if let egui::Event::PointerButton {
                pos, pressed: true, ..
            } = event
            {
                if let Some((key, _)) = self.panes().find(|(_, rect)| rect.contains(*pos)) {
                    suppress_input |= workspace.focus != Some(key);
                    workspace.focus = Some(key);
                }
            }
        }
        workspace.input_target(before, suppress_input)
    }

    fn panes(self) -> impl Iterator<Item = (Key, egui::Rect)> {
        let mut first = self.area;
        let second = self.secondary.map(|key| {
            let mut other = self.area;
            let center = self.area.center();
            if self.stacked {
                first.max.y = center.y - 4.;
                other.min.y = center.y + 4.;
            } else {
                first.max.x = center.x - 4.;
                other.min.x = center.x + 4.;
            }
            (key, other)
        });
        std::iter::once((self.primary, first)).chain(second)
    }
}

impl Form {
    fn from_host(host: &Host, prefs: &Preferences) -> Self {
        let (username, alias) = host.alias.split_once('@').unwrap_or(("", &host.alias));
        Self {
            alias: if host.local() {
                String::new()
            } else {
                alias.into()
            },
            username: username.into(),
            port: host.port.map(|p| p.to_string()).unwrap_or_default(),
            display_name: prefs.display_name(host).unwrap_or_default().into(),
            group: prefs.group(host).into(),
            local: host.local(),
            socket: host.socket.clone().unwrap_or_default(),
            path: host.tmux_path.clone().unwrap_or_default(),
            original: Some(host.clone()),
        }
    }

    fn host(&self) -> Result<Host, String> {
        let opt = |v: &str| (!v.trim().is_empty()).then(|| v.trim().to_owned());
        let port = self.port.trim();
        let mut host = Host {
            alias: if self.local {
                ":local".into()
            } else {
                remote::parse_destination(&self.alias, &self.username)?
            },
            port: if self.local || port.is_empty() {
                None
            } else {
                Some(
                    port.parse()
                        .map_err(|_| "Enter an SSH port from 1 to 65535 or leave it blank.")?,
                )
            },
            socket: opt(&self.socket),
            tmux_path: opt(&self.path),
        };
        host.validate()?;
        Ok(host)
    }
}

impl App {
    fn edit_profile(&mut self, host: &Host) {
        self.home(None);
        self.adding = true;
        self.form = Form::from_host(host, &self.prefs);
    }

    fn submit_profile(&mut self, host: Host, save: bool, connect: bool) {
        if save {
            self.prefs.remember_host(&host);
            self.prefs.set_display_name(&host, &self.form.display_name);
            self.prefs.set_group(&host, self.form.group.trim().into());
        }
        let current = self.servers.iter().position(|s| s.host == host);
        if connect && !current.is_some_and(|id| self.servers[id].online()) {
            self.text.clear();
            self.add(host, false);
        } else {
            self.home(current);
            self.form = Form::default();
            if save {
                self.text = format!("Saved {}", self.prefs.host_label(&host));
            }
        }
    }

    pub(crate) fn home(&mut self, id: Option<usize>) {
        self.scope = id.map_or(Scope::All, Scope::Host);
        self.host_drawer = false;
        self.adding = false;
        self.settings = false;
        self.workspace.dashboard();
        self.create = None;
        self.text.clear();
        self.filter.clear();
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        for (scope, label) in [
            (Scope::All, "All sessions"),
            (Scope::Attention, "Needs attention"),
            (Scope::Pinned, "Pinned"),
        ] {
            let count: usize = self
                .servers
                .iter()
                .enumerate()
                .map(|(id, s)| scope.count(id, s))
                .sum();
            if ui
                .selectable_label(
                    self.scope == scope && !self.adding && !self.settings,
                    format!("{label} · {count}"),
                )
                .clicked()
            {
                self.home(None);
                self.scope = scope;
            }
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label(Text::new("HOSTS").small().strong().color(DIM));
            if ui.button("+ Add host").clicked() {
                self.home(None);
                self.watch = None;
                self.adding = true;
                self.form = Form::default();
                self.aliases = connect::aliases();
            }
        });
        ui.separator();
        let mut choose = None;
        for (id, s) in self.servers.iter().enumerate() {
            ui.push_id(id, |ui| {
                if ui
                    .selectable_label(
                        self.scope == Scope::Host(id) && !self.adding && !self.settings,
                        format!(
                            "{} · {}",
                            self.prefs.host_label(&s.host),
                            Scope::Host(id).count(id, s)
                        ),
                    )
                    .on_hover_text(s.host.label())
                    .clicked()
                {
                    choose = Some(id);
                }
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        tone(&s.status),
                        if s.status == "No server" {
                            "Empty"
                        } else {
                            &s.status
                        },
                    );
                    if s.online() {
                        ui.label(format!("{} panes", count(id, s)));
                    }
                    if attention(id, s) > 0 {
                        ui.colored_label(GOLD, format!("{} alerts", attention(id, s)));
                    }
                });
                ui.add_space(5.);
            });
        }
        if let Some(id) = choose {
            self.home(Some(id));
        }
        if !self.prefs.saved.is_empty() {
            ui.separator();
            ui.label(Text::new("SAVED").small().strong().color(DIM));
            self.saved_list(ui);
        }
        ui.separator();
        ui.checkbox(&mut self.prefs.quiet, "Quiet mode");
        if ui.button("Settings").clicked() {
            self.workspace.dashboard();
            self.settings = true;
            self.host_drawer = false;
        }
        if ui.button("Quit").clicked() {
            ui.ctx().send_viewport_cmd(Win::Close);
        }
    }

    fn connect_form(&mut self, ui: &mut Ui) {
        ui.set_max_width(ui.available_width().min(620.));
        card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.heading(if self.form.original.is_some() {"Edit host"} else {"Add host"});
                ui.selectable_value(&mut self.form.local, false, "SSH");
                ui.selectable_value(&mut self.form.local, true, "Local");
            });
            field(ui, "Display name (optional)", &mut self.form.display_name, "e.g. Build server");
            let mut enter = false;
            if !self.form.local {
                if !self.aliases.is_empty() {
                    egui::ComboBox::from_id_salt("ssh_alias")
                        .selected_text("Saved SSH aliases")
                        .show_ui(ui, |ui| {
                            for name in &self.aliases {
                                if ui
                                    .selectable_value(
                                        &mut self.form.alias,
                                        name.clone(),
                                        name.as_str(),
                                    )
                                    .clicked()
                                {
                                    self.form.username.clear();
                                    self.form.port.clear();
                                }
                            }
                        });
                }
                enter |= field(
                    ui,
                    "Host",
                    &mut self.form.alias,
                    "Hostname, IP address or SSH alias",
                );
                enter |= field(
                    ui,
                    "Username",
                    &mut self.form.username,
                    "Optional — use SSH config if blank",
                );
                enter |= field(ui, "Port (optional)", &mut self.form.port, "Use SSH config or 22");
            } else {
                ui.label(
                    "Monitor tmux on this computer. Local terminals run as your current account.",
                );
            }
            field(ui, "Group", &mut self.form.group, "Type a group name or leave blank for Ungrouped");
            let groups = self.prefs.grouped_saved();
            if groups.keys().any(|g| !g.is_empty()) {
                ui.horizontal_wrapped(|ui| {
                    ui.weak("Existing groups");
                    for name in groups.keys().copied().filter(|g| !g.is_empty()) {
                        if ui.selectable_label(self.form.group.trim() == name, name).clicked() {
                            self.form.group = name.into();
                        }
                    }
                });
            }
            ui.collapsing("Socket and tmux path", |ui| {
                field(
                    ui,
                    "Socket name",
                    &mut self.form.socket,
                    "Optional tmux -L name",
                );
                field(
                    ui,
                    "Executable",
                    &mut self.form.path,
                    "Optional absolute path to tmux",
                );
            });
            let target = self.form.host();
            let mut save = false;
            let mut connect = false;
            let editing = self.form.original.is_some();
            let changed = target.as_ref().is_ok_and(|host| self.form.original.as_ref().is_some_and(|old| !old.same_destination(host)));
            if changed {
                ui.weak("Changing the destination saves a separate profile. The original stays available.");
            }
            ui.horizontal_wrapped(|ui| {
                let valid = target.is_ok();
                save = ui.add_enabled(valid, primary(if changed {"Save as new"} else {"Save host"})).clicked();
                if ui.add_enabled(valid, egui::Button::new("Save and connect")).clicked() {
                    save = true;
                    connect = true;
                }
                connect |= ui.add_enabled(valid, egui::Button::new("Connect once")).on_hover_text("Connect without saving changes").clicked();
                if (editing || !self.servers.is_empty()) && ui.button("Cancel").clicked() {
                    save = false;
                    connect = false;
                    enter = false;
                    self.form = Form::default();
                    self.home(None);
                }
            });
            match target {
                Ok(host) => {
                    ui.colored_label(MINT, host.label());
                    if enter { if editing {save = true;} else {connect = true;} }
                    if save || connect { self.submit_profile(host, save, connect); }
                }
                Err(e) if self.form.local || !self.form.alias.is_empty() => {ui.colored_label(RED,e);}
                _ => {}
            }
        });
        ui.add_space(5.);
        ui.colored_label(DIM,"SSH uses your system configuration. Verify the host in a terminal first. No passwords are saved.");
        if self.servers.is_empty() && !self.prefs.saved.is_empty() {
            ui.separator();
            self.saved_list(ui);
        }
    }

    fn saved_list(&mut self, ui: &mut Ui) {
        let mut selected = None;
        for (group, hosts) in self.prefs.grouped_saved() {
            let name = if group.is_empty() { "Ungrouped" } else { group };
            egui::CollapsingHeader::new(format!("{name} ({})", hosts.len()))
                .id_salt(("saved-group", group))
                .default_open(true)
                .show(ui, |ui| {
                    for host in hosts {
                        if ui
                            .button(self.prefs.host_label(host))
                            .on_hover_text(format!("Open or connect to {}", host.label()))
                            .clicked()
                        {
                            selected = Some(host.clone());
                        }
                    }
                });
        }
        if let Some(host) = selected {
            if let Some(id) = self
                .servers
                .iter()
                .position(|s| s.host == host && s.online())
            {
                self.home(Some(id));
            } else {
                self.home(None);
                self.add(host, false);
            }
        }
    }

    fn settings(&mut self, ui: &mut Ui) {
        ui.heading("Settings");
        ui.label(format!(
            "MuxRoost {}   ·   {}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS
        ));
        ui.separator();
        ui.checkbox(&mut self.prefs.quiet, "Quiet mode");
        ui.colored_label(
            DIM,
            "Keep attention badges visible and suppress desktop notifications.",
        );
        ui.add(
            egui::Slider::new(&mut self.prefs.mini_opacity, 60..=100)
                .suffix("%")
                .text("Pinned Mini opacity"),
        );
        ui.weak(format!(
            "Mini / Expand  {}     Pin / Unpin  {}     Open Mini terminal  {}+1–9",
            mini::MINI_KEYS,
            mini::PIN_KEYS,
            mini::OPEN_MOD
        ));
        ui.checkbox(&mut self.prefs.restore_tabs, "Restore open tabs on startup");
        ui.checkbox(
            &mut self.prefs.reconnect,
            "Reconnect saved SSH profiles on startup",
        );
        ui.colored_label(DIM, "Only saved profiles and the default local host retain tabs and protection. Locks survive with tab restore off. No terminal contents or input are saved.");
        ui.weak(
            "Startup configuration always connects. Restored terminals wait for you to open them.",
        );
        ui.checkbox(
            &mut self.prefs.protect_new,
            "Protect new sessions from being killed in MuxRoost",
        );
        ui.add(
            egui::Slider::new(&mut self.prefs.interval, 2..=30).text("Refresh interval (seconds)"),
        );
        ui.add(
            egui::Slider::new(&mut self.prefs.font_size, 11.0..=24.0).text("Terminal text size"),
        );
        if cfg!(target_os = "linux") {
            field(
                ui,
                "External terminal",
                &mut self.prefs.terminal,
                "Executable supporting -e",
            );
        }
        ui.separator();
        ui.heading("Saved profiles");
        ui.colored_label(
            DIM,
            "Forgetting a profile keeps its running sessions intact.",
        );
        ui.weak("Use the same group name for related hosts. Clear it to ungroup. Changes save automatically.");
        for host in self.prefs.saved.clone() {
            ui.push_id(host.label(), |ui| {
                ui.horizontal_wrapped(|ui| {
                    if let Some(name) = self.prefs.display_name(&host) {
                        ui.strong(name);
                    }
                    ui.label(host.label());
                    let mut group = self.prefs.group(&host).to_owned();
                    ui.label("Group");
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut group)
                                .hint_text("Ungrouped")
                                .char_limit(48)
                                .desired_width(150.),
                        )
                        .changed()
                    {
                        self.prefs.set_group(&host, group);
                    }
                    if ui.button("Edit host").clicked() {
                        self.edit_profile(&host);
                    }
                    if ui.button("Forget").clicked() {
                        self.forget(&host);
                    }
                })
            });
        }
        if ui.button("Back to sessions").clicked() {
            self.settings = false;
        }
    }

    pub(crate) fn open_tab(&mut self, id: usize, pane: &Pane, ctx: &egui::Context) {
        self.attach_tab(id, pane, ctx, false);
    }

    pub(crate) fn ensure_terminal(
        &mut self,
        id: usize,
        pane: &Pane,
        ctx: &egui::Context,
    ) -> Option<Key> {
        let key = Key::of(id, pane);
        if !self.tabs.get_mut(&key).is_some_and(Tab::live) {
            let Some(tab) = Tab::open(
                pane.title.clone(),
                &self.servers[id].host,
                pane,
                ctx.clone(),
            ) else {
                self.text = "Cannot start terminal.".into();
                return None;
            };
            self.tabs.insert(key, tab);
        }
        Some(key)
    }

    fn attach_tab(&mut self, id: usize, pane: &Pane, ctx: &egui::Context, split: bool) {
        let Some(key) = self.ensure_terminal(id, pane, ctx) else {
            self.workspace.dashboard();
            return;
        };
        if split {
            self.workspace.split(key);
        } else {
            self.workspace.open(key);
        }
        self.settings = false;
        self.host_drawer = false;
    }

    fn terminal_chooser(&mut self, ui: &mut Ui, split: bool) {
        let menu = ui.menu_button(if split { "Split" } else { "+" }, |ui| {
            ui.set_max_width(280.);
            ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                let mut selected = None;
                let mut empty = true;
                for (id, server) in self.servers.iter().enumerate() {
                    if !server.online() {
                        continue;
                    }
                    for row in sessions::rows(id, server, "") {
                        if split && Some(row.key) == self.workspace.primary {
                            continue;
                        }
                        empty = false;
                        let pane = &row.panes[0];
                        if ui
                            .button(format!(
                                "{} / {}",
                                self.prefs.host_label(&server.host),
                                pane.title
                            ))
                            .clicked()
                        {
                            selected = Some((id, pane.clone()));
                        }
                    }
                }
                if empty {
                    ui.weak("No sessions available");
                }
                if let Some((id, pane)) = selected {
                    ui.close_menu();
                    self.attach_tab(id, &pane, ui.ctx(), split);
                }
            });
        });
        self.chooser_open |= menu.inner.is_some();
        menu.response.on_hover_text(if split {
            "Split with…"
        } else {
            "Open terminal"
        });
    }

    fn tab_strip(&mut self, ui: &mut Ui, wide: bool) {
        ui.horizontal(|ui| {
            if ui
                .selectable_label(
                    self.workspace.primary.is_none() && !self.settings,
                    "Dashboard",
                )
                .clicked()
            {
                self.workspace.dashboard();
                self.settings = false;
                self.host_drawer = false;
            }
            if wide && self.workspace.primary.is_some() {
                ui.toggle_value(&mut self.expanded, "Expand workspace");
            }
            self.terminal_chooser(ui, false);
            if let Some(primary) = self.workspace.primary {
                self.terminal_chooser(ui, true);
                if self.workspace.secondary.is_some() && ui.button("Single pane").clicked() {
                    self.workspace.open(primary);
                }
            }
            let mut connect = None;
            let mut dismiss = None;
            let mut activate = None;
            let mut select = None;
            let mut detach = None;
            let reveal = self.workspace.focus != self.visible_tab;
            self.visible_tab = self.workspace.focus;
            ScrollArea::horizontal()
                .id_salt("terminal-tabs")
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let mut remaining = self.workspace.order.clone();
                        let mut strip = Vec::new();
                        for saved in &self.prefs.tabs {
                            let key = self
                                .servers
                                .iter()
                                .position(|s| s.host == saved.host)
                                .map(|id| saved.key(id));
                            if let Some(key) = key.filter(|k| remaining.contains(k)) {
                                remaining.retain(|k| *k != key);
                                strip.push(Ok(key));
                            } else {
                                strip.push(Err((saved, key)));
                            }
                        }
                        strip.extend(remaining.into_iter().map(Ok));
                        for item in strip {
                            let key = match item {
                                Ok(key) => key,
                                Err((saved, key)) => {
                                    let name = format!(
                                        "{} / ${}",
                                        self.prefs.host_label(&saved.host),
                                        saved.session
                                    );
                                    if let Some((key, pane)) = key.and_then(|k| {
                                        self.servers[k.host]
                                            .panes
                                            .iter()
                                            .find(|p| {
                                                lifecycle::matches_session(
                                                    saved,
                                                    &self.servers[k.host].host,
                                                    p,
                                                )
                                            })
                                            .map(|p| (k, p))
                                    }) {
                                        if ui
                                            .button(format!("Open {name}"))
                                            .on_hover_text(&pane.title)
                                            .clicked()
                                        {
                                            activate = Some((key.host, pane.clone()));
                                        }
                                    } else if key.is_some_and(|k| self.servers[k.host].online()) {
                                        ui.weak(format!("{name} · Unavailable"));
                                    } else {
                                        let ready = key.is_none_or(|k| !self.servers[k.host].busy);
                                        if ui
                                            .add_enabled(
                                                ready,
                                                egui::Button::new(format!("Connect {name}")),
                                            )
                                            .clicked()
                                        {
                                            connect = Some(saved.host.clone());
                                        }
                                    }
                                    if ui
                                        .button("×")
                                        .on_hover_text(format!("Dismiss {name}"))
                                        .clicked()
                                    {
                                        dismiss = Some(saved.clone());
                                    }
                                    continue;
                                }
                            };
                            let Some(tab) = self.tabs.get_mut(&key) else {
                                continue;
                            };
                            let host = self.prefs.host_label(&self.servers[key.host].host);
                            let status = tab_status(key, &self.servers[key.host], tab.live());
                            let (dot, _) =
                                ui.allocate_exact_size(vec2(9., 9.), egui::Sense::hover());
                            ui.painter().circle_filled(dot.center(), 4., tone(status));
                            if ui
                                .selectable_label(self.workspace.focus == Some(key), &tab.name)
                                .on_hover_text(format!("{host} / {} · {status}", tab.name))
                                .clicked()
                            {
                                select = Some(key);
                            }
                            let label = format!("Detach {host} / {}", tab.name);
                            let close = ui.button("×").on_hover_text(&label);
                            close.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::WidgetType::Button,
                                    ui.is_enabled(),
                                    &label,
                                )
                            });
                            if reveal && self.workspace.focus == Some(key) {
                                ui.scroll_to_rect(dot.union(close.rect), None);
                            }
                            if close.clicked() {
                                detach = Some(key);
                            }
                        }
                    });
                });
            if let Some(host) = connect {
                self.add(host, false);
            }
            if let Some(saved) = dismiss {
                self.prefs.tabs.retain(|r| r != &saved);
            }
            if let Some((id, pane)) = activate {
                self.open_tab(id, &pane, ui.ctx());
            }
            if let Some(key) = select {
                self.workspace.open(key);
                self.settings = false;
                self.host_drawer = false;
            }
            if let Some(key) = detach {
                self.detach(key);
            }
        });
    }

    fn preview(&mut self, ui: &mut Ui, row: &Row) {
        let id = row.key.host;
        let mut index = self
            .watch
            .as_ref()
            .filter(|watch| watch.id == id)
            .and_then(|watch| row.panes.iter().position(|pane| pane.same(&watch.pane)))
            .unwrap_or(0);
        let host = self.prefs.host_label(&self.servers[id].host);
        ui.horizontal_wrapped(|ui| {
            ui.add_sized(
                [ui.available_width().min(260.), 36.],
                egui::Label::new(Text::new(&row.panes[index].title).strong()).truncate(),
            )
            .on_hover_text(format!("{} / {}", host, row.panes[index].title));
            let label = |pane: &Pane| format!("@{}  %{}", pane.window, pane.pane);
            egui::ComboBox::from_id_salt(("panes", row.key))
                .selected_text(label(&row.panes[index]))
                .show_ui(ui, |ui| {
                    for (i, pane) in row.panes.iter().enumerate() {
                        ui.selectable_value(&mut index, i, label(pane))
                            .on_hover_text(&pane.command);
                    }
                })
                .response
                .on_hover_text("Select window and pane");
        });
        let pane = &row.panes[index];
        if !self
            .watch
            .as_ref()
            .is_some_and(|w| w.id == id && pane.same(&w.pane))
        {
            self.watch(id, pane.clone());
        }
        let Some(w) = self.watch.as_mut() else { return };
        let mut open = false;
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(
                if w.paused { GOLD } else { MINT },
                if w.paused { "PAUSED" } else { "● LIVE" },
            );
            if let Some(t) = w.at {
                ui.label(age(t));
            }
            if ui
                .button(if w.paused { "Resume" } else { "Pause" })
                .clicked()
            {
                w.paused = !w.paused;
                w.next = Instant::now();
            }
            if ui.button("Copy output").clicked() {
                ui.ctx().copy_text(w.snapshot.clone());
            }
            if ui.button("External").clicked()
                && terminal::external(&self.servers[id].host, pane, &self.prefs.terminal).is_err()
            {
                self.text = "Check the external terminal in Settings or use Copy attach.".into();
            }
            open = ui.add(primary("Open here")).clicked();
        });
        Frame::new()
            .fill(Color::from_rgb(11, 14, 18))
            .inner_margin(8)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ScrollArea::both()
                    .id_salt(("preview", w.token))
                    .max_height(210.)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        let text = if w.at.is_none() && w.snapshot.is_empty() {
                            "Reading pane…"
                        } else {
                            w.snapshot.as_str()
                        };
                        ui.add(egui::Label::new(Text::new(text).monospace()).selectable(true));
                    });
            });
        if open {
            self.open_tab(id, pane, ui.ctx());
        }
    }

    fn live_pane(&self, key: Key) -> Option<&Pane> {
        let s = self.servers.get(key.host)?;
        s.panes.iter().find(|p| Key::of(s.slot, p) == key)
    }

    fn kill_target(&self, confirmed: Option<Key>) -> Option<Pane> {
        let key = confirmed?;
        let s = &self.servers[key.host];
        let pane = self.live_pane(key)?;
        lifecycle::allowed(
            confirmed,
            Key::of(s.slot, pane),
            self.protected(key),
            s.online() && !s.paused && !s.busy && s.creation.is_none(),
        )
        .then(|| pane.clone())
    }

    fn session_actions(&mut self, ui: &mut Ui, key: Key) {
        let menu = ui.menu_button("•••", |ui| {
            ui.spacing_mut().item_spacing.y = 3.;
            let id = key.host;
            let protected = self.protected(key);
            let can_kill = self.kill_target(Some(key)).is_some();
            if let Some(pane) = self.live_pane(key).cloned() {
                let s = &mut self.servers[id];
                let muted = s.muted.contains(&key.session);
                if ui.button(if muted { "Unmute" } else { "Mute" }).clicked() {
                    toggle(&mut s.muted, key.session);
                    ui.close_menu();
                }
                if ui.button("Copy attach").clicked() {
                    ui.ctx().copy_text(terminal::command(&s.host, &pane));
                    ui.close_menu();
                }
                let label = if protected {
                    "Remove protection"
                } else {
                    "Protect session"
                };
                if ui
                    .add_enabled(!s.busy, egui::Button::new(label))
                    .on_hover_text("Blocks killing this session through MuxRoost only")
                    .clicked()
                {
                    if protected {
                        self.workspace.forgotten_locks.remove(&key);
                        self.workspace.protected.remove(&key);
                        self.prefs.locks.retain(|saved| {
                            !s.host.same_destination(&saved.host) || saved.key(id) != key
                        });
                    } else {
                        self.workspace.protected.insert(key);
                    }
                    ui.close_menu();
                }
                if ui
                    .add_enabled(!s.busy, egui::Button::new("+ Window"))
                    .clicked()
                {
                    self.start(id, Task::Create(Some(pane)), ui.ctx());
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui
                .add_enabled(
                    self.tabs.contains_key(&key),
                    egui::Button::new("Detach tab"),
                )
                .clicked()
            {
                self.detach(key);
                ui.close_menu();
            }
            if ui.button("Disconnect host").clicked() {
                self.disconnect(id);
                ui.close_menu();
            }
            ui.separator();
            let label = if protected {
                "Kill session · Protected"
            } else {
                "Kill session…"
            };
            if ui
                .add_enabled(can_kill, egui::Button::new(Text::new(label).color(RED)))
                .clicked()
            {
                self.confirmation = Some(lifecycle::Confirmation {
                    key,
                    epoch: self.servers[id].epoch,
                });
                ui.close_menu();
            }
        });
        self.chooser_open |= menu.inner.is_some();
        menu.response.on_hover_text("Session actions");
    }

    fn confirm_kill(&mut self, ctx: &egui::Context, opening: bool) {
        let Some(request) = self.confirmation else {
            return;
        };
        let key = request.key;
        let server = &self.servers[key.host];
        let Some(pane) = self
            .kill_target(Some(key))
            .filter(|_| server.epoch == request.epoch)
        else {
            self.confirmation = None;
            self.text = "Kill cancelled because the target is no longer available.".into();
            return;
        };
        let mut cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut affirmative = false;
        let response = egui::Modal::new(egui::Id::new("kill-session")).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 64.).clamp(180., 360.));
            ui.heading("Kill session?");
            ui.label(format!("Host · {}", server.host.endpoint()));
            ui.label(format!(
                "Socket · {}",
                server.host.socket.as_deref().unwrap_or("default")
            ));
            ui.label(format!("Session ${} · {}", key.session, pane.title));
            ui.colored_label(
                RED,
                "This can stop running jobs and lose unsaved work for everyone attached.",
            );
            ui.horizontal_wrapped(|ui| {
                let button = ui.button("Cancel");
                if opening {
                    button.request_focus();
                }
                cancel |= button.clicked();
                affirmative = ui.button(Text::new("Kill session").color(RED)).clicked();
            });
        });
        cancel |= response.should_close();
        if cancel || affirmative {
            self.confirmation = None;
            let confirmed = request.confirm(
                affirmative && !cancel && !opening,
                self.servers[key.host].epoch,
            );
            if let Some(pane) = self.kill_target(confirmed) {
                self.start(key.host, Task::Kill(pane), ctx);
            }
        }
    }

    fn session_table(&mut self, ui: &mut Ui) {
        let query = self.filter.trim().to_lowercase();
        let mut rows: Vec<_> = self
            .servers
            .iter()
            .enumerate()
            .flat_map(|(id, server)| {
                let named = self
                    .prefs
                    .display_name(&server.host)
                    .is_some_and(|name| name.to_lowercase().contains(&query));
                sessions::rows(id, server, if named { "" } else { &query })
            })
            .filter(|row| self.scope.includes(row.key.host, row.pinned, row.needs))
            .collect();
        rows.sort_by_key(|row| !row.pinned);
        let keys: Vec<_> = rows.iter().map(|row| row.key).collect();
        self.preview_key = selection(self.preview_key, &keys);
        if rows.is_empty() {
            self.watch = None;
            ui.horizontal_wrapped(|ui| {
                ui.label("No matching sessions");
                if self.scope.can_clear(&self.filter) && ui.button("Show all sessions").clicked() {
                    self.home(None);
                }
            });
            return;
        }
        let mut open = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(4., 0.);
            ui.spacing_mut().button_padding.x = 8.;
            ui.horizontal(|ui| {
                table_cells(ui, &self.prefs, None, false);
            });
            ScrollArea::vertical()
                .id_salt("sessions")
                .max_height((ui.ctx().screen_rect().height() * 0.36).clamp(112., 432.))
                .show_rows(ui, 54., rows.len(), |ui, range| {
                    for row in &rows[range] {
                        let key = row.key;
                        let pane = &row.panes[0];
                        ui.push_id(key, |ui| {
                            ui.horizontal(|ui| {
                                let protected = self.protected(key);
                                let response = table_cells(
                                    ui,
                                    &self.prefs,
                                    Some((row, &self.servers[key.host], protected)),
                                    self.preview_key == Some(key),
                                );
                                if response.clicked() {
                                    self.preview_key = Some(key);
                                }
                                if response.double_clicked() {
                                    open = Some((key.host, pane));
                                }
                                let star = if row.pinned {
                                    Text::new("★").color(GOLD)
                                } else {
                                    Text::new("☆").color(DIM)
                                };
                                if ui
                                    .add_sized([36., 36.], egui::Button::new(star).frame(false))
                                    .on_hover_text(if row.pinned {
                                        "Unpin session"
                                    } else {
                                        "Pin session"
                                    })
                                    .clicked()
                                {
                                    toggle(&mut self.servers[key.host].favorites, key.session);
                                }
                                self.session_actions(ui, key);
                            })
                        });
                    }
                });
        });
        if let Some((id, pane)) = open {
            self.open_tab(id, pane, ui.ctx());
        } else if let Some(row) = rows.iter().find(|r| Some(r.key) == self.preview_key) {
            self.preview(ui, row);
        }
    }

    fn dashboard(&mut self, ui: &mut Ui) {
        if self.settings {
            self.settings(ui);
            return;
        }
        if !self.text.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(GOLD, &self.text);
                if ui.button("Dismiss").clicked() {
                    self.text.clear();
                }
            });
        }
        if self.adding || self.servers.is_empty() {
            self.connect_form(ui);
            return;
        }
        let shortcut = !self.host_drawer
            && self.create.is_none()
            && !ui.ctx().wants_keyboard_input()
            && !ui.memory(|m| m.any_popup_open())
            && ui.input_mut(|input| {
                if input.consume_key(egui::Modifiers::NONE, egui::Key::Slash) {
                    input
                        .events
                        .retain(|event| !matches!(event, egui::Event::Text(t) if t == "/"));
                    true
                } else {
                    false
                }
            });
        ui.horizontal_wrapped(|ui| {
            let search = ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Search sessions and commands    /")
                    .desired_width(250.),
            );
            if shortcut {
                search.request_focus();
            }
            if !self.filter.is_empty() && ui.button("Clear").clicked() {
                self.filter.clear();
            }
        });
        let mut task = None;
        let mut disconnect = None;
        let mut edit = false;
        let mut reconcile = false;
        if let Some(id) = self.scope.host() {
            let s = &self.servers[id];
            ui.push_id(id,|ui|{
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui|{
                    ui.heading(self.prefs.host_label(&s.host));
                    if self.prefs.display_name(&s.host).is_some() {ui.weak(s.host.label());}
                    edit = ui.button(if self.prefs.saved.contains(&s.host) {"Edit host"} else {"Save host…"}).clicked();
                    let state=if s.status=="No server"{"No sessions"}else{&s.status};
                    ui.colored_label(tone(&s.status),state);
                    if s.busy{ui.spinner();}
                    if let Some(at)=s.last_seen{ui.colored_label(DIM,format!("Last sync {}",age(at)));}
                });
                if s.creation.is_some() && !s.busy {
                    ui.colored_label(GOLD, "Creation unconfirmed. Killing and further creation are blocked.");
                    if s.online() && !s.paused {
                        ui.label("A delayed session may still appear. Verify the request has finished before ending automatic protection for late arrivals. Existing locks stay in place.");
                        let label = if s.status == "No server" {
                            "I verified the socket is empty · Resolve"
                        } else {
                            "I verified the session list · Resolve"
                        };
                        reconcile = ui.button(label).clicked();
                    }
                }
                if s.status=="Disconnected" {
                    if ui.button("Reconnect").clicked(){task=Some((id,Task::Refresh));}
                    return;
                }
                let hint=connect::hint(&s.status);
                if !hint.is_empty(){ui.label(hint);}
                ui.horizontal_wrapped(|ui|{
                    if ui.add_enabled(!s.busy,egui::Button::new(if s.online(){"Refresh"}else{"Retry"})).clicked(){task=Some((id,Task::Refresh));}
                    if s.online() && !s.busy && s.creation.is_none() && ui.button("+ Session").clicked(){self.create=Some(id);self.name.clear();}
                    if ui.button("Disconnect").on_hover_text("Stop monitoring and detach embedded tabs").clicked(){disconnect=Some(id);}

                });
                if self.create==Some(id){
                    ui.horizontal_wrapped(|ui|{
                        ui.add(egui::TextEdit::singleline(&mut self.name).hint_text("Session name (optional)").desired_width(205.));
                        let name=self.name.trim();
                        let ok=name.is_empty()||(remote::valid(name)&&!name.contains('.'));
                        if ui.add_enabled(ok && !s.busy && s.online() && s.creation.is_none(),primary("Create")).clicked(){
                            task=Some((id,if name.is_empty(){Task::Create(None)}else{Task::NewSession(name.into())}));
                            self.create=None;
                        }
                        if ui.button("Cancel").clicked(){self.create=None;}
                        if !ok{ui.colored_label(RED,"Use letters, digits, underscores or hyphens.");}
                    });
                }
                if !s.details.is_empty()||s.paused{
                    ui.collapsing("Connection details",|ui|{
                        ui.monospace(&s.details);
                        if ui.button("Copy diagnostic command").clicked(){
                            let cmd=format!("{} list-sessions",s.host.base());
                            ui.ctx().copy_text(if s.host.local(){cmd}else{format!("ssh {}-T -oRemoteCommand=none -oBatchMode=yes -oStrictHostKeyChecking=yes -- {} '{cmd}'",s.host.port.map(|p|format!("-p {p} ")).unwrap_or_default(),s.host.alias)});
                        }
                    });
                }
            });
            if edit {
                self.edit_profile(&self.servers[id].host.clone());
                return;
            }
            if reconcile {
                self.servers[id].reconcile_creation();
            }
        } else {
            ui.heading(match self.scope {
                Scope::Pinned => "Pinned",
                Scope::Attention => "Needs attention",
                _ => "All sessions",
            });
        }
        if let Some((id, action)) = task {
            self.start(id, action, ui.ctx());
        }
        if let Some(id) = disconnect {
            self.disconnect(id);
        }
        self.session_table(ui);
    }

    fn terminal_panes(
        &mut self,
        ui: &mut Ui,
        layout: TerminalLayout,
        before: Option<Key>,
        overlay: bool,
        suppress_input: bool,
    ) {
        // Resolve both menus before routing any keyboard or paste events.
        for (key, rect) in layout.panes() {
            let bounds = rect.shrink(4.);
            let mut header = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("actions", key))
                    .max_rect(bounds),
            );
            header.set_clip_rect(ui.clip_rect().intersect(bounds));
            header.horizontal(|ui| {
                self.session_actions(ui, key);
                if self.protected(key) {
                    ui.colored_label(GOLD, "🔒 Protected");
                }
                if let Some(tab) = self.tabs.get(&key) {
                    ui.add(egui::Label::new(&tab.name).truncate());
                }
            });
        }
        if self.workspace.primary != Some(layout.primary)
            || self.workspace.secondary != layout.secondary
        {
            return;
        }
        let overlay = overlay || self.chooser_open || self.confirmation.is_some();
        let owns_focus = terminal_focus(ui, layout.area, overlay);
        let suppress_input = suppress_input || !owns_focus;
        let target = ui.input(|input| {
            layout.input_target(
                &mut self.workspace,
                before,
                overlay,
                suppress_input,
                &input.events,
            )
        });
        for (key, rect) in layout.panes() {
            let Some(tab) = self.tabs.get_mut(&key) else {
                continue;
            };
            if layout.secondary.is_some() {
                let color = if self.workspace.focus == Some(key) {
                    MINT
                } else {
                    EDGE
                };
                ui.painter().rect_stroke(
                    rect,
                    3,
                    Stroke::new(1_f32, color),
                    egui::StrokeKind::Inside,
                );
            }
            let mut bounds = rect.shrink(4.);
            bounds.min.y += 42.;
            if !bounds.is_positive() {
                continue;
            }
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt(key).max_rect(bounds));
            child.set_clip_rect(ui.clip_rect().intersect(bounds));
            tab.show(&mut child, target == Some(key), self.prefs.font_size, 1.);
        }
    }

    pub fn render(&mut self, ctx: &egui::Context) {
        self.window_shortcuts(ctx);
        if self.mini.is_some() {
            self.mini_view(ctx);
            return;
        }
        let before = self.workspace.focus;
        let previous = self.terminal_layout.take();
        let opening = self.confirmation.is_none();
        let overlay_before = self.confirmation.is_some()
            || self.host_drawer
            || self.chooser_open
            || ctx.memory(|m| m.any_popup_open());
        let keyboard_before = other_keyboard_focus(ctx);
        self.chooser_open = false;
        let sidebar = theme::sidebar(ctx.screen_rect().width());
        if sidebar.is_some() {
            self.host_drawer = false;
        }
        if self.host_drawer && ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.host_drawer = false;
        }
        let total: usize = self
            .servers
            .iter()
            .enumerate()
            .map(|(id, s)| count(id, s))
            .sum();
        let needs: usize = self
            .servers
            .iter()
            .enumerate()
            .map(|(id, s)| attention(id, s))
            .sum();
        let changes: usize = self.servers.iter().map(|s| s.changes.len()).sum();
        egui::TopBottomPanel::top("toolbar")
            .frame(Frame::new().fill(CARD).inner_margin(10))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if sidebar.is_none()
                        && theme::icon_button(ui, theme::Icon::Hosts, "Hosts").clicked()
                    {
                        self.host_drawer = !self.host_drawer;
                    }
                    theme::mark(ui);
                    ui.label(Text::new("MuxRoost").size(17.).strong().color(MINT));
                    ui.label(format!("{total} panes"));
                    ui.colored_label(
                        if needs > 0 { GOLD } else { DIM },
                        format!("{needs} alerts"),
                    );
                    ui.label(format!("{changes} changed"));
                    if theme::icon_button(ui, theme::Icon::Mini, "Mini")
                        .on_hover_text(mini::MINI_KEYS)
                        .clicked()
                    {
                        self.resize(ctx);
                    }
                    self.pin_window(ui);
                    if ui.button("Settings").clicked() {
                        self.workspace.dashboard();
                        self.settings = !self.settings;
                        self.host_drawer = false;
                    }
                    if theme::icon_button(ui, theme::Icon::Minimize, "Minimize").clicked() {
                        ctx.send_viewport_cmd(Win::Minimized(true));
                    }
                    ui.label(
                        Text::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                            .small()
                            .color(DIM),
                    );
                });
            });
        if self.mini.is_some() {
            return;
        }
        egui::TopBottomPanel::top("tabs").show(ctx, |ui| {
            self.tab_strip(ui, sidebar.is_some());
        });
        if let Some(width) = sidebar.filter(|_| self.workspace.primary.is_none() || !self.expanded)
        {
            egui::SidePanel::left("hosts")
                .resizable(false)
                .exact_width(width)
                .frame(
                    Frame::new()
                        .inner_margin(12)
                        .fill(CARD)
                        .stroke(Stroke::new(1_f32, EDGE)),
                )
                .show(ctx, |ui| {
                    ScrollArea::vertical().show(ui, |ui| self.sidebar(ui));
                });
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(14))
            .show(ctx, |ui| {
                if let Some(key) = self.workspace.primary {
                    if self.text.starts_with("Kill ") {
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(GOLD, &self.text);
                            if ui.button("Dismiss").clicked() {
                                self.text.clear();
                            }
                        });
                    }
                    let layout = TerminalLayout {
                        primary: key,
                        secondary: self.workspace.secondary,
                        area: ui.available_rect_before_wrap(),
                        stacked: ctx.screen_rect().width() <= 720.,
                    };
                    self.terminal_layout = Some(layout);
                    let overlay = overlay_before
                        || self.confirmation.is_some()
                        || self.host_drawer
                        || self.chooser_open
                        || ctx.memory(|m| m.any_popup_open());
                    let suppress_input = keyboard_before
                        || other_keyboard_focus(ctx)
                        || previous != Some(layout)
                        || ctx.output(|o| o.num_completed_passes) > 0
                        || ctx.input(|i| {
                            !i.focused
                                || i.events
                                    .iter()
                                    .any(|e| matches!(e, egui::Event::WindowFocused(_)))
                        });
                    self.terminal_panes(ui, layout, before, overlay, suppress_input);
                } else {
                    ctx.memory_mut(|m| m.surrender_focus(terminal_id()));
                    ScrollArea::vertical()
                        .id_salt(("page", self.scope, self.adding, self.settings))
                        .show(ui, |ui| self.dashboard(ui));
                }
            });
        if self.host_drawer {
            let mut open = true;
            let screen = ctx.screen_rect();
            egui::Window::new("Hosts")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .movable(false)
                .fixed_pos(screen.min + vec2(8., 8.))
                .default_width(220.)
                .show(ctx, |ui| {
                    ui.set_max_width(220.);
                    ScrollArea::vertical()
                        .max_height((screen.height() - 72.).max(40.))
                        .show(ui, |ui| self.sidebar(ui));
                });
            self.host_drawer &= open;
        }
        self.confirm_kill(ctx, opening);
        if self.workspace.primary.is_some() {
            self.watch = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_display_names_are_local_and_do_not_change_ssh_identity() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let host = fixture_host();
        let pane = fixture_pane();
        let command = terminal::command(&host, &pane);
        app.form.display_name = "  Build box  ".into();
        app.form.group = "Lab".into();
        app.submit_profile(host.clone(), true, false);
        app.edit_profile(&host);
        assert_eq!(app.form.display_name, "Build box");
        app.form.display_name = "Worker 1".into();
        let edited = app.form.host().unwrap();
        assert!(edited == host);
        app.submit_profile(edited, true, false);
        let mut saved: Preferences =
            toml::from_str(&toml::to_string(&app.snapshot()).unwrap()).unwrap();
        assert_eq!(saved.saved.len(), 1);
        assert_eq!(saved.group(&host), "Lab");
        assert_eq!(saved.host_label(&host), "Worker 1");
        assert_eq!(terminal::command(&saved.saved[0], &pane), command);
        let alternate = Host {
            port: std::num::NonZeroU16::new(2200),
            ..host.clone()
        };
        assert_eq!(saved.host_label(&alternate), alternate.label());
        saved.set_display_name(&host, "  ");
        assert_eq!(saved.host_label(&host), host.label());
        saved.set_display_name(&host, "Temporary");
        saved.forget(&host);
        assert!(saved.display_name(&host).is_none());
    }

    #[test]
    fn save_without_connecting_and_reopen_grouped_ssh_profiles() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.form = Form {
            alias: "example.test".into(),
            username: "dev".into(),
            group: "Build".into(),
            ..Default::default()
        };
        let original = app.form.host().unwrap();
        assert_eq!(original.alias, "dev@example.test");
        assert!(original.port.is_none());
        app.submit_profile(original.clone(), true, false);
        app.edit_profile(&original);
        assert_eq!(app.form.username, "dev");
        assert_eq!(app.form.alias, "example.test");
        assert_eq!(app.form.group, "Build");
        for invalid in ["0", "65536", "-1", "22 -x", "foo"] {
            app.form.port = invalid.into();
            assert!(app.form.host().is_err());
        }
        app.form.port = "2222".into();
        app.form.group = " Lab ".into();
        let second = app.form.host().unwrap();
        assert!(!original.same_destination(&second));
        app.submit_profile(second.clone(), true, false);
        assert!(app.servers.is_empty());
        let saved: Preferences =
            toml::from_str(&toml::to_string(&app.snapshot()).unwrap()).unwrap();
        assert_eq!(saved.saved.len(), 2);
        assert_eq!(saved.group(&original), "Build");
        assert_eq!(saved.group(&second), "Lab");
        assert_eq!(saved.saved[1].label(), "dev@example.test:2222");
        let mut restored = App::empty(saved, vec![], String::new());
        restored.startup(vec![]);
        assert!(restored.servers.is_empty());
        restored.edit_profile(&second);
        assert_eq!(restored.form.port, "2222");
        let pane = fixture_pane();
        assert_eq!(&terminal::args(&second, &pane)[..3], ["-p", "2222", "-tt"]);
        assert!(terminal::command(&second, &pane).starts_with("ssh -p 2222 -tt "));
        assert!(terminal::command(&original, &pane).starts_with("ssh -tt "));
    }

    fn fixture_host() -> Host {
        Host {
            alias: "fixture.invalid".into(),
            port: None,
            socket: None,
            tmux_path: None,
        }
    }

    fn fixture_pane() -> Pane {
        Pane {
            server: 42,
            started: 53,
            session: 4,
            window: 0,
            pane: 1,
            attached: false,
            activity: 0,
            title: "private".into(),
            command: "sh".into(),
            event: String::new(),
        }
    }

    fn inventory(app: &mut App, panes: Vec<Pane>) {
        app.tx
            .send(Reply {
                id: 0,
                generation: app.servers[0].generation,
                rows: Ok(panes),
                message: None,
                created: None,
            })
            .unwrap();
        app.sync(&egui::Context::default());
    }

    #[test]
    fn saved_socket_replacement_retains_lock_until_inventory() {
        let host = fixture_host();
        let replacement = Host {
            socket: Some("default".into()),
            ..host.clone()
        };
        let pane = fixture_pane();
        let key = Key::of(0, &pane);
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.add(host, true);
        inventory(&mut app, vec![pane.clone()]);
        app.workspace.protected.insert(key);
        app.add(replacement.clone(), true);

        for failed_refresh in [false, true] {
            if failed_refresh {
                app.tx
                    .send(Reply {
                        id: 0,
                        generation: app.servers[0].generation,
                        rows: Err("SSH timed out".into()),
                        message: None,
                        created: None,
                    })
                    .unwrap();
                app.sync(&egui::Context::default());
            }
            let saved = app.snapshot();
            assert!(saved.locks == [app.reference(key)]);
            let mut restart = App::empty(saved, vec![], String::new());
            restart.startup(vec![]);
            assert!(restart.servers.is_empty());
            restart.add(replacement.clone(), false);
            inventory(&mut restart, vec![pane.clone()]);
            assert!(restart.protected(key));
            assert!(restart.kill_target(Some(key)).is_none());
        }
    }

    #[test]
    fn default_socket_and_overrides_respect_pending_locks_but_not_tab_activation() {
        let implicit = fixture_host();
        let explicit = Host {
            socket: Some("default".into()),
            ..implicit.clone()
        };
        let override_host = Host {
            tmux_path: Some("/opt/bin/tmux".into()),
            ..implicit.clone()
        };
        let distinct = Host {
            socket: Some("other".into()),
            ..implicit.clone()
        };
        let pane = fixture_pane();
        let key = Key::of(0, &pane);
        assert!(!distinct.same_destination(&implicit));
        for (original, active) in [
            (explicit.clone(), implicit.clone()),
            (implicit.clone(), explicit.clone()),
            (explicit.clone(), override_host),
        ] {
            let saved = SavedKey {
                host: original.clone(),
                pid: key.pid,
                started: key.started,
                session: key.session,
            };
            let mut prefs = Preferences::default();
            prefs.remember(&original);
            prefs.tabs.push(saved.clone());
            prefs.locks.push(saved.clone());
            let mut app = App::empty(prefs, vec![], String::new());
            app.startup(vec![active.clone(), original.clone()]);
            assert_eq!(app.servers.len(), 1);
            assert!(app.servers[0].host == active);
            assert!(!lifecycle::matches_session(&saved, &active, &pane));
            app.servers[0].receive(vec![pane.clone()], true);
            assert!(app.kill_target(Some(key)).is_none());
            inventory(&mut app, vec![pane.clone()]);
            assert!(app.workspace.protected.contains(&key));
            assert!(app.kill_target(Some(key)).is_none());
            assert!(app.snapshot().tabs == [saved.clone()]);
            app.add(original, false);
            assert_eq!(app.servers.len(), 1);
            inventory(&mut app, vec![pane.clone()]);
            assert!(app.kill_target(Some(key)).is_none());
            assert!(app.prefs.locks.is_empty());
            let replacement = Pane {
                started: 54,
                ..pane.clone()
            };
            inventory(&mut app, vec![replacement.clone()]);
            assert!(app.kill_target(Some(Key::of(0, &replacement))).is_some());
        }
    }

    #[test]
    fn legacy_default_lock_uses_the_trusted_profile_without_migrating_tabs() {
        let host = fixture_host();
        let pane = fixture_pane();
        let key = Key::of(0, &pane);
        let legacy = SavedKey {
            host: Host {
                socket: Some("default".into()),
                ..host.clone()
            },
            pid: key.pid,
            started: key.started,
            session: key.session,
        };
        let mut prefs = Preferences::default();
        prefs.remember(&host);
        prefs.locks.push(legacy.clone());
        prefs.tabs.push(legacy);
        let mut app = App::empty(prefs, vec![], String::new());
        app.startup(vec![host]);
        inventory(&mut app, vec![pane]);
        assert!(app.kill_target(Some(key)).is_none());
        assert!(app.snapshot().tabs.is_empty());
    }

    #[test]
    fn local_creation_keeps_only_the_builtin_destination_through_a_path_override() {
        let host = Host {
            alias: ":local".into(),
            port: None,
            socket: None,
            tmux_path: None,
        };
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.add(host.clone(), false);
        app.servers[0].creation = Some(ProtectedCreation {
            before: HashSet::new(),
            returned: None,
        });
        app.add(
            Host {
                socket: Some("default".into()),
                tmux_path: Some("/temporary/tmux".into()),
                ..host.clone()
            },
            false,
        );
        let prefs = app.snapshot();
        assert!(prefs.saved.is_empty());
        assert!(prefs.creations[0].host == host);
        let mut restarted = App::empty(prefs, vec![], String::new());
        restarted.startup(vec![]);
        assert!(restarted.servers[0].host == host);
        assert!(restarted.servers[0].creation.is_some());
    }

    #[test]
    fn interrupted_protection_round_trips_only_for_trusted_destinations() {
        let host = fixture_host();
        let temporary = Host {
            socket: Some("default".into()),
            tmux_path: Some("/temporary/tmux".into()),
            ..host.clone()
        };
        let old = fixture_pane();
        let new = Pane {
            session: 5,
            ..old.clone()
        };
        for returned in [false, true] {
            let mut app = App::empty(Preferences::default(), vec![], String::new());
            app.add(
                Host {
                    alias: "unsaved.invalid".into(),
                    ..host.clone()
                },
                false,
            );
            app.add(host.clone(), true);
            assert_eq!(app.servers.len(), 2);
            for (id, server) in app.servers.iter_mut().enumerate() {
                server.creation = Some(ProtectedCreation {
                    before: HashSet::from([Key::of(id, &old)]),
                    returned: returned.then(|| Key::of(id, &new)),
                });
            }
            app.add(temporary.clone(), false);
            let serialized = toml::to_string(&app.snapshot()).unwrap();
            assert!(!serialized.contains("unsaved.invalid"));
            assert!(!serialized.contains("/temporary/tmux"));
            assert!(!serialized.contains("private"));
            let prefs: Preferences = toml::from_str(&serialized).unwrap();
            let mut restart = App::empty(prefs, vec![], String::new());
            restart.startup(vec![]);
            assert!(restart.servers.is_empty());
            assert_eq!(restart.snapshot().creations.len(), 1);
            restart.add(temporary.clone(), false);
            let pending = restart.servers[0].creation.as_ref().unwrap();
            assert_eq!(pending.before, HashSet::from([Key::of(0, &old)]));
            assert_eq!(pending.returned, returned.then(|| Key::of(0, &new)));
            restart.servers[0].receive(vec![old.clone()], true);
            assert!(restart.kill_target(Some(Key::of(0, &old))).is_none());
            inventory(&mut restart, vec![old.clone(), new.clone()]);
            assert!(!restart.protected(Key::of(0, &old)));
            assert!(restart.protected(Key::of(0, &new)));
            assert_eq!(restart.servers[0].creation.is_none(), returned);
            restart.servers[0].reconcile_creation();
            assert!(restart.snapshot().creations.is_empty());
            assert!(restart.kill_target(Some(Key::of(0, &old))).is_some());
            assert!(restart.kill_target(Some(Key::of(0, &new))).is_none());
            assert!(restart.snapshot().locks[0].host == host);
        }
    }

    #[test]
    fn disconnected_preview_rejects_a_cloned_row_and_a_stale_watch() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.add(fixture_host(), false);
        let pane = fixture_pane();
        app.servers[0].receive(vec![pane.clone()], true);
        let row = sessions::rows(0, &app.servers[0], "").remove(0);
        app.watch(0, pane);
        let stale = app.watch.take().unwrap();
        app.disconnect(0);
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.preview(ui, &row));
        });
        assert!(app.watch.is_none());
        app.watch = Some(stale);
        app.capture(&ctx);
        assert!(app.watch.is_none());
        assert_eq!(app.serial, 1);
    }

    #[test]
    fn terminal_keeps_tab_completion_and_text_with_a_focusable_toolbar() {
        let ctx = egui::Context::default();
        let key = Key::of(0, &fixture_pane());
        let mut workspace = workspace::Workspace::default();
        workspace.open(key);
        let press = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        for events in [
            vec![],
            vec![],
            vec![press(egui::Key::Tab)],
            vec![egui::Event::Text("x".into())],
            vec![egui::Event::Key {
                key: egui::Key::ArrowLeft,
                physical_key: Some(egui::Key::ArrowLeft),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::SHIFT,
            }],
            vec![press(egui::Key::ArrowRight)],
            vec![press(egui::Key::ArrowUp)],
            vec![press(egui::Key::Escape)],
        ] {
            let raw = egui::RawInput {
                events: events.clone(),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                let keyboard_before = other_keyboard_focus(ctx);
                egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
                    let _ = ui.button("Settings");
                });
                egui::CentralPanel::default().show(ctx, |ui| {
                    let layout = TerminalLayout {
                        primary: key,
                        secondary: None,
                        area: ui.available_rect_before_wrap(),
                        stacked: false,
                    };
                    let suppressed = keyboard_before || other_keyboard_focus(ctx);
                    let owned = terminal_focus(ui, layout.area, false);
                    let target = ui.input(|input| {
                        layout.input_target(
                            &mut workspace,
                            Some(key),
                            false,
                            suppressed || !owned,
                            &input.events,
                        )
                    });
                    assert_eq!(target, Some(key));
                    assert!(ui.input(|input| events.iter().all(|e| input.events.contains(e))));
                });
            });
            assert!(ctx.memory(|m| m.has_focus(terminal_id())));
        }
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let area = ui.available_rect_before_wrap();
                assert!(!terminal_focus(ui, area, true));
                assert!(!ctx.memory(|m| m.has_focus(terminal_id())));
                let edit = ui.text_edit_singleline(&mut String::new());
                edit.request_focus();
                assert!(!terminal_focus(ui, area, false));
                assert!(edit.has_focus());
            });
        });
    }

    #[test]
    fn empty_actions_and_tab_status_follow_the_session() {
        assert!(!Scope::All.can_clear(" "));
        assert!(Scope::All.can_clear("something"));
        assert!(Scope::Pinned.can_clear(""));
        let mut server = Server::new(fixture_host());
        let pane = fixture_pane();
        let key = Key::of(0, &pane);
        server.receive(
            vec![
                pane.clone(),
                Pane {
                    pane: 2,
                    event: "waiting:a".into(),
                    ..pane.clone()
                },
                Pane {
                    session: 5,
                    event: "error:b".into(),
                    ..pane
                },
            ],
            true,
        );
        assert_eq!(tab_status(key, &server, true), "waiting");
        server.panes[0].event = "error:c".into();
        assert_eq!(tab_status(key, &server, true), "error");
        assert_eq!(tab_status(key, &server, false), "Disconnected");
    }

    #[test]
    fn paste_during_pane_change_has_no_target() {
        let a = Key {
            host: 0,
            pid: 2,
            started: 3,
            session: 4,
        };
        let b = Key { host: 1, ..a };
        for stacked in [false, true] {
            let mut w = workspace::Workspace::default();
            w.open(a);
            w.split(b);
            let layout = TerminalLayout {
                primary: a,
                secondary: Some(b),
                area: egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(600., 400.)),
                stacked,
            };
            let press = |pos| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            };
            let mut events = vec![
                egui::Event::Paste("marker\n".into()),
                press(egui::pos2(10., 10.)),
            ];
            assert_eq!(
                layout.input_target(&mut w, Some(b), true, false, &events),
                None
            );
            assert_eq!(w.focus, Some(b));
            assert_eq!(
                layout.input_target(&mut w, Some(b), false, false, &events),
                None
            );
            assert_eq!(w.focus, Some(a));
            assert_eq!(
                layout.input_target(&mut w, Some(a), false, true, &events),
                None
            );
            assert_eq!(
                layout.input_target(&mut w, Some(a), false, false, &events[..1]),
                Some(a)
            );
            events.insert(0, press(egui::pos2(590., 390.)));
            assert_eq!(
                layout.input_target(&mut w, Some(a), false, false, &events),
                None
            );
            assert_eq!(w.focus, Some(a));
        }
    }

    #[test]
    fn pane_click_while_widget_loses_keyboard_focus() {
        let a = Key {
            host: 0,
            pid: 2,
            started: 3,
            session: 4,
        };
        let b = Key { host: 1, ..a };
        let mut w = workspace::Workspace::default();
        w.open(a);
        w.split(b);
        let layout = TerminalLayout {
            primary: a,
            secondary: Some(b),
            area: egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 400.)),
            stacked: false,
        };
        let ctx = egui::Context::default();
        let widget = egui::Id::new("search");
        let _ = ctx.run(Default::default(), |ctx| {
            ctx.memory_mut(|m| m.request_focus(widget));
            let keyboard_before = ctx.wants_keyboard_input();
            assert!(keyboard_before);
            ctx.memory_mut(|m| m.surrender_focus(widget));
            let events = [
                egui::Event::PointerButton {
                    pos: egui::pos2(10., 10.),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
                egui::Event::Paste("marker".into()),
            ];
            let suppress = keyboard_before || ctx.wants_keyboard_input();
            assert_eq!(
                layout.input_target(&mut w, Some(b), false, suppress, &events),
                None
            );
            assert_eq!(w.focus, Some(a));
        });
        let _ = ctx.run(Default::default(), |ctx| {
            let before = w.focus;
            let events = [egui::Event::Text("x".into())];
            let target =
                layout.input_target(&mut w, before, false, ctx.wants_keyboard_input(), &events);
            assert_eq!(target, Some(a));
        });
    }

    #[test]
    fn preview_selection() {
        let a = Key {
            host: 0,
            pid: 2,
            started: 3,
            session: 4,
        };
        let b = Key { host: 1, ..a };
        assert_eq!(selection(Some(b), &[a, b]), Some(b));
        assert_eq!(selection(Some(b), &[a]), Some(a));
        assert_eq!(selection(Some(a), &[]), None);
    }

    #[test]
    fn table_breakpoints() {
        for (viewport, panel) in [
            (1280., 1030.),
            (980., 757.),
            (721., 693.),
            (720., 692.),
            (511., 483.),
            (510., 482.),
            (400., 372.),
        ] {
            let available = panel - 98.;
            let cells = columns(viewport, available);
            assert!(cells[0] > 100.);
            assert_eq!(cells[1] > 0., viewport > 510.);
            assert_eq!(cells[2] > 0., viewport > 720.);
            assert!(cells[3] >= 86.);
            assert_eq!(cells[4] > 0., viewport > 720.);
            assert!((cells.iter().sum::<f32>() - available).abs() < 0.01);
        }
    }

    #[test]
    fn navigation_filters() {
        assert!(Scope::All.includes(1, false, false));
        assert!(Scope::Attention.includes(1, false, true));
        assert!(!Scope::Attention.includes(1, true, false));
        assert!(Scope::Pinned.includes(0, true, false));
        assert!(!Scope::Host(1).includes(0, true, true));
    }
}
