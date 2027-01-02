use super::*;
use dashboard::{age, primary, tone};
use egui::{vec2, Color32 as Color, Frame, RichText as Text, ScrollArea, Ui};
use sessions::Row;
use theme::{DIM, GOLD, MINT};

impl Watch {
    // An inventory reply permits a retry, but only a successful capture can
    // mark output live. Never cancel a retry still awaiting its first sample.
    pub(crate) fn retry_failed_capture(&mut self) {
        if self.failed
            && self.worker.as_ref().is_some_and(|worker| {
                worker
                    .latest
                    .borrow()
                    .as_ref()
                    .is_some_and(|sample| sample.text.is_err())
            })
        {
            self.worker = None;
        }
    }
}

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
            manual: false,
            id,
            pane,
            snapshot: String::new(),
            at: None,
            paused: false,
            reconnecting: false,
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
                // Recovery of the host does not refresh the retained snapshot.
                w.failed = true;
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
                w.reconnecting = false;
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
            w.reconnecting = w.at.is_some();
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
        let target = row.representative();
        // Keep a user's chosen pane across reordering, but use the newest
        // metadata. Fall back to the alert when that pane has disappeared.
        let (mut selected, mut manual) = self
            .watch
            .as_ref()
            .filter(|w| w.id == id && (w.manual || w.paused))
            .and_then(|w| {
                row.panes
                    .iter()
                    .find(|p| p.same(&w.pane))
                    .map(|p| (p, w.manual))
            })
            .unwrap_or((target, false));
        let host = self.target_host(id);
        let compact = ui.available_width() < 625.;
        let muted = self.servers[id].muted.contains(&row.key.session);
        ui.horizontal_wrapped(|ui| {
            ui.allocate_ui_with_layout(
                vec2(
                    ui.available_width().min(if compact { 180. } else { 260. }),
                    36.,
                ),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    let title = theme::SessionTitle {
                        session: &selected.title,
                        host: &host,
                        session_first: compact,
                        protected: self.protected(row.key),
                    };
                    let text = title.fit(ui, "");
                    let response = ui.add(egui::Label::new(Text::new(text).strong()).truncate());
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Label, true, title.full())
                    });
                    response.on_hover_text(title.full());
                },
            );
            if muted {
                ui.colored_label(DIM, "Muted")
                    .on_hover_text("Excluded from alerts and notification history");
            }
            if row.panes.len() > 1 {
                egui::ComboBox::from_id_salt(("panes", row.key))
                    .selected_text(format!("@{}  %{}", selected.window, selected.pane))
                    .show_ui(ui, |ui| {
                        for p in &row.panes {
                            let source = p.source().unwrap_or(&p.command);
                            let label =
                                format!("@{} %{} · {source} {}", p.window, p.pane, p.state());
                            if ui
                                .push_id((p.window, p.pane), |ui| {
                                    ui.selectable_label(p.same(selected), label)
                                })
                                .inner
                                .clicked()
                            {
                                selected = p;
                                manual = true;
                            }
                        }
                    })
                    .response
                    .on_hover_text("Select window and pane");
            }
            if row.needs
                && !selected.same(target)
                && ui
                    .push_id((target.window, target.pane), |ui| {
                        ui.button(format!("{} in %{} · View", row.state, target.pane))
                    })
                    .inner
                    .clicked()
            {
                selected = target;
                manual = false;
            }
            let pane = selected;
            if !pane.state().is_empty() {
                let stale = self.servers[id].stale();
                let status = if compact {
                    pane.state().to_owned()
                } else {
                    format!("{} · {}", pane.status_source(), pane.state())
                };
                ui.add(
                    egui::Label::new(Text::new(status).color(if stale {
                        DIM
                    } else {
                        tone(pane.state())
                    }))
                    .truncate(),
                );
                if pane.work != Default::default() {
                    ui.colored_label(tone("background"), pane.work.label());
                }
            } else {
                ui.weak("No pane event")
                    .on_hover_text("Settings → Notifications → Agent status and setup");
            }
        });
        let pane = selected;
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
        w.manual = manual;
        let mut open = false;
        // A poll may change the preview between press and release. The watch
        // token also invalidates a menu if the same pane is selected again.
        ui.push_id(("preview-actions", w.token), |ui| {
            ui.horizontal_wrapped(|ui| {
                let retained = stale || w.failed || w.reconnecting;
                ui.colored_label(
                    if w.paused || retained || w.at.is_none() {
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
                    } else if w.reconnecting {
                        "Reconnecting…"
                    } else if w.at.is_none() {
                        "Connecting…"
                    } else {
                        "● LIVE"
                    },
                );
                if let Some(t) = w.at {
                    let last = age(ui.ctx(), t);
                    ui.label(if retained && !compact {
                        format!("Last received {last}")
                    } else {
                        last
                    });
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
                open = ui
                    .add_enabled(!stale, primary("Open session"))
                    .on_hover_text(
                        "Attach to the active tmux pane, which may differ from this preview",
                    )
                    .on_disabled_hover_text("Available when the host is back online")
                    .clicked();
                let mut secondary = |ui: &mut Ui| {
                    let copy = if retained {
                        "Copy last output"
                    } else {
                        "Copy output"
                    };
                    if ui
                        .add_enabled(
                            w.at.is_some() && !w.snapshot.is_empty(),
                            egui::Button::new(copy),
                        )
                        .clicked()
                    {
                        ui.ctx().copy_text(w.snapshot.clone());
                        if compact {
                            ui.close_menu();
                        }
                    }
                    if ui
                        .add_enabled(!stale, egui::Button::new("External"))
                        .clicked()
                    {
                        if compact {
                            ui.close_menu();
                        }
                        if terminal::external(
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
                    }
                    if ui.button("Copy attach").clicked() {
                        if compact {
                            ui.close_menu();
                        }
                        ui.ctx()
                            .copy_text(terminal::command(&self.servers[id].host, pane));
                    }
                };
                if compact {
                    ui.menu_button("More", &mut secondary);
                } else {
                    secondary(ui);
                }
            })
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
