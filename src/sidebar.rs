use super::*;
use dashboard::{attention, count, tone, Dialog};
use egui::{vec2, Align2, Color32 as Color, FontId, Response, RichText as Text, ScrollArea, Ui};
use empty::plural;
use std::collections::BTreeMap;
use theme::{shortened, CARD, DIM, EDGE, GOLD, INK, RED};

const LINE: f32 = 28.;
const FOOTER: f32 = 84.;
// Three hosts stay reachable however short the window is.
const MIN_LIST: f32 = 3. * LINE;

struct Line {
    host: Host,
    server: Option<usize>,
}

// What a host needs you to know, in words as well as color.
fn state(id: usize, server: &Server) -> (String, Color) {
    match server.status.as_str() {
        "Online" => (Scope::Host(id).count(id, server).to_string(), DIM),
        "No server" => ("empty".into(), DIM),
        "Connecting" => ("connecting".into(), DIM),
        "Disconnected" if server.busy => ("connecting".into(), DIM),
        "Disconnected" => ("off".into(), DIM),
        _ => ("offline".into(), RED),
    }
}

impl App {
    fn host_line(&self, ui: &mut Ui, line: &Line) -> Response {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), LINE), egui::Sense::click());
        let name = self.prefs.host_label(&line.host);
        let selected = line
            .server
            .is_some_and(|id| self.scope == Scope::Host(id) && !self.adding && !self.settings);
        let painter = ui.painter();
        if selected || response.hovered() || response.has_focus() {
            let fill = if selected {
                ui.visuals().selection.bg_fill
            } else {
                EDGE
            };
            painter.rect_filled(rect, 6, fill);
        }
        let dot = rect.left_center() + vec2(10., 0.);
        let mut right = rect.right() - 8.;
        let mut write = |text: &str, color| {
            let at = egui::pos2(right, rect.center().y);
            let drawn = painter.text(
                at,
                Align2::RIGHT_CENTER,
                text,
                FontId::proportional(12.),
                color,
            );
            right = drawn.left() - 8.;
        };
        let mut hint = line.host.label();
        let spoken;
        if let Some(server) = line.server.map(|id| &self.servers[id]) {
            let id = server.slot;
            let (text, color) = state(id, server);
            write(&text, color);
            let alerts = attention(id, server);
            if alerts > 0 {
                write(&plural(alerts, "alert"), GOLD);
            }
            painter.circle_filled(dot, 4., tone(&server.status));
            hint.push_str(&format!("\n{}", server.status));
            if server.online() {
                hint.push_str(&format!(" · {}", plural(count(id, server), "pane")));
            }
            if let Some(retry) = server.retry_status(Instant::now()) {
                hint.push_str(&format!(" · {retry}"));
            }
            spoken = format!("{name}, {}, {}", server.status, plural(alerts, "alert"));
        } else {
            write("off", DIM);
            painter.circle_stroke(dot, 3.5, egui::Stroke::new(1_f32, DIM));
            hint.push_str("\nNot connected. Click to connect.");
            spoken = format!("{name}, not connected");
        }
        let left = rect.left() + 22.;
        let color = if line.server.is_some() { INK } else { DIM };
        // Ports and sockets tell similar hosts apart, so shorten what is before them.
        let (name, tail) = match self.prefs.display_name(&line.host) {
            Some(name) => (name.to_owned(), String::new()),
            None => line.host.label_parts(),
        };
        let tail = shortened(painter, &tail, 14., color, (right - left) * 0.7);
        let name = shortened(painter, &name, 14., color, right - left - tail.size().x);
        let y = rect.center().y - name.size().y / 2.;
        let end = left + name.size().x;
        painter.galley(egui::pos2(left, y), name, color);
        painter.galley(egui::pos2(end, y), tail, color);
        response.widget_info(|| {
            let kind = egui::WidgetType::SelectableLabel;
            egui::WidgetInfo::selected(kind, true, selected, &spoken)
        });
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        response.on_hover_text(hint)
    }

    // Connected and saved hosts together, by group.
    fn host_groups(&self) -> BTreeMap<String, Vec<Line>> {
        let mut groups = BTreeMap::<String, Vec<Line>>::new();
        for host in &self.prefs.saved {
            // One profile and its running connection share a line, even if the
            // connection uses a temporary tmux path.
            let server = self
                .servers
                .iter()
                .position(|s| s.host.same_destination(host));
            let group = self.prefs.group(host).trim().to_owned();
            groups.entry(group).or_default().push(Line {
                host: host.clone(),
                server,
            });
        }
        for (id, server) in self.servers.iter().enumerate() {
            let saved = &self.prefs.saved;
            if !saved.iter().any(|h| h.same_destination(&server.host)) {
                groups.entry(String::new()).or_default().push(Line {
                    host: server.host.clone(),
                    server: Some(id),
                });
            }
        }
        groups
    }

    fn group_menu(&mut self, ui: &mut Ui, group: &str, lines: &[Line]) -> Option<bool> {
        if !lines
            .iter()
            .any(|line| self.prefs.saved.contains(&line.host))
        {
            return None;
        }
        let mut chosen = None;
        let mut open = false;
        let menu = ui.menu_button("•••", |ui| {
            open = true;
            if ui
                .button("Connect all")
                .on_hover_text("Connect saved hosts in this group")
                .clicked()
            {
                chosen = Some(true);
                ui.close_menu();
            }
            if ui
                .button("Disconnect all")
                .on_hover_text("Detach embedded tabs in this group. tmux jobs keep running.")
                .clicked()
            {
                chosen = Some(false);
                ui.close_menu();
            }
        });
        self.chooser_open |= open;
        let label = if group.is_empty() { "Ungrouped" } else { group };
        menu.response.widget_info(|| {
            let text = format!("Actions for {label}");
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text)
        });
        chosen
    }

    pub(crate) fn host_list(&mut self, ui: &mut Ui) {
        let mut action = None;
        let mut selected = None;
        for (group, lines) in self.host_groups() {
            ui.push_id(("host-group", &group), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size.y = 22.;
                    ui.spacing_mut().button_padding = vec2(6., 0.);
                    let label = if group.is_empty() {
                        "Ungrouped"
                    } else {
                        &group
                    };
                    let width = ui.available_width() - 44.;
                    let title = shortened(ui.painter(), label, 12., DIM, width);
                    let (rect, _) = ui.allocate_exact_size(vec2(width, 24.), egui::Sense::hover());
                    let at = rect.left_center() - vec2(0., title.size().y / 2.);
                    ui.painter().galley(at, title, DIM);
                    if let Some(connect) = self.group_menu(ui, &group, &lines) {
                        let hosts: Vec<_> = lines.iter().map(|l| l.host.clone()).collect();
                        action = Some((hosts, connect));
                    }
                });
                ui.spacing_mut().item_spacing.y = 0.;
                for (index, line) in lines.iter().enumerate() {
                    let clicked = ui.push_id(index, |ui| self.host_line(ui, line).clicked());
                    if clicked.inner {
                        selected = Some((line.host.clone(), line.server));
                    }
                }
            });
        }
        if let Some((hosts, connect)) = action {
            self.group_action(&hosts, connect);
        } else if let Some((host, server)) = selected {
            if server.is_some() {
                self.home(server);
            } else {
                self.home(None);
                self.add(host, false);
            }
        }
    }

    // `height` is the space for the whole sidebar. The footer keeps its place
    // while the hosts scroll.
    pub(crate) fn sidebar(&mut self, ui: &mut Ui, height: f32) {
        let top = ui.cursor().top();
        ui.spacing_mut().item_spacing.y = 2.;
        ui.spacing_mut().interact_size.y = 30.;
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
        ui.horizontal(|ui| {
            ui.label(Text::new("HOSTS").small().strong().color(DIM));
            if ui.button("+ Add host").clicked() {
                self.home(None);
                self.watch = None;
                self.adding = true;
                self.form = Form::default();
                self.aliases = connect::aliases();
            }
        });
        let used = ui.cursor().top() - top;
        let list = (height - used - FOOTER).max(MIN_LIST);
        ScrollArea::vertical()
            .id_salt("hosts")
            .max_height(list)
            .min_scrolled_height(list)
            .auto_shrink([false, false])
            .show(ui, |ui| self.host_list(ui));
        self.sidebar_footer(ui);
    }

    fn sidebar_footer(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.checkbox(&mut self.prefs.quiet, "Quiet mode")
            .on_hover_text("Suppress desktop notifications. Alerts and history stay visible.");
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding.x = 7.;
            ui.spacing_mut().item_spacing.x = 5.;
            let button = |text: &str| egui::Button::new(Text::new(text).size(13.)).fill(CARD);
            if ui
                .add(button("History"))
                .on_hover_text("Notification history")
                .clicked()
            {
                self.dialog = Some(Dialog::History);
                self.host_drawer = false;
            }
            if ui
                .add(button("Profiles"))
                .on_hover_text("Manage saved hosts")
                .clicked()
            {
                self.workspace.dashboard();
                self.settings_section = dashboard::SettingsSection::Hosts;
                self.settings = true;
                self.host_drawer = false;
            }
            if ui.add(button("Quit")).clicked() {
                ui.ctx().send_viewport_cmd(Win::Close);
            }
        });
    }

    pub(crate) fn group_action(&mut self, hosts: &[Host], connect: bool) {
        let mut changed = 0;
        let mut skipped = 0;
        for host in hosts {
            if !self.prefs.saved.contains(host) {
                continue;
            }
            let id = self
                .servers
                .iter()
                .position(|s| s.host.same_destination(host));
            if let Some(id) = id {
                let server = &self.servers[id];
                if server.host != *host || server.busy {
                    skipped += 1;
                    continue;
                }
                if connect {
                    if server.online() || server.pending.is_some() {
                        continue;
                    }
                    let server = &mut self.servers[id];
                    server.paused = false;
                    server.status = "Connecting".into();
                    server.next = Instant::now();
                } else {
                    if server.status == "Disconnected" {
                        continue;
                    }
                    self.disconnect(id);
                }
            } else if connect {
                self.add(host.clone(), false);
                if !self.servers.iter().any(|s| s.host == *host) {
                    skipped += 1;
                    continue;
                }
            } else {
                continue;
            }
            changed += 1;
        }
        self.home(None);
        self.notice.info(format!(
            "{} {changed} hosts · {skipped} skipped (busy or different profile)",
            if connect {
                "Connecting to"
            } else {
                "Disconnected"
            }
        ));
    }
}
