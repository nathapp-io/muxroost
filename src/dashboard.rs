use super::*;
use egui::{vec2, Color32 as Color, Frame, RichText as Text, ScrollArea, Stroke, Ui};
use std::collections::BTreeMap;

const BG: Color = Color::from_rgb(12, 18, 29);
const CARD: Color = Color::from_rgb(25, 36, 53);
const EDGE: Color = Color::from_rgb(64, 82, 105);
const INK: Color = Color::from_rgb(236, 243, 252);
const DIM: Color = Color::from_rgb(171, 189, 211);
const MINT: Color = Color::from_rgb(103, 225, 196);
const GOLD: Color = Color::from_rgb(255, 197, 110);
const RED: Color = Color::from_rgb(255, 145, 151);

pub fn style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = BG;
    v.override_text_color = Some(INK);
    v.selection.bg_fill = Color::from_rgb(33, 96, 102);
    v.widgets.inactive.weak_bg_fill = Color::from_rgb(42, 57, 78);
    v.widgets.hovered.weak_bg_fill = Color::from_rgb(52, 79, 105);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(8., 8.);
        s.spacing.button_padding = vec2(10., 6.);
        s.spacing.interact_size.y = 28.;
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(15.));
        s.text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(14.));
    });
}

fn card() -> Frame {
    Frame::new()
        .inner_margin(12)
        .corner_radius(9)
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, EDGE))
}
fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(Text::new(text).color(BG).strong())
        .fill(MINT)
        .min_size(vec2(108., 32.))
}
fn field(ui: &mut Ui, label: &str, value: &mut String, placeholder: &str) -> bool {
    let title = ui.label(Text::new(label).strong().size(16.));
    let r = Frame::new()
        .fill(BG)
        .stroke(Stroke::new(1.0_f32, EDGE))
        .corner_radius(5)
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
fn tone(state: &str) -> Color {
    match state {
        "Online" | "working" | "done" => MINT,
        "waiting" | "No server" => GOLD,
        "Disconnected" | "idle" | "" | "Connecting" => DIM,
        _ => RED,
    }
}
fn count(s: &Server) -> usize {
    s.panes.iter().map(|p| p.pane).collect::<HashSet<_>>().len()
}
fn attention(s: &Server) -> usize {
    s.panes
        .iter()
        .filter(|p| matches!(p.state(), "waiting" | "error") && !s.muted.contains(&p.session))
        .map(|p| p.pane)
        .collect::<HashSet<_>>()
        .len()
}

impl App {
    fn home(&mut self, id: Option<usize>) {
        self.active_host = id;
        self.adding = false;
        self.settings = false;
        self.selected = None;
        self.watch = None;
        self.create = None;
        self.text.clear();
        self.filter.clear();
        self.focused_only = false;
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(Text::new("HOSTS").strong().color(DIM));
            if ui.button("+ Add host").clicked() {
                self.home(None);
                self.adding = true;
                self.aliases = connect::aliases();
            }
        });
        ui.separator();
        if ui
            .selectable_label(self.active_host.is_none() && !self.adding, "All hosts")
            .clicked()
        {
            self.home(None);
        }
        let mut choose = None;
        for (id, s) in self.servers.iter().enumerate() {
            ui.push_id(id, |ui| {
                if ui
                    .selectable_label(self.active_host == Some(id) && !self.adding, s.host.label())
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
                        ui.label(format!("{} panes", count(s)));
                    }
                    if attention(s) > 0 {
                        ui.colored_label(GOLD, format!("{} alerts", attention(s)));
                    }
                });
                ui.add_space(5.);
            });
        }
        if let Some(id) = choose {
            self.home(Some(id));
        }
        let mut saved = None;
        if !self.prefs.saved.is_empty() {
            ui.separator();
            ui.label(Text::new("SAVED").strong().color(DIM));
            for h in &self.prefs.saved {
                if ui
                    .button(h.label())
                    .on_hover_text("Connect this profile")
                    .clicked()
                {
                    saved = Some(h.clone());
                }
            }
        }
        if let Some(h) = saved {
            self.home(None);
            self.add(h, false);
        }
    }

    fn connect_form(&mut self, ui: &mut Ui) {
        ui.set_max_width(ui.available_width().min(620.));
        card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.heading("Connect a host");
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
            } else {
                ui.label(
                    "Monitor tmux on this computer. Local terminals run as your current account.",
                );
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
            ui.checkbox(
                &mut self.form.remember,
                "Save this profile on this computer",
            );
            let target = if self.form.local {
                Ok(":local".to_string())
            } else {
                remote::parse_destination(&self.form.alias, &self.form.username)
            };
            let mut go = false;
            ui.horizontal_wrapped(|ui| {
                go = ui.add_enabled(target.is_ok(), primary("Connect")).clicked() || enter;
                if !self.servers.is_empty() && ui.button("Cancel").clicked() {
                    self.home(None);
                }
            });
            match target {
                Ok(alias) => {
                    ui.colored_label(
                        MINT,
                        if self.form.local {
                            "This computer".into()
                        } else {
                            format!("SSH destination   {alias}")
                        },
                    );
                    if go {
                        self.text.clear();
                        let opt = |v: &str| (!v.trim().is_empty()).then(|| v.trim().to_owned());
                        self.add(
                            Host {
                                alias,
                                socket: opt(&self.form.socket),
                                tmux_path: opt(&self.form.path),
                            },
                            self.form.remember,
                        );
                    }
                }
                Err(e) if !self.form.alias.is_empty() => {
                    ui.colored_label(RED, e);
                }
                _ => {}
            }
        });
        ui.add_space(5.);
        ui.colored_label(DIM,"SSH uses your system configuration. Verify the host in a terminal first. No passwords are saved.");
        if self.servers.is_empty() && !self.prefs.saved.is_empty() {
            ui.separator();
            let saved = self.prefs.saved.clone();
            for h in saved {
                if ui.button(format!("Connect to {}", h.label())).clicked() {
                    self.add(h, false);
                }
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
        self.prefs.saved.retain(|h| {
            let mut keep = true;
            ui.horizontal_wrapped(|ui| {
                ui.label(h.label());
                keep = !ui.button("Forget").clicked();
            });
            keep
        });
        if ui.button("Back to sessions").clicked() {
            self.settings = false;
        }
    }

    fn preview(&mut self, ui: &mut Ui) {
        let Some(w) = self.watch.as_mut() else { return };
        let mut close = false;
        card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    if w.paused { GOLD } else { MINT },
                    if w.paused { "PAUSED" } else { "LIVE PREVIEW" },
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
                if ui.button("Copy").clicked() {
                    ui.ctx().copy_text(w.snapshot.clone());
                }
                close = ui.button("Dismiss").clicked();
            });
            ui.strong(format!(
                "{}   /   {}   %{}",
                self.servers[w.id].host.label(),
                w.pane.title,
                w.pane.pane
            ));
            Frame::new().fill(BG).inner_margin(8).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ScrollArea::both()
                    .id_salt(("preview", w.token))
                    .max_height(210.)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                Text::new(if w.at.is_none() && w.snapshot.is_empty() {
                                    "Reading pane…"
                                } else {
                                    w.snapshot.as_str()
                                })
                                .monospace(),
                            )
                            .selectable(true),
                        );
                    });
            });
        });
        if close {
            self.watch = None;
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
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Search sessions and commands")
                    .desired_width(232.),
            );
            ui.toggle_value(&mut self.focused_only, "Needs attention");
            ui.checkbox(&mut self.prefs.quiet, "Quiet mode");
        });
        self.preview(ui);
        let mut task = None;
        let mut disconnect = None;
        let mut preview = None;
        let mut found = false;
        for (id, s) in self.servers.iter_mut().enumerate() {
            if self.active_host.is_some_and(|i| i != id) {
                continue;
            }
            ui.push_id(id,|ui|{
                ui.add_space(6.);
                ui.horizontal_wrapped(|ui|{
                    ui.heading(s.host.label());
                    let state=if s.status=="No server"{"No sessions"}else{&s.status};
                    ui.colored_label(tone(&s.status),state);
                    if s.busy{ui.spinner();}
                    if let Some(at)=s.last_seen{ui.colored_label(DIM,format!("Last sync {}",age(at)));}
                });
                if s.status=="Disconnected" {
                    if ui.button("Reconnect").clicked(){task=Some((id,Task::Refresh));}
                    return;
                }
                let hint=connect::hint(&s.status);
                if !hint.is_empty(){ui.label(hint);}
                ui.horizontal_wrapped(|ui|{
                    if ui.add_enabled(!s.busy,egui::Button::new(if s.online(){"Refresh"}else{"Retry"})).clicked(){task=Some((id,Task::Refresh));}
                    if s.online() && ui.button("+ Session").clicked(){self.create=Some(id);self.name.clear();}
                    if ui.button("Disconnect").on_hover_text("Stop monitoring and detach embedded tabs").clicked(){disconnect=Some(id);}
                    if !self.prefs.saved.contains(&s.host)&&ui.button("Save host").clicked(){self.prefs.remember(&s.host);}
                });
                if self.create==Some(id){
                    ui.horizontal_wrapped(|ui|{
                        ui.add(egui::TextEdit::singleline(&mut self.name).hint_text("Session name (optional)").desired_width(205.));
                        let name=self.name.trim();
                        let ok=name.is_empty()||(remote::valid(name)&&!name.contains('.'));
                        if ui.add_enabled(ok&&!s.busy,primary("Create")).clicked(){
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
                            ui.ctx().copy_text(if s.host.local(){cmd}else{format!("ssh -T -oRemoteCommand=none -oBatchMode=yes -oStrictHostKeyChecking=yes -- {} '{cmd}'",s.host.alias)});
                        }
                    });
                }
                let mut groups=BTreeMap::new();
                let query=self.filter.to_lowercase();
                for p in &s.panes{
                    if self.focused_only && (!matches!(p.state(),"error"|"waiting")||s.muted.contains(&p.session)){continue;}
                    if !format!("{} {} {} %{}",p.title,p.command,s.host.alias,p.pane).to_lowercase().contains(&query){continue;}
                    groups.entry((!s.favorites.contains(&p.session),p.session)).or_insert_with(Vec::new).push(p.clone());
                }
                for ((_,sid),panes) in groups{
                    found=true;
                    let first=&panes[0];
                    ui.push_id(sid,|ui|card().show(ui,|ui|{
                        ui.set_min_width(ui.available_width());
                        ui.horizontal_wrapped(|ui|{
                            ui.label(Text::new(&first.title).strong().size(18.));
                            ui.colored_label(DIM,if first.attached{"Attached"}else{"Detached"});
                            if ui.small_button(if s.favorites.contains(&sid){"Unpin"}else{"Pin session"}).clicked(){toggle(&mut s.favorites,sid);}
                            if ui.small_button(if s.muted.contains(&sid){"Unmute"}else{"Mute"}).clicked(){toggle(&mut s.muted,sid);}
                            if ui.add_enabled(!s.busy,egui::Button::new("+ Window")).clicked(){task=Some((id,Task::Create(Some(first.clone()))));}
                        });
                        for p in &panes{
                            ui.horizontal_wrapped(|ui|{
                                ui.monospace(format!("@{}   %{}",p.window,p.pane));
                                ui.label(p.agent());
                                if !p.state().is_empty(){ui.colored_label(tone(p.state()),p.state());}
                                if s.changes.contains(&p.window){ui.colored_label(GOLD,"Changed");}
                                if ui.button("Preview").clicked(){preview=Some((id,p.clone()));}
                            });
                        }
                        ui.separator();
                        ui.horizontal_wrapped(|ui|{
                            if ui.add(primary("Open here")).clicked(){
                                let label=format!("{} / {}",s.host.label(),first.title);
                                let key=(first.server,first.started,sid);
                                if let Some(i)=self.tabs.iter().position(|t|t.server_id==id&&t.key==key&&!t.closed){
                                    self.selected=Some(i);
                                }else if let Some(t)=Tab::open(id,label,&s.host,first,ui.ctx().clone()){
                                    self.selected=Some(self.tabs.len());self.tabs.push(t);
                                }else{self.text="Cannot start terminal.".into();}
                            }
                            if ui.button("External").clicked()&&terminal::external(&s.host,first,&self.prefs.terminal).is_err(){
                                self.text="Check the external terminal in Settings or use Copy attach.".into();
                            }
                            if ui.button("Copy attach").clicked(){ui.ctx().copy_text(terminal::command(&s.host,first));}
                        });
                    }));
                }
            });
        }
        if !found && (self.focused_only || !self.filter.is_empty()) {
            ui.label("No matching sessions");
        }
        if let Some((id, action)) = task {
            self.start(id, action, ui.ctx());
        }
        if let Some((id, p)) = preview {
            self.watch(id, p);
        }
        if let Some(id) = disconnect {
            self.disconnect(id);
        }
    }

    fn resize(&mut self, ctx: &egui::Context) {
        if self.mini {
            ctx.send_viewport_cmd(Win::InnerSize(self.restore_size));
            for s in &mut self.servers {
                s.next = Instant::now();
            }
        } else {
            self.restore_size = ctx.screen_rect().size().max(vec2(400., 360.));
            ctx.send_viewport_cmd(Win::InnerSize(vec2(380., 64.)));
        }
        self.mini = !self.mini;
    }
    pub fn render(&mut self, ctx: &egui::Context) {
        let before = self.selected;
        let total: usize = self.servers.iter().map(count).sum();
        let needs: usize = self.servers.iter().map(attention).sum();
        let changes: usize = self.servers.iter().map(|s| s.changes.len()).sum();
        egui::TopBottomPanel::top("toolbar")
            .frame(Frame::new().fill(CARD).inner_margin(10))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let title = if self.mini { "Expand" } else { "MuxRoost" };
                    if ui
                        .button(Text::new(title).size(17.).strong().color(MINT))
                        .clicked()
                    {
                        self.resize(ctx);
                    }
                    ui.label(format!("{total} panes"));
                    ui.colored_label(
                        if needs > 0 { GOLD } else { DIM },
                        format!("{needs} alerts"),
                    );
                    if !self.mini {
                        ui.label(format!("{changes} changed"));
                        if ui.button("Mini").clicked() {
                            self.resize(ctx);
                        }
                    }
                    if ui.checkbox(&mut self.prefs.pinned, "Pin").changed() {
                        ctx.send_viewport_cmd(Win::WindowLevel(if self.prefs.pinned {
                            egui::WindowLevel::AlwaysOnTop
                        } else {
                            egui::WindowLevel::Normal
                        }));
                    }
                    if !self.mini {
                        if ui.button("Settings").clicked() {
                            self.selected = None;
                            self.settings = !self.settings;
                        }
                        if ui.button("Minimize").clicked() {
                            ctx.send_viewport_cmd(Win::Minimized(true));
                        }
                        ui.colored_label(DIM, format!("v{}", env!("CARGO_PKG_VERSION")));
                    }
                });
            });
        if self.mini {
            return;
        }
        egui::TopBottomPanel::top("tabs").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(self.selected.is_none() && !self.settings, "Sessions")
                    .clicked()
                {
                    self.selected = None;
                    self.settings = false;
                }
                for (i, tab) in self.tabs.iter().enumerate() {
                    if ui
                        .selectable_label(self.selected == Some(i), &tab.name)
                        .clicked()
                    {
                        self.selected = Some(i);
                        self.settings = false;
                    }
                }
            });
        });
        let sidebar =
            ctx.screen_rect().width() >= 840. && self.selected.is_none() && !self.settings;
        if sidebar {
            egui::SidePanel::left("hosts")
                .resizable(false)
                .exact_width(213.)
                .frame(Frame::new().inner_margin(12).fill(CARD))
                .show(ctx, |ui| {
                    ScrollArea::vertical().show(ui, |ui| self.sidebar(ui));
                });
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(14))
            .show(ctx, |ui| {
                if let Some(i) = self.selected {
                    if ui.button("Detach tab").clicked() {
                        self.tabs.remove(i);
                        self.selected = None;
                    } else {
                        self.tabs[i].show(ui, before == Some(i), self.prefs.font_size);
                    }
                } else {
                    if !sidebar && !self.settings && !self.servers.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("All hosts").clicked() {
                                self.home(None);
                            }
                            if ui.button("+ Add host").clicked() {
                                self.home(None);
                                self.adding = true;
                            }
                        });
                    }
                    ScrollArea::vertical()
                        .id_salt(("page", self.active_host, self.adding, self.settings))
                        .show(ui, |ui| self.dashboard(ui));
                }
            });
        if self.selected.is_some() {
            self.watch = None;
        }
    }
}
