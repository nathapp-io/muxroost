use super::*;
use egui::{vec2, Color32 as Color, Frame, RichText as Text, ScrollArea, Stroke, Ui};

use theme::{BG, CARD, DIM, EDGE, GOLD, MINT, RED};

use empty::plural;
use sessions::{Key, Row};

#[derive(Clone, Copy, Default, Hash, PartialEq, Eq)]
pub(crate) enum SettingsSection {
    #[default]
    General,
    Hosts,
    Notifications,
    Terminal,
    Shortcuts,
}

pub(crate) enum Dialog {
    History,
    ExistingProfile {
        saved: Host,
        connect: bool,
        focus: bool,
    },
    Forget {
        host: Host,
        focus: bool,
    },
    Find(Key, crate::find::Find),
    Rename {
        key: Key,
        epoch: u64,
        original: String,
        name: String,
        focus: bool,
    },
}

#[derive(Default)]
pub(crate) struct Navigation {
    pub(crate) suppress_close: bool,
    tabs: isize,
    rows: isize,
    open: bool,
}

pub(crate) fn selection(current: Option<Key>, visible: &[Key]) -> Option<Key> {
    current
        .filter(|key| visible.contains(key))
        .or_else(|| visible.first().copied())
}

// Width breakpoints use the viewport, while cell widths use the actual panel.
fn columns(viewport: f32, width: f32) -> [f32; 5] {
    let extra = viewport > 720.;
    let host = viewport > 510.;
    let status = 106.;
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
    viewport: f32,
    row: Option<(&Row, &Server, bool, &str)>,
    selected: bool,
) -> egui::Response {
    let width = (ui.available_width() - 88.).max(1.);
    let height = if row.is_none() {
        split::HEADER
    } else {
        split::ROW
    };
    let (rect, response) = ui.allocate_exact_size(
        vec2(width, height),
        if row.is_some() {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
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
    if response.has_focus() {
        painter.rect_stroke(
            rect.shrink(1.),
            2.,
            Stroke::new(2_f32, MINT),
            egui::StrokeKind::Inside,
        );
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
    }
    let mut x = rect.left() + 10.;
    let y = rect.center().y;
    let mut cell = |text: &str, width: f32, color, size, below: &str| {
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
            let line = if below.is_empty() { y } else { y - 9. };
            painter.galley(egui::pos2(x, line - galley.size().y / 2.), galley, color);
            if !below.is_empty() {
                let detail = theme::shortened(painter, below, 12., DIM, width - 10.);
                painter.galley(egui::pos2(x, y + 10. - detail.size().y / 2.), detail, DIM);
            }
            x += width;
        }
    };
    let widths = columns(viewport, width - 10.);
    let Some((row, server, protected, host)) = row else {
        for (name, width) in ["Session", "Host", "Command", "Status", "Activity"]
            .into_iter()
            .zip(widths)
        {
            cell(name, width, DIM, 12., "");
        }
        return response;
    };
    let pane = row.representative();
    let stale = server.stale();
    let fade = |color: Color| {
        if stale {
            color.gamma_multiply(0.75)
        } else {
            color
        }
    };
    let color = fade(tone(&row.state));
    let muted = server.muted.contains(&row.key.session);
    let lock = if protected { "🔒 " } else { "" };
    let mute = if muted { "Muted · " } else { "" };
    let title = format!("{lock}{mute}{}", pane.title);
    cell(
        &title,
        widths[0],
        fade(theme::INK),
        14.,
        if widths[1] == 0. { host } else { "" },
    );
    cell(host, widths[1], DIM, 13., "");
    let work = sessions::work_counts(std::slice::from_ref(row)).label();
    let mut command = pane.source().unwrap_or(&pane.command).to_owned();
    if !work.is_empty() {
        command.push_str(" · ");
        command.push_str(&work);
    }
    cell(&command, widths[2], DIM, 13., "");
    let seen = if stale {
        server.last_seen.map(|at| stale_label(ui.ctx(), at))
    } else {
        server
            .timers
            .get(&row.key)
            .map(|(_, since)| time_in_state(*since))
    };
    let marker = if stale { "○" } else { "●" };
    cell(
        &format!("{marker} {}", row.state),
        widths[3],
        color,
        13.,
        seen.as_deref().unwrap_or_default(),
    );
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
            cell("—", widths[4], DIM, 13., "");
        }
    }
    let attached = if pane.attached {
        "Attached"
    } else {
        "Detached"
    };
    let label = format!(
        "{}, {host}, {command}, {}{}",
        title,
        row.state,
        if stale { ", stale" } else { "" }
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            true,
            selected,
            label.clone(),
        )
    });
    let note = if stale {
        format!("\nLast known state. {}", server.status)
    } else {
        String::new()
    };
    response.on_hover_text(format!(
        "{}\n{host} · {attached}\n{}{note}",
        pane.title, command
    ))
}

fn card() -> Frame {
    Frame::new()
        .inner_margin(12)
        .corner_radius(7)
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, EDGE))
}
pub(crate) fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(Text::new(text).color(BG).strong())
        .fill(MINT)
        .min_size(vec2(108., 36.))
}
fn field(ui: &mut Ui, label: &str, value: &mut String, placeholder: &str) -> bool {
    let title = ui.label(Text::new(label).strong());
    let r = Frame::new()
        .fill(BG)
        .stroke(Stroke::new(1.0_f32, theme::INPUT_EDGE))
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

fn toggle_mark(set: &mut HashSet<u64>, saved: &mut Vec<SavedKey>, host: &Host, key: Key) {
    if set.remove(&key.session) {
        // A temporary executable may have restored a saved profile's mark.
        saved.retain(|r| !host.same_destination(&r.host) || r.key(key.host) != key);
    } else {
        set.insert(key.session);
    }
}
pub(crate) fn age(ctx: &egui::Context, time: Instant) -> String {
    let n = time.elapsed().as_secs();
    if n < 5 {
        ctx.request_repaint_after(Duration::from_secs(5).saturating_sub(time.elapsed()));
        "now".into()
    } else if n < 60 {
        ctx.request_repaint_after(Duration::from_secs(1));
        format!("{n}s ago")
    } else if n < 3600 {
        format!("{}m ago", n / 60)
    } else {
        format!("{}h {:02}m ago", n / 3600, n / 60 % 60)
    }
}
// Minutes are enough here and need no extra repaints.
fn time_in_state(since: Instant) -> String {
    match since.elapsed().as_secs() / 60 {
        0 => "under 1m".into(),
        n if n < 60 => format!("{n}m"),
        n => format!("{}h {:02}m", n / 60, n % 60),
    }
}
pub(crate) fn stale_label(ctx: &egui::Context, seen: Instant) -> String {
    match age(ctx, seen).as_str() {
        "now" => "stale · just now".into(),
        age => format!("stale · {age}"),
    }
}
pub(crate) fn tone(state: &str) -> Color {
    match state {
        "Online" | "working" | "active" => MINT,
        "background" | "done" => Color::from_rgb(144, 186, 255),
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
        .filter(|p| server.online() && Key::of(server.slot, p) == key)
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

pub(crate) fn count(id: usize, s: &Server) -> usize {
    sessions::inventory(id, s).unique
}
pub(crate) fn attention(id: usize, s: &Server) -> usize {
    sessions::inventory(id, s).attention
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

    pub(crate) fn host(self) -> Option<usize> {
        match self {
            Self::Host(id) => Some(id),
            _ => None,
        }
    }

    pub(crate) fn can_clear(self, filter: &str) -> bool {
        self != Self::All || !filter.trim().is_empty()
    }

    pub(crate) fn count(self, id: usize, s: &Server) -> usize {
        sessions::inventory(id, s)
            .rows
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

fn tab_close(ui: &mut Ui, target: impl std::hash::Hash, label: &str) -> egui::Response {
    // A poll may remove a tab between pointer press and release.
    let id = ui.make_persistent_id(("tab-close", target));
    let (_, rect) = ui.allocate_space(vec2(21., 21.));
    let response = ui.interact(rect, id, egui::Sense::click());
    let response = response
        .on_hover_text(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    let hover = response.hovered() || response.has_focus();
    if hover {
        ui.painter().rect_filled(rect, 6, RED.gamma_multiply(0.14));
    }
    let stroke = Stroke::new(1.4_f32, if hover { RED } else { DIM });
    for direction in [-1., 1.] {
        let offset = vec2(3.5, 3.5 * direction);
        ui.painter()
            .line_segment([rect.center() - offset, rect.center() + offset], stroke);
    }
    response
}

// Returns true when the user asks for a fresh attachment.
pub(crate) fn resume_bar(ui: &mut Ui, state: Option<(&str, bool)>) -> bool {
    let Some((text, ready)) = state else {
        return false;
    };
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(GOLD, text);
        ui.add_enabled(ready, egui::Button::new("Reconnect"))
            .on_hover_text(
                "Opens a fresh attachment. Input typed before the disconnect is not sent again.",
            )
            .clicked()
    })
    .inner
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
        // tmux treats an omitted socket and -L default as the same target.
        // Keep the saved spelling because restored tabs use exact Host equality.
        if let Some(original) = self
            .original
            .as_ref()
            .filter(|old| old.same_destination(&host))
        {
            host.socket.clone_from(&original.socket);
        }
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
        let current = self.servers.iter().position(|s| s.host == host);
        let connecting = connect && !current.is_some_and(|id| self.servers[id].online());
        let label = self.form.display_name.clone();
        let group = self.form.group.trim().to_owned();
        if connecting {
            self.notice.clear();
            // add checks for busy hosts and attached clients before committing
            // any replacement. Leave the editor intact if a check fails.
            if !self.add(host.clone(), save) {
                return;
            }
        } else {
            self.home(current);
            self.form = Form::default();
            if save {
                self.prefs.remember_host(&host);
            }
        }
        if save {
            self.prefs.set_display_name(&host, &label);
            self.prefs.set_group(&host, group);
            if !connecting {
                self.notice
                    .info(format!("Saved {}", self.prefs.host_label(&host)));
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
        self.notice.clear();
        self.filter.clear();
    }

    fn profile_options(&mut self, ui: &mut Ui) -> bool {
        let mut enter = false;
        if !self.form.local {
            enter |= field(
                ui,
                "Username",
                &mut self.form.username,
                "Optional — use SSH config if blank",
            );
            enter |= field(
                ui,
                "Port (optional)",
                &mut self.form.port,
                "Use SSH config or 22",
            );
        }
        enter |= field(
            ui,
            "Display name (optional)",
            &mut self.form.display_name,
            "e.g. Build server",
        );
        enter |= field(
            ui,
            "Group",
            &mut self.form.group,
            "Type a group name or leave blank for Ungrouped",
        );
        let groups = self.prefs.grouped_saved();
        if groups.keys().any(|g| !g.is_empty()) {
            ui.horizontal_wrapped(|ui| {
                ui.weak("Existing groups");
                for name in groups.keys().copied().filter(|g| !g.is_empty()) {
                    if ui
                        .selectable_label(self.form.group.trim() == name, name)
                        .clicked()
                    {
                        self.form.group = name.into();
                    }
                }
            });
        }
        enter
    }

    fn connect_form(&mut self, ui: &mut Ui) {
        ui.set_max_width(ui.available_width().min(620.));
        card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.heading(if self.form.original.is_some() {
                    "Edit host"
                } else {
                    "Add host"
                });
                ui.selectable_value(&mut self.form.local, false, "SSH");
                ui.selectable_value(&mut self.form.local, true, "Local");
            });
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
            } else {
                ui.label(
                    "Monitor tmux on this computer. Local terminals run as your current account.",
                );
            }
            let editing = self.form.original.is_some();
            egui::CollapsingHeader::new("Profile and connection options")
                .id_salt(("options", editing))
                .default_open(editing)
                .show(ui, |ui| enter |= self.profile_options(ui));
            ui.collapsing("Socket and tmux path", |ui| {
                enter |= field(
                    ui,
                    "Socket name",
                    &mut self.form.socket,
                    "Optional tmux -L name",
                );
                enter |= field(
                    ui,
                    "Executable",
                    &mut self.form.path,
                    "Optional absolute path to tmux",
                );
            });
            self.profile_actions(ui, enter);
        });
        ui.add_space(5.);
        if !self.form.local {
            ui.colored_label(DIM, "Verify the host in an SSH terminal first. Background monitoring needs a login that works without prompts.");
        }
        if self.servers.is_empty() && !self.prefs.saved.is_empty() {
            ui.separator();
            self.host_list(ui);
        }
    }

    fn profile_actions(&mut self, ui: &mut Ui, enter: bool) {
        let editing = self.form.original.is_some();
        let target = self.form.host();
        let mut save = false;
        let mut connect = false;
        let changed = target.as_ref().is_ok_and(|host| {
            self.form
                .original
                .as_ref()
                .is_some_and(|old| !old.same_destination(host))
        });
        if changed {
            ui.weak(
                "Changing the destination saves a separate profile. The original stays available.",
            );
        }
        let primary_label = if changed {
            "Save as new"
        } else if editing {
            "Save changes"
        } else {
            "Save and connect"
        };
        let hint = if editing {
            "Enter saves the profile without connecting."
        } else {
            "Enter saves this profile and connects. Connect once leaves saved profiles unchanged."
        };
        ui.colored_label(DIM, hint);
        ui.horizontal_wrapped(|ui| {
            let valid = target.is_ok();
            if ui.add_enabled(valid, primary(primary_label)).clicked() || (valid && enter) {
                save = true;
                connect = !editing;
            }
            if editing {
                if ui
                    .add_enabled(valid, egui::Button::new("Save and connect"))
                    .clicked()
                {
                    save = true;
                    connect = true;
                }
            } else if ui
                .add_enabled(valid, egui::Button::new("Save only"))
                .clicked()
            {
                save = true;
            }
            connect |= ui
                .add_enabled(valid, egui::Button::new("Connect once"))
                .on_hover_text("Connect without saving changes")
                .clicked();
            if (editing || !self.servers.is_empty()) && ui.button("Cancel").clicked() {
                save = false;
                connect = false;
                self.form = Form::default();
                self.home(None);
            }
        });
        match target {
            Ok(host) => {
                ui.colored_label(MINT, host.label());
                if save {
                    if let Some(saved) = self.prefs.saved.iter().find(|p| p.same_destination(&host))
                    {
                        // An add or a change of destination must not implicitly
                        // edit a different saved profile. Changing the executable
                        // also replaces the profile's saved tab identity.
                        if self.form.original.as_ref() != Some(saved) || *saved != host {
                            self.dialog = Some(Dialog::ExistingProfile {
                                saved: saved.clone(),
                                connect,
                                focus: true,
                            });
                            return;
                        }
                    }
                }
                if save || connect {
                    self.submit_profile(host, save, connect);
                }
            }
            Err(e) if self.form.local || !self.form.alias.is_empty() => {
                ui.colored_label(RED, e);
            }
            _ => {}
        }
    }

    fn settings_navigation(&mut self, ui: &mut Ui) {
        use SettingsSection::*;
        ui.horizontal_wrapped(|ui| {
            ui.heading("Settings");
            if ui.button("Back to sessions").clicked() {
                self.settings = false;
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (section, name) in [
                (General, "General"),
                (Hosts, "Hosts"),
                (Notifications, "Notifications"),
                (Terminal, "Terminal"),
                (Shortcuts, "Shortcuts"),
            ] {
                ui.selectable_value(&mut self.settings_section, section, name);
            }
        });
        ui.separator();
    }

    fn settings(&mut self, ui: &mut Ui) {
        self.notice.show(ui);
        match self.settings_section {
            SettingsSection::General => {
                ui.label(format!(
                    "MuxRoost {}   ·   {}",
                    env!("CARGO_PKG_VERSION"),
                    std::env::consts::OS
                ));
                self.update_settings(ui);
                ui.separator();
                ui.add(
                    egui::Slider::new(&mut self.prefs.mini_opacity, 60..=100)
                        .suffix("%")
                        .text("Pinned Mini opacity"),
                );
                ui.checkbox(&mut self.prefs.mini_dense, "Single-line Mini rows");
                if self.prefs.mini_height.is_some()
                    && ui.button("Fit Mini height automatically").clicked()
                {
                    self.prefs.mini_height = None;
                }
                ui.add(
                    egui::Slider::new(&mut self.prefs.interval, 2..=30)
                        .text("Refresh interval (seconds)"),
                );
                ui.weak("Mini and minimized windows refresh at most once every 10 seconds.");
            }
            SettingsSection::Hosts => self.profile_settings(ui),
            SettingsSection::Notifications => self.notification_settings(ui),
            SettingsSection::Terminal => {
                ui.add(
                    egui::Slider::new(&mut self.prefs.font_size, 11.0..=24.0)
                        .text("Terminal text size"),
                );
                if cfg!(target_os = "linux") {
                    if let Some(term) = &self.launch_terminal {
                        ui.label(format!("External terminal for this launch · {term}"));
                        if ui.button("Use saved terminal instead").clicked() {
                            self.launch_terminal = None;
                        }
                    }
                    field(
                        ui,
                        "Saved external terminal",
                        &mut self.prefs.terminal,
                        "Executable supporting -e",
                    );
                    if self.prefs.terminal.trim().is_empty() {
                        ui.colored_label(
                            GOLD,
                            "Enter an executable name or path before opening an external terminal.",
                        );
                    }
                    if ui.button("Reset external terminal").clicked() {
                        self.prefs.terminal = connect::default_terminal();
                    }
                }
                ui.checkbox(&mut self.prefs.restore_tabs, "Restore open tabs on startup");
                ui.checkbox(
                    &mut self.prefs.reconnect,
                    "Reconnect saved SSH profiles on startup",
                );
                ui.colored_label(DIM, "Only saved profiles and the default local host retain tabs and protection. Locks survive with tab restore off. No terminal contents or input are saved.");
                ui.weak("Saved local hosts and hosts in a valid launch file connect automatically. Restored tabs wait for you to open them.");
                ui.checkbox(
                    &mut self.prefs.protect_new,
                    "Protect new sessions from being killed in MuxRoost",
                );
            }
            SettingsSection::Shortcuts => self.desktop_settings(ui),
        }
    }

    fn notification_settings(&mut self, ui: &mut Ui) {
        ui.checkbox(&mut self.prefs.quiet, "Quiet mode");
        ui.colored_label(
            DIM,
            "Keep attention badges visible and suppress desktop notifications.",
        );
        if ui.button("Notification history").clicked() {
            self.dialog = Some(Dialog::History);
        }
        let policy = &mut self.prefs.notifications;
        ui.checkbox(&mut policy.waiting, "Waiting for input");
        ui.checkbox(&mut policy.errors, "Agent errors");
        ui.checkbox(&mut policy.finished, "Turn ended (idle or done)");
        ui.add(
            egui::Slider::new(&mut policy.cooldown, 1..=300)
                .suffix(" s")
                .text("Per-host cooldown"),
        );
        ui.weak(
            "Desktop alerts can show the agent, session and host display name on your lock screen.",
        );
        ui.weak("Turn endings have a separate cooldown. Errors can interrupt the waiting cooldown. Quiet mode and session mute take priority.");
        ui.collapsing("Agent status and setup", |ui| {
            ui.label("Codex, Claude Code, nax and OpenCode are detected automatically from visible tmux prompts. Estimates can be wrong. Visible background work can extend an idle event.");
            ui.weak("Optional hooks — review these examples on the tmux host before merging.");
            ui.weak("1. Save the helper as ~/.config/muxroost/v1/status.py on the agent host. Requires Python 3 and tmux.");
            if ui.button("Copy status.py").clicked() {
                ui.ctx().copy_text(include_str!("../integrations/v1/status.py").into());
            }
            ui.weak("2. Merge Codex or Claude Code hook arrays, or save the OpenCode plugin as muxroost.js.");
            ui.horizontal_wrapped(|ui|{
                for (name,example) in [
                    ("Copy Codex hooks",include_str!("../integrations/v1/codex.json")),
                    ("Copy Claude Code hooks",include_str!("../integrations/v1/claude.json")),
                    ("Copy OpenCode plugin",include_str!("../integrations/v1/muxroost.mjs"))
                ] {
                    if ui.button(name).clicked(){ ui.ctx().copy_text(example.into()); }
                }
            });
            ui.weak("For Codex hooks, start each pane with codex --no-daemon and review /hooks. Shared servers can inherit another pane’s ID. Unverified events are ignored.");
            ui.weak("For OpenCode 2, run opencode --standalone in each pane so the plugin uses that pane’s tmux environment.");
            ui.weak("3. Start a turn and check its pane preview. Active and quiet describe tmux activity only.");
            let mut count = 0;
            for server in self.servers.iter().filter(|s| s.online()) {
                for pane in &server.panes {
                    if pane.source().is_some(){
                        let source = pane.status_source();
                        count+=1;
                        ui.colored_label(tone(pane.state()),format!("{} · {} · %{} · {source} · {}",self.prefs.host_label(&server.host),pane.title,pane.pane,pane.state()));
                    }
                }
            }
            if count==0 {ui.weak("No agent states in the current inventory.");}
        });
    }

    fn profile_settings(&mut self, ui: &mut Ui) {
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
                    if theme::text_input(
                        ui,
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
                        self.dialog = Some(Dialog::Forget { host, focus: true });
                    }
                })
            });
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
        if !self.can_preview(id, pane) {
            self.notice
                .warn("The session changed or disconnected. Refresh before opening it.");
            return None;
        }
        let key = Key::of(id, pane);
        if !self.tabs.get_mut(&key).is_some_and(Tab::live) {
            let tab = match Tab::open(
                pane.title.clone(),
                &self.servers[id].host,
                pane,
                ctx.clone(),
                self.runtime.handle().clone(),
            ) {
                Ok(tab) => tab,
                Err(reason) => {
                    self.notice
                        .error(format!("Cannot start terminal. {reason}"));
                    return None;
                }
            };
            self.tabs.insert(key, tab);
        }
        Some(key)
    }

    fn attach_tab(&mut self, id: usize, pane: &Pane, ctx: &egui::Context, split: bool) {
        let Some(key) = self.ensure_terminal(id, pane, ctx) else {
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

    fn terminal_chooser(&mut self, ui: &mut Ui, split: bool, compact: bool) {
        // egui returns the menu contents only while it closes. Note it ourselves.
        let mut open = false;
        let label = if split {
            "Split"
        } else if self.workspace.primary.is_some() {
            "Open…"
        } else {
            "Open session…"
        };
        let menu = ui.menu_button(label, |ui| {
            open = true;
            ui.set_max_width(280.);
            if compact {
                self.terminal_chooser(ui, true, false);
                if let Some(primary) = self.workspace.primary {
                    if self.workspace.secondary.is_some() && ui.button("Single pane").clicked() {
                        self.workspace.open(primary);
                        ui.close_menu();
                    }
                }
                ui.separator();
                ui.weak("Open terminal");
            }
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
                        let pane = row.representative();
                        // A poll can replace this row while the pointer is down.
                        if ui
                            .push_id(("choose-session", split, row.key), |ui| {
                                ui.button(format!("{} / {}", self.target_host(id), pane.title))
                            })
                            .inner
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
        self.chooser_open |= open;
        menu.response.on_hover_text(if split {
            "Split with…"
        } else {
            "Open terminal"
        });
    }

    fn tab_strip(&mut self, ui: &mut Ui, wide: bool) {
        ui.horizontal(|ui| {
            let dashboard = if self.workspace.primary.is_some() {
                theme::tool_button(ui, theme::ToolIcon::Dashboard, "Dashboard", true)
            } else {
                ui.selectable_label(!self.settings, "Dashboard")
            };
            if dashboard.clicked() {
                self.workspace.dashboard();
                self.settings = false;
                self.host_drawer = false;
            }
            if wide && self.workspace.primary.is_some() {
                let label = if self.expanded {
                    "Show sidebar"
                } else {
                    "Expand workspace"
                };
                if theme::tool_button(ui, theme::ToolIcon::Sidebar(self.expanded), label, true)
                    .clicked()
                {
                    self.expanded = !self.expanded;
                }
            }
            let compact = self.workspace.primary.is_some() && ui.available_width() < 200.;
            self.terminal_chooser(ui, false, compact);
            if let Some(primary) = self.workspace.primary.filter(|_| !compact) {
                self.terminal_chooser(ui, true, false);
                if self.workspace.secondary.is_some()
                    && theme::tool_button(ui, theme::ToolIcon::Single, "Single pane", true)
                        .clicked()
                {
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
                .min_scrolled_width(12.)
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
                                                self.servers[k.host].online()
                                                    && lifecycle::matches_session(
                                                        saved,
                                                        &self.servers[k.host].host,
                                                        p,
                                                    )
                                            })
                                            .map(|p| (k, p))
                                    }) {
                                        if ui
                                            .push_id(("open-saved", saved), |ui| {
                                                ui.button(format!("Open {name}"))
                                            })
                                            .inner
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
                                            .push_id(("connect-saved", saved), |ui| {
                                                ui.add_enabled(
                                                    ready,
                                                    egui::Button::new(format!("Connect {name}")),
                                                )
                                            })
                                            .inner
                                            .clicked()
                                        {
                                            connect = Some(saved.host.clone());
                                        }
                                    }
                                    if tab_close(ui, saved, &format!("Dismiss {name}")).clicked() {
                                        dismiss = Some(saved.clone());
                                    }
                                    continue;
                                }
                            };
                            let host = self.target_host(key.host);
                            let Some(tab) = self.tabs.get_mut(&key) else {
                                continue;
                            };
                            let status = tab_status(key, &self.servers[key.host], tab.live());
                            let name = tab.name.clone();
                            let label = if self.workspace.order.iter().any(|k| {
                                *k != key
                                    && self.tabs.get(k).is_some_and(|other| other.name == name)
                            }) {
                                format!("{host} / {name}")
                            } else {
                                name.clone()
                            };
                            let (dot, _) =
                                ui.allocate_exact_size(vec2(9., 9.), egui::Sense::hover());
                            ui.painter().circle_filled(dot.center(), 4., tone(status));
                            if ui
                                .push_id(("select-tab", key), |ui| {
                                    ui.selectable_label(self.workspace.focus == Some(key), label)
                                })
                                .inner
                                .on_hover_text(format!("{host} / {name} · {status}"))
                                .clicked()
                            {
                                select = Some(key);
                            }
                            let label = format!("Detach {host} / {name}");
                            let close = tab_close(ui, key, &label);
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

    fn live_pane(&self, key: Key) -> Option<&Pane> {
        let s = self.servers.get(key.host)?;
        s.panes.iter().find(|p| Key::of(s.slot, p) == key)
    }

    pub(crate) fn kill_target(&self, confirmed: Option<Key>) -> Option<Pane> {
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

    fn session_actions(&mut self, ui: &mut Ui, key: Key, host: &str) {
        let mut open = false;
        let menu = ui.menu_button("•••", |ui| {
            open = true;
            ui.spacing_mut().item_spacing.y = 3.;
            let id = key.host;
            let protected = self.protected(key);
            let can_kill = self.kill_target(Some(key)).is_some();
            if let Some(pane) = self.live_pane(key).cloned() {
                let s = &mut self.servers[id];
                if ui
                    .add_enabled(
                        !s.busy && s.creation.is_none(),
                        egui::Button::new("Rename session…"),
                    )
                    .clicked()
                {
                    self.dialog = Some(Dialog::Rename {
                        key,
                        epoch: s.epoch,
                        original: pane.title.clone(),
                        name: pane.title.clone(),
                        focus: true,
                    });
                    ui.close_menu();
                }
                let muted = s.muted.contains(&key.session);
                if ui.button(if muted { "Unmute" } else { "Mute" }).clicked() {
                    toggle_mark(&mut s.muted, &mut self.prefs.mutes, &s.host, key);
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
                    .add_enabled(
                        !s.busy && s.creation.is_none(),
                        egui::Button::new("+ Window"),
                    )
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
        self.chooser_open |= open;
        let label = match self.live_pane(key) {
            Some(pane) => format!("Actions for {} on {host}", pane.title),
            None => format!("Actions for session ${} on {host}", key.session),
        };
        menu.response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label.clone())
        });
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
            self.notice
                .warn("Kill cancelled because the target is no longer available.");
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

    fn session_table(&mut self, ui: &mut Ui, page: f32) {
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
        // Stable, so equal rows keep their host and session order.
        rows.sort_by_key(|row| (!row.needs, !row.pinned));
        let keys: Vec<_> = rows.iter().map(|row| row.key).collect();
        let previous_selection = self.preview_key;
        self.preview_key = selection(self.preview_key, &keys);
        if rows.is_empty() {
            self.watch = None;
            self.empty_state(ui);
            return;
        }
        let navigation = std::mem::take(&mut self.navigation);
        let index = keys
            .iter()
            .position(|k| Some(*k) == self.preview_key)
            .unwrap_or(0)
            .saturating_add_signed(navigation.rows)
            .min(rows.len() - 1);
        let selected = &rows[index];
        self.preview_key = Some(selected.key);
        // A refresh may have removed the highlighted session before Enter.
        let mut open = (navigation.open
            && (navigation.rows != 0 || previous_selection == self.preview_key))
            .then(|| (selected.key.host, selected.representative()));
        let areas = split::show(ui, page, rows.len(), &mut self.prefs.split);
        // Beside the preview the table is narrow. Keep the host and drop the
        // command and activity, as in a small window.
        let viewport = if areas.beside {
            areas.list.width().max(511.)
        } else {
            ui.ctx().screen_rect().width()
        };
        {
            let ui = &mut split::child(ui, "session-list", areas.list);
            ui.spacing_mut().item_spacing = vec2(4., 0.);
            ui.spacing_mut().button_padding.x = 8.;
            ui.horizontal(|ui| {
                table_cells(ui, viewport, None, false);
            });
            let height = (areas.list.height() - split::HEADER).max(split::ROW);
            let mut scroll = ScrollArea::vertical()
                .id_salt("sessions")
                .auto_shrink([false, true])
                .max_height(height);
            if navigation.rows != 0 {
                let id = ui.make_persistent_id(egui::Id::new("sessions"));
                let current = egui::scroll_area::State::load(ui.ctx(), id)
                    .unwrap_or_default()
                    .offset
                    .y;
                let top = index as f32 * split::ROW;
                scroll = scroll.vertical_scroll_offset(
                    current.clamp((top + split::ROW - height).max(0.), top),
                );
            }
            scroll.show_rows(ui, split::ROW, rows.len(), |ui, range| {
                for row in &rows[range] {
                    let key = row.key;
                    let pane = row.representative();
                    ui.push_id(key, |ui| {
                        ui.horizontal(|ui| {
                            let protected = self.protected(key);
                            let host = self.target_host(key.host);
                            let response = table_cells(
                                ui,
                                viewport,
                                Some((row, &self.servers[key.host], protected, &host)),
                                self.preview_key == Some(key),
                            );
                            if response.clicked() {
                                self.preview_key = Some(key);
                            }
                            if response.double_clicked() {
                                if self.first_row_click.take() == Some(key) {
                                    open = Some((key.host, pane));
                                }
                            } else if response.clicked_by(egui::PointerButton::Primary) {
                                self.first_row_click = Some(key);
                            }
                            let star = if row.pinned {
                                Text::new("★").color(GOLD)
                            } else {
                                Text::new("☆").color(DIM)
                            };
                            let action = if row.pinned { "Unpin" } else { "Pin" };
                            let star = ui
                                .add_sized([36., 36.], egui::Button::new(star).frame(false))
                                .on_hover_text(format!("{action} session"));
                            star.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::WidgetType::Button,
                                    true,
                                    format!("{action} {} on {host}", pane.title),
                                )
                            });
                            if star.clicked() {
                                let s = &mut self.servers[key.host];
                                toggle_mark(&mut s.favorites, &mut self.prefs.pins, &s.host, key);
                            }
                            self.session_actions(ui, key, &host);
                        })
                    });
                }
            });
        }
        if let Some((id, pane)) = open {
            self.open_tab(id, pane, ui.ctx());
        } else if let Some(row) = rows.iter().find(|r| Some(r.key) == self.preview_key) {
            self.preview(
                &mut split::child(ui, ("session-preview", row.key), areas.preview),
                row,
            );
        }
    }

    fn dashboard(&mut self, ui: &mut Ui, page: f32) {
        if self.settings {
            self.settings(ui);
            return;
        }
        self.notice.show(ui);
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
        let mut new_session = false;
        ui.horizontal_wrapped(|ui| {
            let search = theme::text_input(
                ui,
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Search sessions and commands    /")
                    .desired_width(250.),
            );
            ui.ctx().accesskit_node_builder(search.id, |node| {
                node.set_label("Search sessions and commands");
            });
            if shortcut {
                search.request_focus();
            }
            if !self.filter.is_empty() && ui.button("Clear").clicked() {
                self.filter.clear();
            }
            // A host page has its own button beside Refresh.
            if self.scope.host().is_none() {
                let ready = (0..self.servers.len()).any(|id| self.can_create(id));
                new_session = ui
                    .add_enabled(ready, egui::Button::new("New session"))
                    .on_hover_text(format!("{}+Shift+{}", mini::OPEN_MOD, self.session_key()))
                    .on_disabled_hover_text(
                        "Needs a connected host with no pending request or creation",
                    )
                    .clicked();
            }
        });
        if new_session {
            self.new_session(ui.ctx());
        }
        let mut task = None;
        let mut disconnect = None;
        let mut edit = false;
        let mut reconcile = false;
        let session_key = self.session_key();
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
                    if let Some(retry) = s.retry_status(Instant::now()) {
                        if !s.paused && s.pending.is_none() {
                            ui.ctx().request_repaint_after(Duration::from_secs(1));
                        }
                        ui.colored_label(GOLD, retry);
                    }
                    if let Some(at)=s.last_seen{ui.colored_label(DIM,format!("Last sync {}",age(ui.ctx(), at)));}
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
                    if s.online() && !s.busy && s.creation.is_none() && ui.button("New session").on_hover_text(format!("{}+Shift+{}",mini::OPEN_MOD,session_key)).clicked(){self.create=Some(id);self.name.clear();}
                    if ui.button("Disconnect").on_hover_text("Stop monitoring and detach embedded tabs").clicked(){disconnect=Some(id);}

                });
                if self.create==Some(id){
                    if self.servers.iter().filter(|server| server.online()).count() > 1 {
                        egui::ComboBox::from_id_salt("new-session-host").selected_text(self.prefs.host_label(&s.host)).show_ui(ui, |ui| {
                            for (host, server) in self.servers.iter().enumerate().filter(|(_,server)| server.online() && server.creation.is_none()){
                                if ui.selectable_label(host==id,self.prefs.host_label(&server.host)).clicked(){
                                    self.scope=Scope::Host(host);
                                    self.create=Some(host);
                                }
                            }
                        });
                    }
                    ui.horizontal_wrapped(|ui|{
                        let field = theme::text_input(ui, egui::TextEdit::singleline(&mut self.name).id(egui::Id::new("new-session-name")).hint_text("Session name (optional)").desired_width(205.));
                        if field.gained_focus(){field.scroll_to_me(None);}
                        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let cancel = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape));
                        let name=self.name.trim();
                        let ok=name.is_empty()||(remote::session_name(name));
                        let ready = ok && !s.busy && s.online() && s.creation.is_none() && self.create == Some(id);
                        if ui.add_enabled(ready,primary("Create")).clicked() || (enter && ready && !cancel){
                            task=Some((id,if name.is_empty(){Task::Create(None)}else{Task::NewSession(name.into())}));
                            self.create=None;
                        }
                        if ui.button("Cancel").clicked() || cancel {self.create=None;}
                        if !ok{ui.colored_label(RED,"Start with a letter or digit. Use up to 128 ASCII letters, digits, underscores or hyphens.");}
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
        self.session_table(ui, page);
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
        let mut panes = Vec::with_capacity(2);
        for (key, rect) in layout.panes() {
            let bounds = rect.shrink(4.);
            let mut header = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("actions", key))
                    .max_rect(bounds),
            );
            header.set_clip_rect(ui.clip_rect().intersect(bounds));
            theme::toolbar_spacing(&mut header);
            let bar = header.horizontal(|ui| {
                let host = self.target_host(key.host);
                self.session_actions(ui, key, &host);
                let protected = self.protected(key);
                let tab = self.tabs.get_mut(&key)?;
                let same_host = layout
                    .secondary
                    .is_some_and(|other| other.host == layout.primary.host);
                Some(tab.controls(ui, &host, same_host.then_some(key.session), protected))
            });
            if let Some(actions) = bar.inner {
                if actions.find {
                    self.open_find(key, ui.ctx());
                }
                panes.push((key, rect, bar.response.rect.bottom() + 3., actions));
            }
        }
        if self.workspace.primary != Some(layout.primary)
            || self.workspace.secondary != layout.secondary
        {
            return;
        }
        let overlay =
            overlay || self.chooser_open || (self.confirmation.is_some() || self.dialog.is_some());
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
        let mut reconnect = None;
        for (key, rect, top, actions) in panes {
            let resume = self.resume_label(key);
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
            bounds.min.y = top;
            if !bounds.is_positive() {
                continue;
            }
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt(key).max_rect(bounds));
            child.set_clip_rect(ui.clip_rect().intersect(bounds));
            if resume_bar(&mut child, resume) {
                reconnect = Some(key);
            }
            tab.show_body(
                &mut child,
                target == Some(key),
                self.prefs.font_size,
                1.,
                actions,
            );
        }
        // Replace the client after this frame's input was routed, so nothing
        // typed or clicked now can reach the new attachment.
        if let Some(key) = reconnect {
            self.reattach(key, ui.ctx());
        }
    }

    // None while connected. Otherwise explain the state and say whether the
    // original session can be attached again.
    pub(crate) fn resume_label(&mut self, key: Key) -> Option<(&'static str, bool)> {
        if self.tabs.get_mut(&key)?.live() {
            return None;
        }
        let server = &self.servers[key.host];
        Some(if !server.online() || server.paused {
            ("Disconnected. The host is offline.", false)
        } else if self.live_pane(key).is_some() {
            ("Disconnected. The session is still running.", true)
        } else {
            ("Disconnected. The session has ended.", false)
        })
    }

    pub(crate) fn reattach(&mut self, key: Key, ctx: &egui::Context) {
        if let Some(pane) = self.live_pane(key).cloned() {
            self.ensure_terminal(key.host, &pane, ctx);
            ctx.request_repaint();
        }
    }

    pub(crate) fn session_key(&self) -> char {
        // Preserve existing custom Mini, Pin and Back bindings.
        ['N', 'T', 'S', 'A']
            .into_iter()
            .find(|k| !self.prefs.shortcuts.contains(k))
            .unwrap()
    }

    pub(crate) fn close_key(&self) -> char {
        ['W', 'D', 'K', 'X']
            .into_iter()
            .find(|k| !self.prefs.shortcuts.contains(k))
            .unwrap()
    }

    // Intercept navigation before egui turns Tab and arrows into widget focus moves.
    pub(crate) fn navigation_input(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        self.navigation = Navigation::default();
        if !input.focused
            || (self.confirmation.is_some() || self.dialog.is_some())
            || self.host_drawer
            || self.chooser_open
            || ctx.memory(|m| m.any_popup_open())
        {
            return;
        }
        if self.mini.is_some() {
            self.mini_navigation_input(input);
            return;
        }
        let dashboard = self.workspace.primary.is_none();
        let table = dashboard
            && !self.settings
            && !self.adding
            && self.create.is_none()
            && !other_keyboard_focus(ctx);
        let cycle = self.prefs.cycle_tabs
            && !self.workspace.order.is_empty()
            && (!dashboard || (!self.settings && !self.adding && self.create.is_none()));
        input.events.retain(|event| {
            let egui::Event::Key {
                key,
                physical_key,
                modifiers,
                pressed,
                repeat,
                ..
            } = event
            else {
                return true;
            };
            if cycle
                && (*key == egui::Key::Tab || *physical_key == Some(egui::Key::Tab))
                && modifiers.ctrl
                && !modifiers.mac_cmd
                && !modifiers.alt
            {
                if *pressed && !repeat {
                    self.navigation.tabs += if modifiers.shift { -1 } else { 1 };
                }
                return false;
            }
            if table && modifiers.is_none() && *pressed {
                match key {
                    egui::Key::ArrowDown => self.navigation.rows += 1,
                    egui::Key::ArrowUp => self.navigation.rows -= 1,
                    egui::Key::Enter => self.navigation.open |= !repeat,
                    _ => return true,
                }
                return false;
            }
            true
        });
    }

    fn cycle_terminal(&mut self, ctx: &egui::Context, offset: isize) {
        // Saved tabs keep their strip positions even when reopened out of order.
        let mut keys = self.workspace.order.clone();
        if keys.is_empty() {
            return;
        }
        keys.sort_by_key(|&key| {
            let saved = self.reference(key);
            self.prefs
                .tabs
                .iter()
                .position(|s| *s == saved)
                .unwrap_or(usize::MAX)
        });
        let index = keys
            .iter()
            .position(|k| Some(*k) == self.workspace.focus)
            .map(|i| i as isize)
            .unwrap_or(if offset > 0 { -1 } else { 0 });
        let next = keys[(index + offset).rem_euclid(keys.len() as isize) as usize];
        if Some(next) == self.workspace.primary || Some(next) == self.workspace.secondary {
            self.workspace.focus = Some(next);
        } else {
            self.workspace.open(next);
        }
        ctx.memory_mut(|m| m.request_focus(terminal_id()));
    }

    fn workspace_shortcuts(&mut self, ctx: &egui::Context) {
        let offset = std::mem::take(&mut self.navigation.tabs);
        if offset != 0 && self.mini.is_none() {
            self.cycle_terminal(ctx, offset);
            return;
        }
        if (self.confirmation.is_some() || self.dialog.is_some())
            || self.host_drawer
            || self.chooser_open
            || ctx.memory(|m| m.any_popup_open())
            || other_keyboard_focus(ctx)
        {
            return;
        }
        let new_key = egui::Key::from_name(&self.session_key().to_string()).unwrap();
        let mut new_session = false;
        let close_key = egui::Key::from_name(&self.close_key().to_string()).unwrap();
        let current = match &self.mini {
            Some(mini) => mini.terminal,
            None => self.workspace.focus,
        };
        let mut close = false;
        let mut find = false;

        ctx.input_mut(|i| {
            if !i.focused {
                return;
            }
            i.events.retain(|event| {
                let egui::Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    repeat,
                    ..
                } = event
                else {
                    return true;
                };
                if current.is_some()
                    && *key == egui::Key::F
                    && modifiers.matches_exact(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT)
                {
                    find |= !repeat;
                } else if *key == new_key
                    && modifiers.matches_exact(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT)
                {
                    new_session |= !repeat;
                } else if current.is_some()
                    && *key == close_key
                    && modifiers.matches_exact(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT)
                {
                    // Consume the shortcut even if its original target just disappeared.
                    close |= !repeat && !self.navigation.suppress_close;
                } else {
                    return true;
                }
                false
            });
        });
        if find {
            if let Some(key) = current {
                self.open_find(key, ctx);
            }
        } else if new_session {
            self.new_session(ctx);
        } else if close {
            if let Some(key) = current {
                if self.mini.is_some() {
                    self.back_to_list(ctx);
                }
                self.detach(key);
            }
        }
    }

    fn new_session(&mut self, ctx: &egui::Context) {
        if self.mini.is_some() {
            self.resize(ctx);
        }
        let target = self
            .workspace
            .focus
            .map(|k| k.host)
            .or(self.scope.host())
            .or_else(|| {
                self.servers
                    .iter()
                    .position(|s| s.online() && !s.busy && s.creation.is_none())
            });
        if self.create != target {
            self.name.clear();
        }
        self.home(target);
        if let Some(id) =
            target.filter(|&id| self.servers[id].online() && self.servers[id].creation.is_none())
        {
            self.create = Some(id);
            ctx.memory_mut(|m| m.request_focus(egui::Id::new("new-session-name")));
        } else {
            self.notice.warn(
                "Connect to a host and resolve any pending creation before starting a session.",
            );
        }
    }

    // The count and the list it opens always agree. History stays in the sidebar.
    fn show_attention(&mut self) {
        self.home(None);
        self.scope = Scope::Attention;
    }

    pub(crate) fn open_find(&mut self, key: Key, ctx: &egui::Context) {
        if let Some(tab) = self.tabs.get(&key) {
            self.dialog = Some(Dialog::Find(key, tab.find(ctx)));
        }
    }

    fn history_target(&self, entry: &alerts::Entry) -> Option<&Pane> {
        let s = self.servers.get(entry.key.host)?;
        if s.epoch != entry.epoch || !s.online() || s.paused {
            return None;
        }
        self.live_pane(entry.key)
    }

    fn notification_history(&mut self, ui: &mut Ui) -> bool {
        let mut close = false;
        ui.horizontal_wrapped(|ui| {
            ui.heading("Notification history");
            if ui
                .add_enabled(!self.notifications.is_empty(), egui::Button::new("Clear"))
                .clicked()
            {
                self.notifications.clear();
            }
            close = ui.button("Close").clicked();
        });
        ui.weak("Last 100 unmuted events since launch, including quiet mode. Desktop alert filters do not hide history.");
        if self.notifications.is_empty() {
            ui.label("No notification events recorded since launch.");
            if self
                .servers
                .iter()
                .enumerate()
                .any(|(id, s)| attention(id, s) > 0)
                && ui.button("View current alerts").clicked()
            {
                self.show_attention();
                close = true;
            }
        }
        let mut open = None;
        ScrollArea::vertical()
            .max_height(ui.ctx().screen_rect().height() * 0.56)
            .show(ui, |ui| {
                for entry in &self.notifications {
                    let key = entry.key;
                    let pane = self.history_target(entry);
                    ui.separator();
                    ui.push_id((key, entry.at), |ui| {
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(pane.is_some(), egui::Button::new("Open"))
                                .on_disabled_hover_text(
                                    "The original session is no longer connected",
                                )
                                .clicked()
                            {
                                open = pane.map(|p| (key.host, p.clone()));
                            }
                            ui.vertical(|ui| {
                                ui.add(egui::Label::new(&entry.message).truncate())
                                    .on_hover_text(&entry.message);
                                ui.weak(format!(
                                    "{} · {}",
                                    self.prefs.host_label(&self.servers[key.host].host),
                                    age(ui.ctx(), entry.at)
                                ));
                            });
                        })
                    });
                }
            });
        if let Some((id, pane)) = open {
            self.open_tab(id, &pane, ui.ctx());
            close = true;
        }
        close
    }

    fn rename_dialog(
        &mut self,
        ui: &mut Ui,
        key: Key,
        epoch: u64,
        original: &str,
        name: &mut String,
        focus: &mut bool,
    ) -> bool {
        ui.heading("Rename session");
        let server = &self.servers[key.host];
        let Some(pane) = self
            .live_pane(key)
            .filter(|p| server.epoch == epoch && p.title == original)
            .cloned()
        else {
            self.notice
                .warn("Rename cancelled. The original session is no longer available.");
            return true;
        };
        ui.add(
            egui::Label::new(format!(
                "{} · ${} · {}",
                server.host.label(),
                key.session,
                original
            ))
            .truncate(),
        );
        let field = theme::text_input(ui, egui::TextEdit::singleline(name));
        let enter = !*focus && field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if std::mem::take(focus) {
            field.request_focus();
        }
        let target = name.trim();
        if !remote::session_name(target) {
            ui.colored_label(GOLD, "Start with a letter or digit. Use up to 128 ASCII letters, digits, underscores or hyphens.");
        } else if target != original && server.panes.iter().any(|p| p.title == target) {
            ui.colored_label(GOLD, "That session name is already in use.");
        }
        let ready = server.can_rename(&pane, target);
        let (cancel, submit) = ui
            .horizontal(|ui| {
                (
                    ui.button("Cancel").clicked(),
                    ui.add_enabled(ready, primary("Rename")).clicked(),
                )
            })
            .inner;
        if cancel || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            return true;
        }
        if ready && (submit || enter) {
            self.start(key.host, Task::Rename(pane, target.to_owned()), ui.ctx());
            return true;
        }
        false
    }

    fn existing_profile_dialog(
        &mut self,
        ui: &mut Ui,
        saved: &Host,
        connect: bool,
        focus: &mut bool,
    ) -> bool {
        if !self.prefs.saved.contains(saved) {
            return true;
        }
        let replacing = self.form.original.as_ref() == Some(saved);
        ui.heading(if replacing {
            "Replace saved profile?"
        } else {
            "Destination already saved"
        });
        if let Some(name) = self.prefs.display_name(saved) {
            ui.strong(name);
        }
        ui.label(saved.label());
        let path = saved.tmux_path.as_deref().unwrap_or("Automatic");
        ui.label(format!("Saved tmux executable · {path}"));
        if replacing {
            let path = self.form.path.trim();
            ui.label(format!(
                "New tmux executable · {}",
                if path.is_empty() { "Automatic" } else { path }
            ));
            ui.label("Replacing this profile can remove restored tabs. Running tmux sessions will continue.");
        } else {
            ui.label("The saved name, group, executable and restored tabs will stay unchanged. Edit the saved profile to make changes.");
        }
        ui.horizontal_wrapped(|ui| {
            let cancel = ui.button("Cancel");
            if std::mem::take(focus) {
                cancel.request_focus();
            }
            if cancel.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                return true;
            }
            if replacing {
                if ui
                    .button(if connect {
                        "Replace and connect"
                    } else {
                        "Replace profile"
                    })
                    .clicked()
                {
                    if let Ok(host) = self.form.host() {
                        if saved.same_destination(&host) {
                            self.submit_profile(host, true, connect);
                        }
                    }
                    return true;
                }
            } else {
                if connect && ui.button("Connect saved profile").clicked() {
                    self.submit_profile(saved.clone(), false, true);
                    return true;
                }
                if ui.button("Edit saved profile").clicked() {
                    self.edit_profile(saved);
                    return true;
                }
            }
            false
        })
        .inner
    }

    fn forget_dialog(&mut self, ui: &mut Ui, host: &Host, focus: &mut bool) -> bool {
        ui.heading(format!("Forget {}?", self.prefs.host_label(host)));
        ui.label(host.label());
        let saved = self.snapshot();
        let count = |items: &[SavedKey]| items.iter().filter(|r| &r.host == host).count();
        let records = [
            plural(count(&saved.tabs), "tab"),
            plural(count(&saved.locks), "lock"),
            plural(count(&saved.pins), "pin"),
            plural(count(&saved.mutes), "mute"),
        ]
        .join(", ");
        ui.label("Remove this profile, its group, display name and saved records?");
        ui.label(records);
        ui.label(
            "Pending creation records will also be removed. Running tmux sessions will continue.",
        );
        ui.horizontal_wrapped(|ui| {
            let cancel = ui.button("Cancel");
            if std::mem::take(focus) {
                cancel.request_focus();
            }
            if cancel.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                return true;
            }
            if ui.button(Text::new("Forget profile").color(RED)).clicked() {
                self.forget(host);
                return true;
            }
            false
        })
        .inner
    }

    fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let id = match &dialog {
            Dialog::Find(key, _) => egui::Id::new(("find-terminal", key)),
            Dialog::Rename { key, .. } => egui::Id::new(("rename-session", key)),
            Dialog::ExistingProfile { .. } => egui::Id::new("existing-profile"),
            Dialog::Forget { .. } => egui::Id::new("forget-profile"),
            Dialog::History => egui::Id::new("notification-history"),
        };
        let response = egui::Modal::new(id).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 48.).clamp(180., 720.));
            match &mut dialog {
                Dialog::History => self.notification_history(ui),
                Dialog::ExistingProfile {
                    saved,
                    connect,
                    focus,
                } => self.existing_profile_dialog(ui, saved, *connect, focus),
                Dialog::Forget { host, focus } => self.forget_dialog(ui, host, focus),
                Dialog::Rename {
                    key,
                    epoch,
                    original,
                    name,
                    focus,
                } => self.rename_dialog(ui, *key, *epoch, original, name, focus),
                Dialog::Find(key, find) => {
                    let Some(tab) = self.tabs.get(key) else {
                        return true;
                    };
                    ui.add(
                        egui::Label::new(Text::new(format!("Find · {}", tab.name)).strong())
                            .truncate(),
                    );
                    find.show(ui)
                }
            }
        });
        if !response.inner
            && !response.should_close()
            && !ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.dialog = Some(dialog);
        } else {
            ctx.request_repaint();
        }
    }

    pub fn render(&mut self, ctx: &egui::Context) {
        // egui counts clicks across widgets. Only a first click on a session
        // row can arm a double-click, even if polling reorders the list.
        if ctx.input(|i| {
            i.pointer.any_click()
                && !i
                    .pointer
                    .button_double_clicked(egui::PointerButton::Primary)
        }) {
            self.first_row_click = None;
        }
        if self.dialog.is_none() {
            self.window_shortcuts(ctx);
        }
        let before = self.workspace.focus;
        self.workspace_shortcuts(ctx);
        if self.mini.is_some() {
            self.mini_view(ctx);
            self.show_dialog(ctx);
            return;
        }
        self.fit_dashboard_after_display_change(ctx);
        let previous = self.terminal_layout.take();
        let opening = self.confirmation.is_none();
        let overlay_before = (self.confirmation.is_some() || self.dialog.is_some())
            || self.host_drawer
            || self.chooser_open
            || ctx.memory(|m| m.any_popup_open());
        let keyboard_before = other_keyboard_focus(ctx);
        let menu_open = std::mem::take(&mut self.chooser_open);
        let sidebar = theme::sidebar(ctx.screen_rect().width());
        if sidebar.is_some() {
            self.host_drawer = false;
        }
        // Escape closes an open menu before the drawer that holds it.
        if self.host_drawer && !menu_open && ctx.input(|input| input.key_pressed(egui::Key::Escape))
        {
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
        let in_terminal = self.workspace.primary.is_some();
        if in_terminal {
            egui::TopBottomPanel::top("terminal-tools")
                .frame(Frame::new().fill(CARD).inner_margin(4))
                .show(ctx, |ui| {
                    theme::toolbar_spacing(ui);
                    ui.horizontal(|ui| {
                        if sidebar.is_none()
                            && theme::icon_button(ui, theme::Icon::Hosts, "Hosts").clicked()
                        {
                            self.host_drawer = !self.host_drawer;
                        }
                        let width = ui.available_width();
                        let wide = width >= 660.;
                        let info =
                            format!("{} · {}", plural(total, "pane"), plural(needs, "alert"));
                        if wide
                            && ui
                                .button(Text::new(plural(needs, "alert")).color(if needs > 0 {
                                    GOLD
                                } else {
                                    DIM
                                }))
                                .on_hover_text(format!("Show sessions that need attention\n{info}"))
                                .clicked()
                        {
                            self.show_attention();
                        }
                        // Reserve the right edge before the tab scroller measures long titles.
                        let tabs_width = (ui.available_width()
                            - 4. * (28. + ui.spacing().item_spacing.x))
                            .max(1.);
                        ui.allocate_ui(vec2(tabs_width, 28.), |ui| {
                            ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
                            self.tab_strip(ui, sidebar.is_some());
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::icon_button(ui, theme::Icon::Minimize, "Minimize").clicked() {
                                ctx.send_viewport_cmd(Win::Minimized(true));
                            }
                            let settings =
                                theme::tool_button(ui, theme::ToolIcon::Settings, "Settings", true);
                            self.settings_badge(ui, &settings);
                            if settings.clicked() {
                                self.workspace.dashboard();
                                self.settings_section = SettingsSection::General;
                                self.settings = true;
                                self.host_drawer = false;
                            }
                            self.pin_tool(ui, false);
                            if theme::icon_button(
                                ui,
                                theme::Icon::Mini,
                                &format!("Mini · {}\n{info}", self.shortcut(0)),
                            )
                            .clicked()
                            {
                                self.resize(ctx);
                            }
                        });
                    });
                });
            if self.mini.is_some() {
                return;
            }
        } else {
            egui::TopBottomPanel::top("toolbar")
                .frame(Frame::new().fill(CARD).inner_margin(10))
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if sidebar.is_none()
                            && theme::icon_button(ui, theme::Icon::Hosts, "Hosts").clicked()
                        {
                            self.host_drawer = !self.host_drawer;
                        }
                        let compact = ui.ctx().screen_rect().width() < 640.;
                        if !compact {
                            theme::mark(ui);
                            ui.label(Text::new("MuxRoost").size(17.).strong().color(MINT));
                        }
                        if ui.ctx().screen_rect().width() >= 410. {
                            ui.label(plural(total, "pane"));
                        }
                        if ui
                            .button(Text::new(plural(needs, "alert")).color(if needs > 0 {
                                GOLD
                            } else {
                                DIM
                            }))
                            .on_hover_text("Show sessions that need attention")
                            .clicked()
                        {
                            self.show_attention();
                        }
                        if theme::icon_button(ui, theme::Icon::Mini, "Mini")
                            .on_hover_text(self.shortcut(0))
                            .clicked()
                        {
                            self.resize(ctx);
                        }
                        self.pin_tool(ui, !compact);
                        let settings = if compact {
                            theme::tool_button(ui, theme::ToolIcon::Settings, "Settings", true)
                        } else {
                            ui.button("Settings")
                        };
                        self.settings_badge(ui, &settings);
                        if settings.clicked() {
                            self.workspace.dashboard();
                            self.settings_section = SettingsSection::General;
                            self.settings = !self.settings;
                            self.host_drawer = false;
                        }
                        if theme::icon_button(ui, theme::Icon::Minimize, "Minimize").clicked() {
                            ctx.send_viewport_cmd(Win::Minimized(true));
                        }
                    });
                });
            if self.mini.is_some() {
                return;
            }
            egui::TopBottomPanel::top("tabs").show(ctx, |ui| {
                self.tab_strip(ui, sidebar.is_some());
            });
        }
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
                    let height = ui.available_height();
                    ScrollArea::vertical().show(ui, |ui| self.sidebar(ui, height));
                });
        }
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(BG)
                    .inner_margin(if in_terminal { 2 } else { 14 }),
            )
            .show(ctx, |ui| {
                if let Some(key) = self.workspace.primary {
                    self.notice.show(ui);
                    let layout = TerminalLayout {
                        primary: key,
                        secondary: self.workspace.secondary,
                        area: ui.available_rect_before_wrap(),
                        stacked: ctx.screen_rect().width() <= 720.,
                    };
                    self.terminal_layout = Some(layout);
                    let overlay = overlay_before
                        || (self.confirmation.is_some() || self.dialog.is_some())
                        || self.host_drawer
                        || self.chooser_open
                        || ctx.memory(|m| m.any_popup_open());
                    let suppress_input = keyboard_before
                        || other_keyboard_focus(ctx)
                        // A notice can move the area while someone is typing.
                        // Only a different client or split needs a pause.
                        || previous.is_none_or(|p| {
                            (p.primary, p.secondary, p.stacked)
                                != (layout.primary, layout.secondary, layout.stacked)
                        })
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
                    if self.settings {
                        self.settings_navigation(ui);
                    }
                    let page = ui.available_height();
                    ScrollArea::vertical()
                        .id_salt((
                            "page",
                            self.scope,
                            self.adding,
                            self.settings.then_some(self.settings_section),
                        ))
                        .show(ui, |ui| self.dashboard(ui, page));
                }
            });
        if self.host_drawer {
            let mut open = true;
            let screen = ctx.screen_rect();
            let height = (screen.height() - 72.).max(40.);
            egui::Window::new("Hosts")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .movable(false)
                .fixed_pos(screen.min + vec2(8., 8.))
                .fixed_size(vec2(220., height))
                .show(ctx, |ui| {
                    ui.set_max_width(220.);
                    ScrollArea::vertical()
                        .max_height(height)
                        .show(ui, |ui| self.sidebar(ui, height));
                });
            self.host_drawer &= open;
        }
        self.confirm_kill(ctx, opening);
        self.show_dialog(ctx);
        if self.workspace.primary.is_some() {
            self.watch = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_save_and_connect_preserves_profile_and_restored_tabs() {
        let ctx = egui::Context::default();
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let original = fixture_host();
        app.add(original.clone(), true);
        let pane = fixture_pane();
        inventory(&mut app, vec![pane.clone()]);
        let key = Key::of(0, &pane);
        app.workspace.open(key);
        app.tabs.insert(key, Tab::test_client(ctx));
        app.prefs.tabs.push(app.reference(key));
        app.prefs.set_display_name(&original, "Original");
        app.edit_profile(&original);
        app.form.path = "/opt/new/tmux".into();
        app.form.display_name = "Changed".into();
        app.form.group = "Build".into();
        let edited = app.form.host().unwrap();
        app.submit_profile(edited.clone(), true, true);
        assert!(app.notice.text().contains("Detach"));
        assert!(app.prefs.saved == [original.clone()]);
        assert_eq!(app.prefs.host_label(&original), "Original");
        assert!(app.prefs.tabs == [app.reference(key)]);
        assert!(app.form.host().unwrap() == edited);
        app.detach(key);
        app.submit_profile(edited.clone(), true, true);
        assert!(app.prefs.saved == [edited.clone()]);
        assert_eq!(app.prefs.host_label(&edited), "Changed");
        assert_eq!(app.prefs.group(&edited), "Build");
    }

    #[test]
    fn transient_inputs_never_enter_a_preferences_snapshot() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.add(fixture_host(), false);
        let mut pane = fixture_pane();
        pane.title = "private-session".into();
        pane.command = "private-command".into();
        pane.event = "working:codex-auto".into();
        inventory(&mut app, vec![pane.clone()]);
        pane.event = "waiting:codex-auto".into();
        inventory(&mut app, vec![pane.clone()]);
        assert!(!app.notifications.is_empty());
        app.watch(0, pane);
        app.watch.as_mut().unwrap().snapshot = "private-output".into();
        app.prefs.terminal = "saved-terminal".into();
        app.launch_terminal = Some("/private-terminal".into());
        assert_eq!(
            app.prefs
                .terminal_executable(app.launch_terminal.as_deref()),
            "/private-terminal"
        );
        assert_eq!(app.snapshot().terminal, "saved-terminal");
        app.form.alias = "private-form".into();
        app.filter = "private-query".into();
        app.servers[0].details = "private-details".into();
        let saved = toml::to_string(&app.snapshot()).unwrap();
        assert!(!saved.contains("private-"));
        assert!(!saved.contains("fixture.invalid"));
    }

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

    #[test]
    fn group_actions_reuse_live_connections_and_skip_unsaved_or_busy_hosts() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let a = fixture_host();
        let b = Host {
            socket: Some("other".into()),
            ..a.clone()
        };
        let c = Host {
            alias: "unsaved.invalid".into(),
            ..a.clone()
        };
        let targets = [a.clone(), b.clone(), c];
        app.prefs.remember(&a);
        app.prefs.remember(&b);
        app.group_action(&targets, true);
        assert_eq!(app.servers.len(), 2);
        app.servers[0].receive(vec![fixture_pane()], true);
        app.servers[1].busy = true;
        app.group_action(&targets, true);
        assert_eq!(app.servers[0].panes.len(), 1);
        app.group_action(&targets, false);
        assert_eq!(app.servers[0].status, "Disconnected");
        assert!(app.servers[1].busy);
        assert_eq!(app.prefs.saved.len(), 2);
        app.group_action(&targets, true);
        assert_eq!(app.servers.len(), 2);
        assert_eq!(app.servers[0].status, "Connecting");
        assert!(!app.servers[0].paused);
    }

    #[test]
    fn compact_tools_preserve_expanded_and_split_terminal_rows() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.prefs.font_size = 14.;
        app.adding = false;
        app.expanded = true;
        let mut server = Server::new(fixture_host());
        let first = fixture_pane();
        let second = Pane {
            session: 5,
            ..fixture_pane()
        };
        let a = Key::of(0, &first);
        let b = Key::of(0, &second);
        server.receive(vec![first, second], true);
        app.servers.push(server);
        for (key, name) in [(a, "mr"), (b, "build")] {
            let mut tab = Tab::test_client(ctx.clone());
            tab.name = name.into();
            app.tabs.insert(key, tab);
        }
        app.workspace.open(a);
        for (width, split) in [
            (1024., false),
            (1024., true),
            (640., true),
            (380., true),
            (300., true),
        ] {
            if split {
                app.workspace.split(b);
            }
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(width, 600.),
                )),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.render(ctx));
            let grid = app.tabs[&a].grid_size();
            let min_rows = if width <= 720. { 14 } else { 31 };
            assert!(
                grid.1 >= min_rows,
                "toolbar wrapped at {width} points: {grid:?}"
            );
            if split {
                assert_eq!(grid, app.tabs[&b].grid_size());
            }
        }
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
            work: Default::default(),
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
    fn creation_form_is_bound_to_the_observed_server() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.add(fixture_host(), false);
        let pane = fixture_pane();
        inventory(&mut app, vec![pane.clone()]);
        app.create = Some(0);
        app.name = "build".into();
        inventory(
            &mut app,
            vec![Pane {
                session: 7,
                ..pane.clone()
            }],
        );
        assert_eq!(app.create, Some(0));
        assert_eq!(app.name, "build");
        inventory(
            &mut app,
            vec![Pane {
                started: pane.started + 1,
                ..pane.clone()
            }],
        );
        assert!(app.create.is_none());
        assert!(app.name.is_empty());
        app.create = Some(0);
        app.tx
            .send(Reply {
                id: 0,
                generation: app.servers[0].generation,
                rows: Err("No server".into()),
                created: None,
                message: None,
            })
            .unwrap();
        app.sync(&egui::Context::default());
        assert!(app.create.is_none());
        app.create = Some(0);
        inventory(&mut app, vec![pane]);
        assert!(app.create.is_none());
        assert!(app.servers[0].pending.is_none());
    }

    #[test]
    fn forgetting_a_connecting_profile_keeps_its_runtime_lock() {
        let host = fixture_host();
        let pane = fixture_pane();
        let key = Key::of(0, &pane);
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.add(host.clone(), true);
        app.prefs.locks.push(app.reference(key));
        assert!(app.protected(key));
        app.forget(&host);
        inventory(&mut app, vec![pane]);
        assert!(app.kill_target(Some(key)).is_none());
        assert!(app.protected(key));
        app.prefs.remember(&host);
        assert!(app.snapshot().locks.is_empty());
    }

    #[test]
    fn pending_protection_blocks_window_dispatch() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let ctx = egui::Context::default();
        app.add(
            Host {
                alias: ":local".into(),
                tmux_path: Some("/missing-muxroost-test/tmux".into()),
                ..fixture_host()
            },
            false,
        );
        let pane = fixture_pane();
        inventory(&mut app, vec![pane.clone()]);
        app.servers[0].creation = Some(crate::ProtectedCreation {
            before: Default::default(),
            returned: None,
        });
        let generation = app.servers[0].generation;
        app.start(0, Task::Create(Some(pane)), &ctx);
        assert_eq!(app.servers[0].generation, generation);
        assert!(app.servers[0].pending.is_none());
    }

    #[test]
    fn stale_attach_cannot_activate_an_old_client_or_replace_focus() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let ctx = egui::Context::default();
        app.add(fixture_host(), false);
        let pane = fixture_pane();
        let old = Key::of(0, &pane);
        let replacement = Pane {
            started: pane.started + 1,
            ..pane.clone()
        };
        let current = Key::of(0, &replacement);
        inventory(&mut app, vec![replacement]);
        for key in [old, current] {
            app.tabs.insert(key, Tab::test_client(ctx.clone()));
            app.workspace.open(key);
        }
        app.open_tab(0, &pane, &ctx);
        assert_eq!(app.workspace.focus, Some(current));
        assert_eq!(app.tabs.len(), 2);
        assert!(app.kill_target(Some(old)).is_none());
    }

    #[test]
    fn pending_kill_is_cancelled_if_target_becomes_ineligible() {
        for case in [
            "protected",
            "restart",
            "reconnect",
            "disconnected",
            "unconfirmed",
        ] {
            let ctx = egui::Context::default();
            let mut app = App::empty(Preferences::default(), vec![], String::new());
            app.add(fixture_host(), false);
            let pane = fixture_pane();
            let key = Key::of(0, &pane);
            inventory(&mut app, vec![pane.clone()]);
            assert!(app.kill_target(Some(key)).is_some());
            app.confirmation = Some(lifecycle::Confirmation {
                key,
                epoch: app.servers[0].epoch,
            });
            match case {
                "protected" => {
                    app.workspace.protected.insert(key);
                }
                "restart" => inventory(
                    &mut app,
                    vec![Pane {
                        started: pane.started + 1,
                        ..pane
                    }],
                ),
                "reconnect" => {
                    app.disconnect(0);
                    inventory(&mut app, vec![pane]);
                }
                "disconnected" => app.disconnect(0),
                "unconfirmed" => {
                    app.servers[0].creation = Some(ProtectedCreation {
                        before: HashSet::from([key]),
                        returned: None,
                    })
                }
                _ => unreachable!(),
            }
            let generation = app.servers[0].generation;
            let _ = ctx.run(Default::default(), |ctx| app.confirm_kill(ctx, false));
            assert!(app.confirmation.is_none(), "{case}");
            assert_eq!(app.servers[0].generation, generation);
            assert!(app.servers[0].pending.is_none());
        }
    }

    #[test]
    fn mini_disconnect_returns_to_list_and_drops_only_that_hosts_tabs() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let ctx = egui::Context::default();
        app.add(fixture_host(), true);
        app.add(
            Host {
                alias: "other.invalid".into(),
                ..fixture_host()
            },
            true,
        );
        let pane = fixture_pane();
        for id in 0..2 {
            let key = Key::of(id, &pane);
            app.servers[id].receive(vec![pane.clone()], true);
            app.tabs.insert(key, Tab::test_client(ctx.clone()));
            app.workspace.open(key);
        }
        app.resize(&ctx);
        app.open_compact(Key::of(0, &pane), &pane, &ctx);
        assert_eq!(app.mini.as_ref().unwrap().terminal, Some(Key::of(0, &pane)));
        app.disconnect(0);
        assert!(app.mini.as_ref().unwrap().terminal.is_none());
        assert_eq!(app.workspace.order, [Key::of(1, &pane)]);
        assert_eq!(app.tabs.len(), 1);
        assert!(app.tabs.get_mut(&Key::of(1, &pane)).unwrap().live());
        assert!(app.snapshot().tabs == [app.reference(Key::of(1, &pane))]);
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
    fn explicit_unpin_and_unmute_clear_override_records() {
        use crate::trust_tests::{app, host, pane, reply, sample};
        let mut app = app(true);
        reply(&mut app, Ok(sample()));
        app.servers[0].muted.insert(1);
        app.servers[0].favorites.insert(1);
        let key = Key::of(0, &pane(1, ""));
        assert!(app.add(
            Host {
                tmux_path: Some("/opt/bin/tmux".into()),
                ..host()
            },
            false
        ));
        reply(&mut app, Ok(sample()));
        let s = &mut app.servers[0];
        toggle_mark(&mut s.favorites, &mut app.prefs.pins, &s.host, key);
        toggle_mark(&mut s.muted, &mut app.prefs.mutes, &s.host, key);
        reply(&mut app, Ok(sample()));
        let saved = app.snapshot();
        assert!(saved.pins.is_empty() && saved.mutes.is_empty());
    }

    #[test]
    fn mute_survives_poll_failure_only_for_the_original_tmux_server() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.add(fixture_host(), false);
        let mut p = fixture_pane();
        inventory(&mut app, vec![p.clone()]);
        app.servers[0].muted.insert(p.session);
        for restart in [false, true] {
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
            assert!(app.servers[0].stale());
            if restart {
                p.started += 1;
            }
            inventory(&mut app, vec![p.clone()]);
            assert_eq!(app.servers[0].muted.contains(&p.session), !restart);
        }
    }

    #[test]
    fn rendering_does_not_reschedule_host_inventory() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.add(fixture_host(), false);
        let ctx = egui::Context::default();
        for (compact, interval, delay) in [(false, 3, 3), (true, 3, 10), (true, 20, 20)] {
            if compact && app.mini.is_none() {
                app.resize(&ctx);
            }
            app.prefs.interval = interval;
            let before = Instant::now();
            inventory(&mut app, vec![fixture_pane()]);
            let deadline = app.servers[0].next;
            let expected = Duration::from_secs(delay);
            assert!(deadline >= before + expected && deadline <= Instant::now() + expected);
            for _ in 0..10 {
                app.sync(&ctx);
                assert_eq!(app.servers[0].next, deadline);
                assert!(app.servers[0].pending.is_none());
            }
        }
    }

    #[test]
    fn idle_terminals_wait_for_output_or_inventory() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let now = Instant::now();
        let poll = Duration::from_secs(3);
        app.add(fixture_host(), false);
        let key = Key::of(0, &fixture_pane());
        app.workspace.open(key);
        app.servers[0].next = now + poll;
        assert_eq!(app.next_repaint(now, false), poll);
        let ctx = egui::Context::default();
        app.resize(&ctx);
        app.mini.as_mut().unwrap().terminal = Some(key);
        assert_eq!(app.next_repaint(now, false), poll);
        app.mini.as_mut().unwrap().terminal = None;
        assert_eq!(app.next_repaint(now, false), Duration::from_secs(1));
        assert_eq!(app.next_repaint(now, true), poll);
    }

    #[test]
    fn idle_dashboard_waits_for_the_next_visible_deadline() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let now = Instant::now();
        let poll = Duration::from_secs(3);
        app.add(fixture_host(), false);
        let pane = fixture_pane();
        app.servers[0].receive(vec![pane.clone()], true);
        app.servers[0].next = now + poll;
        assert_eq!(app.next_repaint(now, false), poll);

        app.servers[0].next = now;
        assert_eq!(app.next_repaint(now, false), Duration::ZERO);
        app.servers[0].pending = Some(
            app.runtime
                .spawn(std::future::pending::<()>())
                .abort_handle(),
        );
        assert!(app.next_repaint(now, false) > poll);
        app.disconnect(0);
        assert!(app.next_repaint(now, false) > poll);
    }

    #[test]
    fn unchanged_previews_update_freshness_without_repainting() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.add(fixture_host(), false);
        let pane = fixture_pane();
        app.servers[0].receive(vec![pane.clone()], true);
        app.watch(0, pane);
        let (tx, latest) = tokio::sync::watch::channel(None);
        let worker = || {
            app.runtime
                .spawn(std::future::pending::<()>())
                .abort_handle()
        };
        app.watch.as_mut().unwrap().worker = Some(PreviewWorker {
            latest,
            job: worker(),
        });
        let at = Instant::now();
        let send = |seconds, text| {
            publish_preview(
                &tx,
                Capture {
                    at: at + Duration::from_secs(seconds),
                    text,
                },
            )
        };
        assert!(send(0, Ok("one".into())));
        app.capture();
        assert!(!send(2, Ok("one".into())));
        app.capture();
        assert_eq!(
            app.watch.as_ref().unwrap().at,
            Some(at + Duration::from_secs(2))
        );
        assert!(send(4, Ok("two".into())));
        app.capture();
        assert_eq!(app.watch.as_ref().unwrap().snapshot, "two");
        assert!(send(6, Err("offline".into())));
        drop(tx);
        app.capture();
        // A failure keeps the last text. The next good poll tries again.
        let failed = app.watch.as_ref().unwrap();
        assert!(failed.failed && !failed.paused);
        assert_eq!(failed.snapshot, "two");
    }

    #[test]
    fn preview_refreshes_without_ui_frames_and_stops_while_hidden_or_paused() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let ctx = egui::Context::default();
        let mut host = fixture_host();
        host.alias = ":local".into();
        host.tmux_path = Some(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/history/tmux").into());
        app.add(host, false);
        let mut pane = fixture_pane();
        pane.session = 0;
        pane.window = 1;
        pane.pane = 3;
        app.servers[0].receive(vec![pane.clone()], true);
        app.watch(0, pane);
        app.update_preview_worker(&ctx, false);
        let mut samples = app
            .watch
            .as_ref()
            .unwrap()
            .worker
            .as_ref()
            .unwrap()
            .latest
            .clone();
        app.runtime.block_on(async {
            for _ in 0..2 {
                tokio::time::timeout(Duration::from_secs(6), samples.changed())
                    .await
                    .unwrap()
                    .unwrap();
                assert!(samples
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .text
                    .as_ref()
                    .unwrap()
                    .ends_with("last line"));
            }
        });
        app.capture();
        assert!(app.watch.as_ref().unwrap().snapshot.ends_with("last line"));
        for (minimized, settings, paused) in [
            (true, false, false),
            (false, true, false),
            (false, false, true),
        ] {
            app.watch.as_mut().unwrap().paused = paused;
            app.settings = settings;
            app.update_preview_worker(&ctx, minimized);
            assert!(app.watch.as_ref().unwrap().worker.is_none());
            app.settings = false;
            app.watch.as_mut().unwrap().paused = false;
            app.update_preview_worker(&ctx, false);
            let resumed = app.watch.as_ref().unwrap();
            assert!(resumed.worker.is_some() && resumed.reconnecting);
        }
        app.disconnect(0);
        assert!(app.watch.is_none());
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
        app.capture();
        assert!(app.watch.is_none());
        assert_eq!(app.serial, 1);
    }

    fn shortcut_input(key: egui::Key, modifiers: egui::Modifiers) -> egui::RawInput {
        egui::RawInput {
            events: [true, false]
                .map(|pressed| egui::Event::Key {
                    key,
                    physical_key: None,
                    modifiers,
                    pressed,
                    repeat: false,
                })
                .into(),
            modifiers,
            ..Default::default()
        }
    }

    #[test]
    fn find_in_both_views_never_forwards_text_or_keys_to_the_shell() {
        use egui::{Key as K, Modifiers as M};
        for (mini, split) in [(false, false), (true, false), (false, true)] {
            let ctx = egui::Context::default();
            let mut app = App::empty(Preferences::default(), vec![], String::new());
            app.add(fixture_host(), true);
            let pane = fixture_pane();
            let key = Key::of(0, &pane);
            inventory(&mut app, vec![pane.clone()]);
            let mut tab = Tab::test_client(ctx.clone());
            let rx = tab.intercept_input();
            app.tabs.insert(key, tab);
            let mut other_input = None;
            if split {
                let other = Pane {
                    session: 7,
                    pane: 5,
                    ..pane.clone()
                };
                let left = Key::of(0, &other);
                inventory(&mut app, vec![other, pane.clone()]);
                let mut tab = Tab::test_client(ctx.clone());
                other_input = Some(tab.intercept_input());
                app.tabs.insert(left, tab);
                app.workspace.open(left);
                app.workspace.split(key);
            } else {
                app.workspace.open(key);
            }
            if mini {
                app.resize(&ctx);
                app.open_compact(key, &pane, &ctx);
            }
            let frame = |app: &mut App, mut raw: egui::RawInput| {
                let size = if mini {
                    vec2(640., 396.)
                } else {
                    vec2(1100., 720.)
                };
                raw.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size));
                app.navigation_input(&ctx, &mut raw);
                let _ = ctx.run(raw, |ctx| app.render(ctx));
            };
            frame(&mut app, Default::default());
            frame(&mut app, Default::default());
            frame(&mut app, shortcut_input(K::F, M::COMMAND | M::SHIFT));
            assert!(matches!(app.dialog, Some(Dialog::Find(_, _))));
            frame(&mut app, Default::default());
            frame(
                &mut app,
                egui::RawInput {
                    events: vec![egui::Event::Text("word".into())],
                    ..Default::default()
                },
            );
            let Some(Dialog::Find(k, ref find)) = app.dialog else {
                panic!("missing search")
            };
            assert_eq!(key, k);
            assert_eq!(find.query(), "word");
            frame(&mut app, shortcut_input(K::Enter, M::NONE));
            frame(&mut app, shortcut_input(K::Escape, M::NONE));
            assert!(app.dialog.is_none());
            assert!(rx.try_recv().is_err());
            if let Some(left) = other_input {
                assert!(left.try_recv().is_err());
            }
        }
    }

    #[test]
    fn event_history_respects_mutes_and_cannot_target_replacement_sessions() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.add(fixture_host(), true);
        let mut pane = fixture_pane();
        pane.command = "secret argument".into();
        pane.event = "working:opencode-auto".into();
        inventory(&mut app, vec![pane.clone()]);
        assert!(app.notifications.is_empty());
        pane.event = "waiting:opencode-auto".into();
        inventory(
            &mut app,
            vec![
                pane.clone(),
                Pane {
                    session: 9,
                    ..pane.clone()
                },
            ],
        );
        inventory(&mut app, vec![pane.clone()]);
        assert_eq!(app.notifications.len(), 1);
        assert_eq!(
            app.notifications[0].message,
            "OpenCode needs your input · private"
        );
        assert!(app.history_target(&app.notifications[0]).is_some());
        app.servers[0].muted.insert(pane.session);
        pane.event = "error:opencode-auto".into();
        inventory(&mut app, vec![pane.clone()]);
        app.servers[0].muted.clear();
        assert_eq!(app.notifications.len(), 1);
        pane.event = "idle:opencode-auto".into();
        inventory(&mut app, vec![pane.clone()]);
        assert!(app.notifications[0].message.contains("turn ended"));
        app.prefs.quiet = false;
        for i in 1..=110 {
            pane.event = format!("waiting:codex-{i}");
            inventory(&mut app, vec![pane.clone()]);
        }
        assert_eq!(app.notifications.len(), 100);
        assert!(!app.notifications[0].message.contains("secret"));
        let ctx = egui::Context::default();
        app.dialog = Some(Dialog::History);
        let _ = ctx.run(Default::default(), |ctx| app.render(ctx));
        assert!(matches!(app.dialog, Some(Dialog::History)));
        inventory(
            &mut app,
            vec![Pane {
                started: 54,
                ..pane.clone()
            }],
        );
        assert!(app.history_target(&app.notifications[0]).is_none());
        app.disconnect(0);
        inventory(&mut app, vec![pane]);
        assert!(app.history_target(&app.notifications[0]).is_none());
    }

    #[test]
    fn rename_dialog_submits_one_guarded_request_and_refreshes_inventory() {
        let ctx = egui::Context::default();
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.add(
            Host {
                alias: ":local".into(),
                port: None,
                socket: None,
                tmux_path: Some(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/history/tmux").into()),
            },
            false,
        );
        let pane = Pane {
            server: 321,
            started: 10,
            session: 0,
            window: 1,
            pane: 3,
            ..fixture_pane()
        };
        let key = Key::of(0, &pane);
        inventory(&mut app, vec![pane.clone()]);
        app.tabs.insert(key, Tab::test_client(ctx.clone()));
        app.workspace.open(key);
        app.dialog = Some(Dialog::Rename {
            key,
            epoch: 0,
            original: pane.title,
            name: "renamed".into(),
            focus: true,
        });
        for input in [
            egui::RawInput::default(),
            egui::RawInput::default(),
            shortcut_input(egui::Key::Enter, egui::Modifiers::NONE),
        ] {
            let _ = ctx.run(input, |ctx| app.render(ctx));
        }
        assert!(app.dialog.is_none());
        let deadline = Instant::now() + Duration::from_secs(4);
        while app.servers[0].pending.is_some() {
            app.sync(&ctx);
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.notice.is_empty(), "{}", app.notice.text());
        assert_eq!(app.servers[0].generation, 1);
        assert_eq!(app.tabs[&key].name, "renamed");
        assert_eq!(app.workspace.focus, Some(key));
    }

    #[test]
    fn rename_refreshes_tab_title_without_changing_locks_or_identity() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.add(fixture_host(), true);
        let mut pane = fixture_pane();
        inventory(
            &mut app,
            vec![
                pane.clone(),
                Pane {
                    title: "other".into(),
                    session: 9,
                    ..pane.clone()
                },
            ],
        );
        let key = Key::of(0, &pane);
        let ctx = egui::Context::default();
        app.tabs.insert(key, Tab::test_client(ctx.clone()));
        app.workspace.open(key);
        app.workspace.protected.insert(key);
        app.servers[0].muted.insert(key.session);
        app.servers[0].favorites.insert(key.session);
        assert!(app.servers[0].can_rename(&pane, "build-1"));
        for name in ["", "-x", "bad.name", "bad$name", "other", "private"] {
            assert!(!app.servers[0].can_rename(&pane, name));
        }
        app.dialog = Some(Dialog::Rename {
            key,
            epoch: 0,
            original: pane.title.clone(),
            name: "build-1".into(),
            focus: true,
        });
        let _ = ctx.run(Default::default(), |ctx| app.render(ctx));
        assert!(matches!(app.dialog, Some(Dialog::Rename { .. })));
        pane.title = "updated".into();
        inventory(&mut app, vec![pane]);
        let _ = ctx.run(Default::default(), |ctx| app.render(ctx));
        assert!(app.dialog.is_none());
        assert!(app.servers[0].pending.is_none());
        assert_eq!(app.tabs[&key].name, "updated");
        assert_eq!(app.workspace.focus, Some(key));
        assert!(app.protected(key));
        assert!(app.servers[0].muted.contains(&key.session));
        assert!(app.servers[0].favorites.contains(&key.session));
    }

    #[test]
    fn dashboard_keyboard_opens_highlighted_session_and_cycles_real_tabs() {
        use egui::{Key as K, Modifiers as M};
        let ctx = egui::Context::default();
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let mut server = Server::new(fixture_host());
        let panes: Vec<_> = (1..=12)
            .map(|i| Pane {
                session: i,
                pane: i,
                window: i,
                title: format!("build-{i}"),
                ..fixture_pane()
            })
            .collect();
        let first = Key::of(0, &panes[0]);
        let second = Key::of(0, &panes[1]);
        server.receive(panes, true);
        app.servers.push(server);
        app.adding = false;
        app.scope = Scope::Host(0);
        for key in [first, second] {
            app.tabs.insert(key, Tab::test_client(ctx.clone()));
            app.workspace.remember(key);
        }
        let frame = |app: &mut App, mut raw: egui::RawInput| {
            raw.screen_rect = Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(1050., 610.),
            ));
            eframe::App::raw_input_hook(app, &ctx, &mut raw);
            let _ = ctx.run(raw, |ctx| app.render(ctx));
        };
        frame(&mut app, Default::default());
        assert_eq!(app.preview_key, Some(first));
        for _ in 0..8 {
            frame(&mut app, shortcut_input(K::ArrowDown, M::NONE));
        }
        assert_eq!(app.preview_key.unwrap().session, 9);
        for _ in 0..7 {
            frame(&mut app, shortcut_input(K::ArrowUp, M::NONE));
        }
        assert_eq!(app.preview_key, Some(second));
        frame(&mut app, shortcut_input(K::Enter, M::NONE));
        assert_eq!(app.workspace.focus, Some(second));
        frame(&mut app, Default::default());
        let ctrl = M::CTRL | M::COMMAND;
        frame(&mut app, shortcut_input(K::Tab, ctrl));
        assert_eq!(app.workspace.focus, Some(first));
        frame(&mut app, shortcut_input(K::Tab, ctrl | M::SHIFT));
        assert_eq!(app.workspace.focus, Some(second));
        app.workspace.dashboard();
        frame(&mut app, Default::default());
        frame(&mut app, shortcut_input(K::Tab, ctrl));
        assert_eq!(app.workspace.focus, Some(first));
    }

    #[test]
    fn dashboard_navigation_respects_text_focus_and_overlays() {
        use egui::{Key as K, Modifiers as M};
        let ctx = egui::Context::default();
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.adding = false;
        let id = egui::Id::new("text-field");
        ctx.memory_mut(|m| m.request_focus(id));
        for key in [K::ArrowDown, K::ArrowUp, K::Enter] {
            let mut raw = shortcut_input(key, M::NONE);
            app.navigation_input(&ctx, &mut raw);
            assert_eq!(raw.events.len(), 2);
        }
        ctx.memory_mut(|m| m.surrender_focus(id));
        app.host_drawer = true;
        let mut raw = shortcut_input(K::Enter, M::NONE);
        app.navigation_input(&ctx, &mut raw);
        assert_eq!(raw.events.len(), 2);
    }

    #[test]
    fn ctrl_tab_cycles_both_ways_and_leaves_shift_tab_for_agents() {
        let ctx = egui::Context::default();
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.servers.push(Server::new(fixture_host()));
        let a = Key::of(0, &fixture_pane());
        let b = Key { session: 6, ..a };
        let c = Key { session: 7, ..a };
        app.prefs.tabs = vec![app.reference(b), app.reference(a)];
        for k in [a, b, c] {
            app.workspace.open(k);
        }
        use egui::Modifiers as M;
        let ctrl = M::CTRL | M::COMMAND;
        for (mods, expected) in [
            (ctrl, b),
            (ctrl, a),
            (ctrl | M::SHIFT, b),
            (ctrl | M::SHIFT, c),
        ] {
            let mut raw = shortcut_input(egui::Key::Tab, mods);
            eframe::App::raw_input_hook(&mut app, &ctx, &mut raw);
            let _ = ctx.run(raw, |ctx| {
                app.workspace_shortcuts(ctx);
                assert_eq!(app.workspace.focus, Some(expected));
                assert!(!ctx.input(|i| i.key_pressed(egui::Key::Tab)));
            });
        }
        for (enabled, mods) in [(true, M::SHIFT), (true, M::NONE), (false, ctrl)] {
            app.prefs.cycle_tabs = enabled;
            let mut raw = shortcut_input(egui::Key::Tab, mods);
            eframe::App::raw_input_hook(&mut app, &ctx, &mut raw);
            let _ = ctx.run(raw, |ctx| {
                app.workspace_shortcuts(ctx);
                assert_eq!(app.workspace.focus, Some(c));
                assert!(ctx.input(|i| i.key_pressed(egui::Key::Tab)));
            });
        }
    }

    #[test]
    fn close_during_refresh_does_not_detach_the_newly_focused_tab() {
        use crate::trust_tests::{app, pane, reply, sample};
        use egui::Modifiers as M;
        let ctx = egui::Context::default();
        let mut app = app(true);
        reply(&mut app, Ok(sample()));
        let [kept, ended] = [1, 2].map(|id| Key::of(0, &pane(id, "")));
        for key in [kept, ended] {
            app.workspace.open(key);
            app.tabs.insert(key, Tab::test_client(ctx.clone()));
        }
        let _ = ctx.run(Default::default(), |ctx| app.render(ctx));

        for refreshing in [true, false] {
            let mut input = shortcut_input(egui::Key::W, M::CTRL | M::COMMAND | M::SHIFT);
            eframe::App::raw_input_hook(&mut app, &ctx, &mut input);
            if refreshing {
                reply(&mut app, Ok(vec![pane(1, "")]));
            }
            let _ = ctx.run(input, |ctx| app.render(ctx));
            if refreshing {
                assert_eq!(app.workspace.order, [kept]);
                assert_eq!(app.workspace.focus, Some(kept));
                assert!(app.tabs.contains_key(&kept));
            }
        }
        // A fresh shortcut on the next frame still closes the surviving tab.
        assert!(app.workspace.order.is_empty());
        assert!(app.tabs.is_empty());
    }

    #[test]
    fn close_shortcut_detaches_only_focused_split_and_preserves_ctrl_w() {
        use egui::Modifiers as M;
        let ctx = egui::Context::default();
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.servers.push(Server::new(fixture_host()));
        let a = Key::of(0, &fixture_pane());
        let b = Key { session: 6, ..a };
        app.workspace.open(a);
        app.workspace.split(b);
        app.prefs.tabs = vec![app.reference(a), app.reference(b)];
        let ctrl = M::CTRL | M::COMMAND;
        let _ = ctx.run(shortcut_input(egui::Key::W, ctrl), |ctx| {
            app.workspace_shortcuts(ctx);
            assert!(ctx.input(|i| i.key_pressed(egui::Key::W)));
            assert_eq!(app.workspace.focus, Some(b));
        });
        let _ = ctx.run(shortcut_input(egui::Key::W, ctrl | M::SHIFT), |ctx| {
            app.workspace_shortcuts(ctx);
            assert!(!ctx.input(|i| i.key_pressed(egui::Key::W)));
        });
        assert_eq!(app.workspace.focus, Some(a));
        assert_eq!(app.workspace.order, vec![a]);
        assert_eq!(app.prefs.tabs.len(), 1);
        assert!(app.servers[0].pending.is_none());
    }

    #[test]
    fn new_session_shortcut_expands_mini_and_focuses_form_on_current_host() {
        let ctx = egui::Context::default();
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        for _ in 0..2 {
            let mut s = Server::new(fixture_host());
            s.status = "Online".into();
            s.slot = app.servers.len();
            app.servers.push(s);
        }
        app.scope = Scope::Host(1);
        let _ = ctx.run(Default::default(), |ctx| app.resize(ctx));
        let _ = ctx.run(
            shortcut_input(
                egui::Key::N,
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            ),
            |ctx| app.render(ctx),
        );
        assert!(app.mini.is_none());
        assert_eq!(app.create, Some(1));
        assert!(ctx.memory(|m| m.has_focus(egui::Id::new("new-session-name"))));
        assert!(app.servers.iter().all(|s| s.pending.is_none()));
        app.prefs.shortcuts[0] = 'N';
        assert_ne!(app.session_key(), 'N');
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
