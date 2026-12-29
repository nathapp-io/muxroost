use super::*;
use dashboard::{age, primary, tone};
use egui::{vec2, Color32 as Color, Frame, RichText as Text, ScrollArea, Ui};
use sessions::Row;
use theme::{DIM, GOLD, MINT};

impl App {
    pub(crate) fn preview(&mut self, ui: &mut Ui, row: &Row) {
        let id = row.key.host;
        let mut index = self
            .watch
            .as_ref()
            .filter(|watch| watch.id == id)
            .and_then(|watch| row.panes.iter().position(|pane| pane.same(&watch.pane)))
            .unwrap_or(0);
        let host = self.prefs.host_label(&self.servers[id].host);
        ui.horizontal_wrapped(|ui| {
            ui.allocate_ui_with_layout(
                vec2(ui.available_width().min(260.), 36.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add(egui::Label::new(Text::new(&row.panes[index].title).strong()).truncate())
                },
            )
            .inner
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
            let pane = &row.panes[index];
            if !pane.state().is_empty() {
                let stale = self.servers[id].stale();
                ui.colored_label(
                    if stale { DIM } else { tone(pane.state()) },
                    format!("{} · {}", pane.status_source(), pane.state()),
                );
                if pane.work != Default::default() {
                    ui.colored_label(tone("background"), pane.work.label());
                }
            } else {
                ui.weak("No pane event")
                    .on_hover_text("Settings → Agent status and setup");
            }
        });
        let pane = &row.panes[index];
        if !self
            .watch
            .as_ref()
            .is_some_and(|w| w.id == id && pane.same(&w.pane))
        {
            self.watch(id, pane.clone());
        }
        let stale = self.servers[id].stale();
        let Some(w) = self.watch.as_mut() else {
            if stale {
                ui.weak("No preview. This host is offline and the session was not open.");
            }
            return;
        };
        let mut open = false;
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(
                if w.paused || w.failed || stale {
                    GOLD
                } else {
                    MINT
                },
                if stale {
                    "STALE"
                } else if w.paused {
                    "PAUSED"
                } else if w.failed {
                    "NOT UPDATING"
                } else {
                    "● LIVE"
                },
            );
            if let Some(t) = w.at {
                ui.label(age(ui.ctx(), t));
            }
            if ui
                .add_enabled(
                    !stale,
                    egui::Button::new(if w.paused { "Resume" } else { "Pause" }),
                )
                .clicked()
            {
                w.paused = !w.paused;
            }
            if ui.button("Copy output").clicked() {
                ui.ctx().copy_text(w.snapshot.clone());
            }
            if ui
                .add_enabled(!stale, egui::Button::new("External"))
                .clicked()
                && terminal::external(
                    &self.servers[id].host,
                    pane,
                    self.prefs
                        .terminal_executable(self.launch_terminal.as_deref()),
                    self.handoff_errors.0.clone(),
                )
                .is_err()
            {
                self.notice.error(terminal::HANDOFF_ERROR);
            }
            if ui.button("Copy attach").clicked() {
                ui.ctx()
                    .copy_text(terminal::command(&self.servers[id].host, pane));
            }
            open = ui
                .add_enabled(!stale, primary("Open here"))
                .on_hover_text("Enter opens the selected session")
                .on_disabled_hover_text("Available when the host is back online")
                .clicked();
        });
        Frame::new()
            .fill(Color::from_rgb(11, 14, 18))
            .inner_margin(8)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ScrollArea::both()
                    .id_salt(("preview", w.token))
                    .auto_shrink([false, false])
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
}
