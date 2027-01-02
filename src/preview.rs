use super::*;
use dashboard::{age, primary, tone};
use egui::{vec2, Color32 as Color, Frame, RichText as Text, ScrollArea, Ui};
use sessions::Row;
use theme::{DIM, GOLD, MINT};

impl App {
    pub(crate) fn can_preview(&self, id: usize, pane: &Pane) -> bool {
        self.servers
            .get(id)
            .is_some_and(|s| s.online() && !s.paused && s.panes.iter().any(|p| p.same(pane)))
    }

    pub(crate) fn watch(&mut self, id: usize, pane: Pane) {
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

    pub(crate) fn capture(&mut self) {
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

    pub(crate) fn update_preview_worker(&mut self, ctx: &egui::Context, minimized: bool) {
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

    pub(crate) fn preview_visible(&self, minimized: bool) -> bool {
        self.mini.is_none()
            && self.workspace.primary.is_none()
            && !self.settings
            && !self.adding
            && !minimized
    }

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
