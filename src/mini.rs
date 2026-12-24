use super::*;
use egui::{vec2, Frame, Rect, Vec2};
use theme::{BG, CARD, DIM, EDGE, GOLD, MINT};

pub(crate) const OPEN_MOD: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};

fn elapsed_label(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {:02}s", seconds / 60, seconds % 60),
        _ => format!("{}h {:02}m", seconds / 3600, seconds / 60 % 60),
    }
}

#[test]
fn elapsed_labels_keep_mini_compact() {
    assert_eq!(elapsed_label(Duration::from_secs(59)), "59s");
    assert_eq!(elapsed_label(Duration::from_secs(61)), "1m 01s");
    assert_eq!(elapsed_label(Duration::from_secs(3660)), "1h 01m");
}

fn terminal_shortcut(
    input: &egui::InputState,
    displayed: &[sessions::Key],
) -> Option<sessions::Key> {
    use egui::Key::*;
    if !input.focused {
        return None;
    }
    let digits = [Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9];
    input.events.iter().find_map(|event| {
        let egui::Event::Key {
            key,
            pressed: true,
            repeat: false,
            modifiers,
            ..
        } = event
        else {
            return None;
        };
        if !modifiers.matches_exact(egui::Modifiers::COMMAND) {
            return None;
        }
        displayed
            .get(digits.iter().position(|digit| digit == key)?)
            .copied()
    })
}

fn order_rows(rows: &mut [sessions::Row]) {
    // Stable within each group so polling does not shuffle equivalent rows.
    rows.sort_by_key(|row| (!row.needs, !row.pinned));
}

fn agent_icon(p: &egui::Painter, center: egui::Pos2, agent: &str) {
    use egui::{Color32, Stroke};
    let color = match agent {
        "Claude Code" => Color32::from_rgb(255, 153, 102),
        "Codex" => theme::INK,
        "nax" => Color32::from_rgb(191, 155, 255),
        _ => DIM,
    };
    p.rect_filled(
        Rect::from_center_size(center, Vec2::splat(27.)),
        7,
        color.gamma_multiply(0.10),
    );
    let stroke = Stroke::new(1.8_f32, color);
    let line = |a: Vec2, b: Vec2| p.line_segment([center + a, center + b], stroke);
    match agent {
        "Claude Code" => {
            for i in 0..12 {
                let ray = Vec2::angled(i as f32 * std::f32::consts::TAU / 12. + 0.15);
                line(ray * 1.5, ray * if i % 2 == 0 { 9. } else { 7. });
            }
        }
        "nax" => {
            for x in [-7., 0.] {
                line(vec2(x, 5.), vec2(x + 4., -5.));
                line(vec2(x + 4., -5.), vec2(x + 7., 5.));
            }
        }
        _ => {
            if agent == "Codex" {
                let points = (0..6)
                    .map(|i| center + Vec2::angled(i as f32 * std::f32::consts::TAU / 6.) * 10.)
                    .collect();
                p.add(egui::Shape::closed_line(
                    points,
                    Stroke::new(1.3_f32, color),
                ));
            }
            line(vec2(-4., -3.), vec2(-1., 0.));
            line(vec2(-1., 0.), vec2(-4., 3.));
            line(vec2(0., 3.), vec2(4., 3.));
        }
    }
}

fn status_badge(p: &egui::Painter, row: Rect, state: &str) {
    let color = dashboard::tone(state);
    let mut label = state.to_owned();
    if let Some(initial) = label.get_mut(..1) {
        initial.make_ascii_uppercase();
    }
    let text = p.layout_no_wrap(label, egui::FontId::proportional(12.), color);
    let center = row.right_center() - vec2(10. + (text.size().x + 33.) * 0.5, 0.);
    let badge = Rect::from_center_size(center, vec2(text.size().x + 33., 23.));
    p.rect_filled(badge, 12, color.gamma_multiply(0.11));
    let dot = badge.left_center() + vec2(12., 0.);
    if matches!(state, "working" | "waiting" | "background")
        && p.is_visible()
        && !p.ctx().input(|i| i.viewport().minimized == Some(true))
    {
        let phase = p.ctx().input(|i| (i.time * 3.6).sin() as f32 * 0.5 + 0.5);
        p.circle_filled(
            dot,
            5. + 2. * phase,
            color.gamma_multiply(0.30 - 0.15 * phase),
        );
        p.ctx().request_repaint_after(Duration::from_millis(66));
    }
    p.circle_filled(dot, 3., color);
    p.galley(
        badge.left_center() + vec2(22., -text.size().y * 0.5),
        text,
        color,
    );
}

const HEADER: f32 = 56.;
const ROW: f32 = 44.;

pub(crate) fn bounds(rows: usize, available: Vec2) -> Vec2 {
    vec2(380., HEADER + ROW * rows.clamp(1, 8) as f32).min(available)
}

pub(crate) struct Desktop {
    size: Vec2,
    maximized: bool,
    requested: Option<Vec2>,
    displayed: Vec<sessions::Key>,
    pub(crate) terminal: Option<sessions::Key>,
}

fn available(ctx: &egui::Context) -> Vec2 {
    ctx.input(|i| {
        let v = i.viewport();
        let trim = match (v.outer_rect, v.inner_rect) {
            (Some(outer), Some(inner)) => (outer.size() - inner.size()).max(Vec2::ZERO),
            _ => Vec2::ZERO,
        };
        (v.monitor_size.unwrap_or(Vec2::splat(f32::INFINITY)) - trim).max(Vec2::splat(1.))
    })
}

impl Desktop {
    pub(crate) fn expanded(&self) -> ([f32; 2], bool) {
        ([self.size.x, self.size.y], self.maximized)
    }
}

impl App {
    // eframe saves the current native size, including Mini and compact terminals.
    pub(crate) fn restore_dashboard(&mut self, ctx: &egui::Context) {
        let current = ctx.screen_rect().size();
        let saved = self.prefs.expanded_on_launch.take();
        let (size, maximized) = match saved {
            Some(([x, y], maximized)) if x.is_finite() && y.is_finite() && x > 0. && y > 0. => {
                (vec2(x, y), maximized)
            }
            // Recover Mini dimensions persisted by older versions.
            _ if current.x <= 381. && current.y <= 410. => (vec2(980., 700.), false),
            _ => return,
        };
        ctx.send_viewport_cmd(Win::InnerSize(size.min(available(ctx))));
        if maximized {
            ctx.send_viewport_cmd(Win::Maximized(true));
        }
    }

    pub(crate) fn fit_dashboard_after_display_change(&mut self, ctx: &egui::Context) {
        let Some(monitor) = ctx.input(|i| {
            let v = i.viewport();
            if v.minimized == Some(true) || v.fullscreen == Some(true) || v.maximized == Some(true)
            {
                return None;
            }
            v.monitor_size
                .filter(|m| m.is_finite() && m.x > 1. && m.y > 1.)
        }) else {
            return;
        };
        // No monitor origin is available here. Let the compositor choose the position.
        if self
            .dashboard_monitor
            .replace(monitor)
            .is_some_and(|last| last != monitor)
        {
            self.mini_position = None;
            let current = ctx.screen_rect().size();
            let fitted = current.min(available(ctx));
            if fitted != current {
                ctx.send_viewport_cmd(Win::InnerSize(fitted));
            }
        }
    }

    pub(crate) fn recover_window(&mut self, ctx: &egui::Context, area: Option<[i32; 4]>) {
        self.mini_position = None;
        let (origin, limit) = match area {
            Some([x, y, w, h]) if w > 0 && h > 0 => {
                (egui::pos2(x as f32, y as f32), vec2(w as f32, h as f32))
            }
            _ => (egui::Pos2::ZERO, available(ctx).min(vec2(1024., 768.))),
        };
        // Leave space for native decorations. Keep the current workspace and pin state.
        let size = self
            .mini
            .as_ref()
            .and_then(|d| d.requested)
            .unwrap_or(vec2(980., 700.))
            .min((limit - vec2(48., 80.)).max(Vec2::splat(1.)));
        ctx.send_viewport_cmd(Win::Minimized(false));
        ctx.send_viewport_cmd(Win::Fullscreen(false));
        ctx.send_viewport_cmd(Win::Maximized(false));
        ctx.send_viewport_cmd(Win::InnerSize(size));
        ctx.send_viewport_cmd(Win::OuterPosition(origin + (limit - size) * 0.5));
        ctx.send_viewport_cmd(Win::Focus);
        ctx.request_repaint();
    }

    pub(crate) fn resize(&mut self, ctx: &egui::Context) {
        self.host_drawer = false;
        self.chooser_open = false;
        self.terminal_layout = None;
        ctx.memory_mut(|m| {
            m.close_popup();
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        if let Some(desktop) = self.mini.take() {
            // Compact terminals are wider and may have been moved by the compositor.
            if desktop.terminal.is_none() {
                self.mini_position = ctx.input(|i| {
                    let view = i.viewport();
                    Some((view.outer_rect?.min, view.monitor_size?))
                });
            }
            if let Some(key) = desktop.terminal.filter(|key| self.tabs.contains_key(key)) {
                if self.workspace.primary == Some(key) || self.workspace.secondary == Some(key) {
                    self.workspace.focus = Some(key);
                } else {
                    self.workspace.open(key);
                }
                self.settings = false;
                self.watch = None;
            }
            self.dashboard_monitor = None;
            let limit = available(ctx);
            ctx.send_viewport_cmd(Win::InnerSize(desktop.size.min(limit)));
            if desktop.maximized {
                ctx.send_viewport_cmd(Win::Maximized(true));
            }
            for server in &mut self.servers {
                server.next = Instant::now();
            }
        } else {
            let desktop = ctx.input(|i| Desktop {
                size: i.screen_rect().size(),
                maximized: i.viewport().maximized == Some(true),
                requested: None,
                displayed: Vec::new(),
                terminal: None,
            });
            if desktop.maximized {
                ctx.send_viewport_cmd(Win::Maximized(false));
            }
            self.mini = Some(desktop);
        }
        ctx.request_repaint();
    }

    pub(crate) fn shortcut(&self, index: usize) -> String {
        format!("{OPEN_MOD}+Shift+{}", self.prefs.shortcuts[index])
    }

    pub(crate) fn toggle_pin(&mut self, ctx: &egui::Context) {
        self.prefs.pinned = !self.prefs.pinned;
        ctx.send_viewport_cmd(Win::WindowLevel(if self.prefs.pinned {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        }));
    }

    pub(crate) fn window_shortcuts(&mut self, ctx: &egui::Context) {
        let keys = self
            .prefs
            .shortcuts
            .map(|c| egui::Key::from_name(&c.to_string()));
        let mut mini = false;
        let mut pin = false;
        let mut back = false;
        let in_terminal = self.mini.as_ref().is_some_and(|d| d.terminal.is_some());
        ctx.input_mut(|input| {
            if !input.focused {
                return;
            }
            input.events.retain(|event| {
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
                if !modifiers.matches_exact(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT) {
                    return true;
                }
                match key {
                    k if Some(*k) == keys[0] => mini |= !repeat,
                    k if Some(*k) == keys[1] => pin |= !repeat,
                    k if in_terminal && Some(*k) == keys[2] => back |= !repeat,
                    _ => return true,
                }
                false
            });
        });
        if pin {
            self.toggle_pin(ctx);
        }
        if back {
            self.back_to_list(ctx);
        } else if mini && self.confirmation.is_none() {
            self.resize(ctx);
        }
    }

    pub(crate) fn pin_window(&mut self, ui: &mut egui::Ui) {
        let mut pinned = self.prefs.pinned;
        if ui
            .checkbox(&mut pinned, "Pin")
            .on_hover_text(self.shortcut(1))
            .changed()
        {
            self.toggle_pin(ui.ctx());
        }
    }

    fn mini_background(&self, color: egui::Color32) -> egui::Color32 {
        if self.prefs.pinned && self.mini.is_some() {
            color.gamma_multiply(f32::from(self.prefs.mini_opacity) / 100.)
        } else {
            color
        }
    }

    pub(crate) fn back_to_list(&mut self, ctx: &egui::Context) {
        if let Some(desktop) = &mut self.mini {
            desktop.terminal = None;
            desktop.displayed.clear();
        }
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        ctx.request_repaint();
    }

    fn mini_size(&mut self, ctx: &egui::Context, size: Vec2) {
        let desktop = self.mini.as_mut().unwrap();
        if desktop.requested != Some(size) && !ctx.input(|i| i.viewport().minimized == Some(true)) {
            ctx.send_viewport_cmd(Win::InnerSize(size));
            // Restore once on entry, never on polls or after a monitor size change.
            if desktop.requested.is_none() && desktop.terminal.is_none() {
                if let Some((pos, monitor)) = self.mini_position.take() {
                    let valid = ctx.input(|i| {
                        let v = i.viewport();
                        v.monitor_size == Some(monitor)
                            && v.outer_rect.is_some_and(|r| {
                                let delta = (pos - r.min).abs();
                                delta.x < monitor.x && delta.y < monitor.y
                            })
                    });
                    if valid {
                        ctx.send_viewport_cmd(Win::OuterPosition(pos));
                    }
                }
            }
            desktop.requested = Some(size);
        }
    }

    fn compact_terminal(&mut self, ctx: &egui::Context, key: sessions::Key) {
        self.mini_size(ctx, vec2(640., 396.).min(available(ctx)));
        let mut back = false;
        let mut expand = false;
        let title = self
            .tabs
            .get(&key)
            .map(|tab| {
                format!(
                    "{} · {}",
                    tab.name,
                    self.prefs.host_label(&self.servers[key.host].host)
                )
            })
            .unwrap_or_default();
        egui::TopBottomPanel::top("compact-terminal-header")
            .frame(
                Frame::new()
                    .fill(self.mini_background(CARD))
                    .inner_margin(7),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    back = ui
                        .button("Back")
                        .on_hover_text(format!("Sessions · {}", self.shortcut(2)))
                        .clicked();
                    expand = ui
                        .button("Expand")
                        .on_hover_text(self.shortcut(0))
                        .clicked();
                    self.pin_window(ui);
                    ui.add(egui::Label::new(title).truncate());
                });
            });
        if back {
            self.back_to_list(ctx);
            return;
        }
        if expand {
            self.resize(ctx);
            return;
        }
        let opacity = if self.prefs.pinned {
            f32::from(self.prefs.mini_opacity) / 100.
        } else {
            1.
        };
        egui::CentralPanel::default()
            .frame(Frame::new().fill(self.mini_background(BG)).inner_margin(8))
            .show(ctx, |ui| {
                let area = ui.available_rect_before_wrap();
                let active = !dashboard::other_keyboard_focus(ctx)
                    && dashboard::terminal_focus(ui, area, false)
                    && ctx.output(|o| o.num_completed_passes == 0)
                    && !ctx.input(|i| {
                        i.events
                            .iter()
                            .any(|e| matches!(e, egui::Event::WindowFocused(_)))
                    });
                if let Some(tab) = self.tabs.get_mut(&key) {
                    tab.show(ui, active, self.prefs.font_size, opacity);
                } else {
                    ui.label("Terminal unavailable. Go back to the session list.");
                }
            });
    }

    pub(crate) fn mini_view(&mut self, ctx: &egui::Context) {
        if let Some(key) = self.mini.as_ref().and_then(|d| d.terminal) {
            self.compact_terminal(ctx, key);
            return;
        }
        let mut rows: Vec<_> = self
            .servers
            .iter()
            .enumerate()
            .flat_map(|(id, server)| sessions::rows(id, server, ""))
            .collect();
        order_rows(&mut rows);
        let needs = rows.iter().filter(|row| row.needs).count();
        let active = rows
            .iter()
            .filter(|row| matches!(row.state.as_str(), "working" | "active" | "background"))
            .count();
        let totals = sessions::work_counts(&rows).label();
        let extra = if totals.is_empty() { 0. } else { 20. };
        let limit = available(ctx);
        self.mini_size(
            ctx,
            (bounds(rows.len(), limit) + vec2(0., extra)).min(limit),
        );
        let desktop = self.mini.as_mut().unwrap();
        // Resolve digits against the last painted order. A poll can reorder
        // rows before we handle input, or remove the intended session entirely.
        let mut open = ctx.input(|i| terminal_shortcut(i, &desktop.displayed));
        desktop.displayed = rows.iter().take(9).map(|row| row.key).collect();
        let mut expand = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        egui::TopBottomPanel::top("mini-header")
            .exact_height(HEADER + extra)
            .frame(
                Frame::new()
                    .fill(self.mini_background(CARD))
                    .inner_margin(10),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.available_width() >= 360. {
                        theme::mark(ui);
                    }
                    expand |= ui
                        .button(egui::RichText::new("Expand").color(MINT))
                        .on_hover_text(self.shortcut(0))
                        .clicked();
                    self.pin_window(ui);
                    if theme::icon_button(ui, theme::Icon::Minimize, "Minimize").clicked() {
                        ctx.send_viewport_cmd(Win::Minimized(true));
                    }
                    let badge = ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("{needs} alerts · {active} active")).color(
                                if needs > 0 {
                                    GOLD
                                } else if active > 0 {
                                    MINT
                                } else {
                                    DIM
                                },
                            ),
                        )
                        .truncate()
                        .sense(egui::Sense::drag()),
                    );
                    if badge
                        .on_hover_cursor(egui::CursorIcon::Grab)
                        .on_hover_text("Drag to move Mini")
                        .drag_started_by(egui::PointerButton::Primary)
                    {
                        ctx.send_viewport_cmd(Win::StartDrag);
                    }
                });
                if !totals.is_empty() {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&totals)
                                .size(12.)
                                .color(dashboard::tone("background")),
                        )
                        .truncate(),
                    );
                }
            });

        egui::CentralPanel::default()
            .frame(Frame::new().fill(self.mini_background(BG)))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                if rows.is_empty() {
                    ui.add_sized([ui.available_width(), ROW], egui::Label::new("No sessions"));
                    return;
                }
                egui::ScrollArea::vertical()
                    .max_height(8. * ROW)
                    .min_scrolled_height(0.)
                    .show_rows(ui, ROW, rows.len(), |ui, range| {
                        for index in range {
                            let row = &rows[index];
                            let key = row.key;
                            let pane = &row.panes[0];
                            let host = self.prefs.host_label(&self.servers[key.host].host);
                            let status_pane = row.panes.iter().find(|p| p.state() == row.state);
                            let agent = status_pane.and_then(Pane::source);
                            let work = sessions::work_counts(std::slice::from_ref(row)).label();
                            let host = match agent {
                                Some(agent) => format!("{agent} · {host}"),
                                None => host,
                            };
                            let host = match self.servers[key.host].timers.get(&key) {
                                Some((_, since)) => format!("{} · {host}", elapsed_label(since.elapsed())),
                                None => host,
                            };
                            let lock = if self.workspace.protected.contains(&key) {
                                "🔒 "
                            } else {
                                ""
                            };
                            let title = format!("{lock}{}", pane.title);
                            let rect = ui.allocate_space(vec2(ui.available_width(), ROW)).1;
                            let button = ui.interact(rect, ui.id().with(key), egui::Sense::click());
                            let painter = ui.painter();
                            if button.hovered() || button.has_focus() {
                                painter.rect_filled(rect, 0, CARD);
                            }
                            painter.hline(
                                rect.x_range(),
                                rect.top(),
                                egui::Stroke::new(1_f32, EDGE),
                            );
                            if index < 9 {
                                painter.text(rect.left_center() + vec2(13.,0.),egui::Align2::CENTER_CENTER,(index+1).to_string(),egui::FontId::monospace(12.), DIM);
                            }
                            agent_icon(painter, rect.left_center() + vec2(40., 0.), agent.unwrap_or(""));
                            let center = rect.left_center() + vec2(63., 0.);
                            let has_work = !work.is_empty();
                            let badge_space = if !has_work { 122. } else {
                                let details = painter.layout_no_wrap(work,egui::FontId::proportional(11.),dashboard::tone("background"));
                                let width = details.size().x;
                                painter.galley(rect.right_center() - vec2(width+11.,-3.),details,DIM);
                                (width+18.).max(122.)
                            };
                            let text = painter.with_clip_rect(Rect::from_min_max(
                                rect.min,
                                rect.right_bottom() - vec2(badge_space, 0.),
                            ));
                            text.text(
                                center - vec2(0., 9.),
                                egui::Align2::LEFT_CENTER,
                                &title,
                                egui::FontId::proportional(14.),
                                theme::INK,
                            );
                            text.text(
                                center + vec2(0., 9.),
                                egui::Align2::LEFT_CENTER,
                                &host,
                                egui::FontId::proportional(12.),
                                DIM,
                            );
                            status_badge(painter, if has_work {rect.translate(vec2(0.,-8.))} else {rect}, &row.state);
                            let hint = match row.state.as_str() {
                                "watching" => "Waiting for a second tmux sample",
                                "active" => "Recent tmux activity. Agent progress is unconfirmed.",
                                "quiet" => "No recent tmux activity. A job may still be running.",
                                _ if status_pane.is_some_and(|p| p.event.ends_with("-auto")) => "Estimated from the visible tmux pane",
                                _ => "Reported by a pane event",
                            };
                            let label = format!("{title} / {host} · {}\n{hint}", row.state);
                            button.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::WidgetType::Button,
                                    ui.is_enabled(),
                                    &label,
                                )
                            });
                            let shortcut = if index < 9 {format!("{OPEN_MOD}+{} or ", index+1)} else {String::new()};
                            let button = button.on_hover_text(format!("{label}\nClick to preview · {shortcut}{OPEN_MOD}+click to open terminal"));
                            if button.clicked() && ui.input(|i| i.modifiers.command) {
                                open = Some(key);
                            } else if button.clicked() {
                                self.home(None);
                                self.preview_key = Some(key);
                                self.watch(key.host, pane.clone());
                                expand = true;
                            }
                        }
                    });
            });
        if expand {
            self.resize(ctx);
        } else if let Some(key) = open {
            if let Some(pane) = rows
                .iter()
                .find(|row| row.key == key)
                .and_then(|row| row.panes.first())
                .filter(|pane| self.can_preview(key.host, pane))
            {
                self.open_compact(key, pane, ctx);
            }
        }
    }

    pub(crate) fn open_compact(&mut self, key: sessions::Key, pane: &Pane, ctx: &egui::Context) {
        if self.ensure_terminal(key.host, pane, ctx).is_some() {
            self.workspace.remember(key);
            let desktop = self.mini.as_mut().unwrap();
            desktop.terminal = Some(key);
            desktop.displayed.clear();
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            ctx.request_repaint();
        } else {
            self.home(None);
            self.text = "Cannot start terminal.".into();
            self.resize(ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_shortcuts_do_not_reach_terminal_or_repeat() {
        use egui::{Key, Modifiers as M};
        let ctx = egui::Context::default();
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let chord = M::CTRL | M::COMMAND | M::SHIFT;
        let press = |app: &mut App, key, modifiers, hold: bool, consumed| {
            let event = egui::Event::Key {
                key,
                physical_key: None,
                modifiers,
                repeat: false,
                pressed: true,
            };
            let raw = egui::RawInput {
                events: vec![event],
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                app.window_shortcuts(ctx);
                assert_eq!(ctx.input(|i| i.events.is_empty()), consumed);
            });
            if hold {
                return;
            }
            let _ = ctx.run(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        modifiers,
                        repeat: false,
                        pressed: false,
                    }],
                    ..Default::default()
                },
                |_| {},
            );
        };
        press(&mut app, Key::P, M::CTRL | M::COMMAND, false, false);
        assert!(!app.prefs.pinned);
        press(&mut app, Key::M, chord, true, true);
        assert!(app.mini.is_some());
        assert_eq!(app.mini_background(BG), BG);
        press(&mut app, Key::P, chord, false, true);
        assert!(app.prefs.pinned);
        assert_eq!(app.mini_background(BG).a(), 217);
        app.prefs.mini_opacity = 100;
        assert_eq!(app.mini_background(CARD), CARD);
        app.prefs.mini_opacity = 80;
        press(&mut app, Key::M, chord, false, true);
        assert!(app.mini.is_some());
        press(&mut app, Key::M, chord, false, true);
        assert!(app.mini.is_none());
        assert_eq!(app.mini_background(BG), BG);
        press(&mut app, Key::P, chord, false, true);
        assert!(!app.prefs.pinned);
        app.prefs.shortcuts = ['V', 'Z', 'N'];
        press(&mut app, Key::M, chord, false, false);
        press(&mut app, Key::V, chord, false, true);
        assert!(app.mini.is_some());
        press(&mut app, Key::Z, chord, false, true);
        assert!(app.prefs.pinned);
    }

    #[test]
    fn mini_numbers_use_displayed_identity_and_require_focus_and_modifier() {
        use egui::{Key, Modifiers as M};
        let a = sessions::Key {
            host: 0,
            pid: 1,
            started: 2,
            session: 3,
        };
        let b = sessions::Key { host: 1, ..a };
        let displayed = [b, a];
        let mut input = egui::InputState::default();
        let press = |key, modifiers, repeat| egui::Event::Key {
            key,
            modifiers,
            repeat,
            physical_key: None,
            pressed: true,
        };
        let chord = M::CTRL | M::COMMAND;
        input.focused = true;
        for (key, modifiers, repeat, expected) in [
            (Key::Num1, chord, false, Some(b)),
            (Key::Num2, chord, false, Some(a)),
            (Key::Num3, chord, false, None),
            (Key::Num1, M::NONE, false, None),
            (Key::Num1, chord, true, None),
            (Key::Num1, chord | M::SHIFT, false, None),
        ] {
            input.events = vec![press(key, modifiers, repeat)];
            assert_eq!(terminal_shortcut(&input, &displayed), expected);
        }
        input.focused = false;
        input.events = vec![press(Key::Num1, chord, false)];
        assert_eq!(terminal_shortcut(&input, &displayed), None);
    }

    #[test]
    fn pinned_terminal_reuses_client_and_returns_to_list_or_expands() {
        use egui::{Key, Modifiers as M};
        let ctx = egui::Context::default();
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        app.prefs.pinned = true;
        let pane = Pane {
            server: 1,
            started: 2,
            session: 3,
            window: 0,
            pane: 0,
            activity: 0,
            attached: false,
            title: "fixture".into(),
            command: "cat".into(),
            work: Default::default(),
            event: String::new(),
        };
        let key = sessions::Key::of(0, &pane);
        let mut server = Server::new(Host {
            alias: ":local".into(),
            port: None,
            socket: Some("fixture".into()),
            tmux_path: None,
        });
        server.receive(vec![pane], true);
        app.servers.push(server);
        app.tabs.insert(key, Tab::test_client(ctx.clone()));
        app.workspace.remember(key);
        let _ = ctx.run(Default::default(), |ctx| app.resize(ctx));
        let frame = |app: &mut App, key: Option<(Key, M)>| {
            let events = key
                .into_iter()
                .flat_map(|(key, modifiers)| {
                    [true, false].map(|pressed| egui::Event::Key {
                        key,
                        modifiers,
                        pressed,
                        physical_key: None,
                        repeat: false,
                    })
                })
                .collect();
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| app.render(ctx),
            );
        };
        let ctrl = M::CTRL | M::COMMAND;
        frame(&mut app, None);
        frame(&mut app, Some((Key::Num1, ctrl)));
        frame(&mut app, None);
        let mini = app.mini.as_ref().unwrap();
        assert_eq!(mini.terminal, Some(key));
        assert_eq!(mini.requested, Some(vec2(640., 396.)));
        assert_eq!(app.mini_background(BG).a(), 217);
        assert!(app.workspace.primary.is_none());
        frame(&mut app, Some((Key::B, ctrl | M::SHIFT)));
        assert!(app.mini.as_ref().unwrap().terminal.is_none());
        assert!(app.tabs.get_mut(&key).unwrap().live());
        frame(&mut app, Some((Key::Num1, ctrl)));
        frame(&mut app, Some((Key::M, ctrl | M::SHIFT)));
        assert!(app.mini.is_none());
        assert!(app.prefs.pinned);
        assert_eq!(app.workspace.focus, Some(key));
        assert_eq!(app.workspace.order, vec![key]);
        frame(&mut app, Some((Key::M, ctrl | M::SHIFT)));
        frame(&mut app, None);
        frame(&mut app, Some((Key::Num1, ctrl)));
        assert_eq!(app.mini.as_ref().unwrap().terminal, Some(key));
        frame(&mut app, Some((Key::W, ctrl | M::SHIFT)));
        assert!(app.mini.as_ref().unwrap().terminal.is_none());
        assert!(!app.tabs.contains_key(&key));
        assert_eq!(app.servers[0].panes.len(), 1);
    }

    #[test]
    fn mini_displays_unmuted_alerts_first_and_keeps_pins_within_groups() {
        let ctx = egui::Context::default();
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let mut server = Server::new(Host {
            alias: ":local".into(),
            port: None,
            socket: None,
            tmux_path: None,
        });
        let events = [
            "idle:claude-auto",
            "working:nax-auto",
            "waiting:codex-auto",
            "error:nax-auto",
            "error:claude-auto",
            "",
        ];
        server.receive(
            events
                .iter()
                .enumerate()
                .map(|(i, event)| Pane {
                    server: 1,
                    started: 1,
                    session: i as u64,
                    window: i as u64,
                    pane: i as u64,
                    activity: 0,
                    attached: false,
                    title: format!("session-{i}"),
                    command: "shell".into(),
                    work: Default::default(),
                    event: event.to_string(),
                })
                .collect(),
            true,
        );
        server.favorites.extend([1, 4]);
        server.muted.insert(3);
        app.servers.push(server);
        let _ = ctx.run(Default::default(), |ctx| app.resize(ctx));
        let frame = |app: &mut App| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(380., HEADER + ROW * 6.),
                )),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.mini_view(ctx));
            app.mini
                .as_ref()
                .unwrap()
                .displayed
                .iter()
                .map(|k| k.session)
                .collect::<Vec<_>>()
        };
        assert_eq!(frame(&mut app), [4, 2, 1, 0, 3, 5]);
        app.servers[0].panes[2].event = "idle:codex-auto".into();
        assert_eq!(frame(&mut app), [4, 1, 0, 2, 3, 5]);
        app.servers[0].panes[2].event = "background:codex-auto".into();
        app.servers[0].panes[2].work.shells = 2;
        assert_eq!(frame(&mut app), [4, 1, 0, 2, 3, 5]);
        assert_eq!(
            app.mini.as_ref().unwrap().requested.unwrap().y,
            HEADER + ROW * 6. + 20.
        );
    }

    #[test]
    fn mini_bounds() {
        use egui::vec2;
        assert_eq!(bounds(0, vec2(1280., 800.)), vec2(380., 100.));
        assert_eq!(bounds(6, vec2(1280., 800.)), vec2(380., 320.));
        assert_eq!(bounds(100, vec2(320., 240.)), vec2(320., 240.));
        assert_eq!(bounds(100, vec2(1280., 800.)), vec2(380., 408.));
    }

    #[test]
    fn mini_exit_restores_dashboard_and_reentry_uses_dragged_position_once() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let ctx = egui::Context::default();
        let full = vec2(1100., 720.);
        let small = bounds(0, full);
        let left = egui::pos2(0., 20.);
        let right = egui::pos2(1530., 20.);
        let input = |pos, size| {
            let mut raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            let v = raw.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
            v.monitor_size = Some(vec2(1920., 1080.));
            v.outer_rect = Some(Rect::from_min_size(pos, size));
            v.inner_rect = v.outer_rect;
            raw
        };
        let _ = ctx.run(input(left, full), |ctx| app.resize(ctx));
        let saved = app.snapshot();
        assert_eq!(saved.expanded_on_launch, Some(([1100., 720.], false)));
        let mut reopened = App::empty(saved, vec![], String::new());
        let out = ctx.run(input(right, small), |ctx| reopened.restore_dashboard(ctx));
        assert!(out.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .any(|c| matches!(c,Win::InnerSize(size) if *size == full)));
        let _ = ctx.run(input(right, small), |ctx| app.resize(ctx));
        assert!(app.snapshot().expanded_on_launch.is_none());
        let out = ctx.run(input(left, full), |ctx| {
            app.resize(ctx);
            app.mini_view(ctx);
        });
        assert!(out.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .any(|c| matches!(c,Win::OuterPosition(pos) if *pos == right)));
        let out = ctx.run(input(left, small), |ctx| app.mini_view(ctx));
        assert!(!out.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .any(|c| matches!(c, Win::OuterPosition(_))));
    }

    #[test]
    fn dashboard_fits_a_smaller_display_once_without_moving_or_focusing() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        let ctx = egui::Context::default();
        let large = vec2(1920., 1080.);
        let small = vec2(800., 600.);
        let mut frame = |monitor, minimized| {
            let rect = Rect::from_min_size(egui::Pos2::ZERO, vec2(1100., 750.));
            let mut input = egui::RawInput {
                focused: false,
                screen_rect: Some(rect),
                ..Default::default()
            };
            let v = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
            v.monitor_size = Some(monitor);
            v.minimized = Some(minimized);
            v.inner_rect = Some(rect);
            v.outer_rect = Some(rect.expand2(vec2(4., 16.)));
            let out = ctx.run(input, |ctx| app.render(ctx));
            let cmds = &out.viewport_output[&egui::ViewportId::ROOT].commands;
            assert!(!cmds
                .iter()
                .any(|cmd| matches!(cmd, Win::OuterPosition(_) | Win::Focus | Win::Minimized(_))));
            cmds.iter().find_map(|cmd| match cmd {
                Win::InnerSize(size) => Some(*size),
                _ => None,
            })
        };
        assert_eq!(frame(large, false), None);
        assert_eq!(frame(small, true), None);
        assert_eq!(frame(small, false), Some(vec2(792., 568.)));
        assert_eq!(frame(small, false), None);
        assert_eq!(frame(large, false), None);
    }

    #[test]
    fn display_transitions_keep_native_placement() {
        let original = vec2(1280., 840.);
        let first = vec2(1920., 1080.);
        let second = vec2(800., 600.);
        let input = |limit, position, size| {
            let mut raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            let v = raw.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
            v.monitor_size = Some(limit);
            v.outer_rect = Some(Rect::from_min_size(position, size));
            v.inner_rect = v.outer_rect;
            raw
        };
        let check = |output: egui::FullOutput, expected: Option<Vec2>| {
            let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
            assert!(!commands.iter().any(|c| matches!(c, Win::OuterPosition(_))));
            if let Some(size) = expected {
                assert!(commands
                    .iter()
                    .any(|c| matches!(c, Win::InnerSize(s) if *s == size)));
            }
        };
        // Compositor rehomes Mini after equal-size removal, or moves it
        // onto a smaller display on either side of the primary.
        for (from, to, limit) in [
            (egui::pos2(2100., 25.), egui::pos2(65., 25.), first),
            (egui::pos2(65., 25.), egui::pos2(2000., 25.), second),
            (egui::pos2(65., 25.), egui::pos2(-750., 25.), second),
        ] {
            let mut app = App::empty(Preferences::default(), vec![], String::new());
            let ctx = egui::Context::default();
            let mini = bounds(0, first);
            let _ = ctx.run(input(first, from, original), |ctx| app.resize(ctx));
            check(
                ctx.run(input(first, from, original), |ctx| app.render(ctx)),
                Some(mini),
            );
            check(ctx.run(input(limit, to, mini), |ctx| app.render(ctx)), None);
            check(
                ctx.run(input(limit, to, mini), |ctx| app.resize(ctx)),
                Some(original.min(limit)),
            );
        }
    }

    #[test]
    fn expand_keeps_surviving_split_identity() {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        for socket in ["one", "two"] {
            app.servers.push(Server::new(Host {
                alias: ":local".into(),
                port: None,
                socket: Some(socket.into()),
                tmux_path: None,
            }));
        }
        let a = sessions::Key {
            host: 0,
            pid: 1,
            started: 2,
            session: 3,
        };
        let b = sessions::Key { host: 1, ..a };
        app.workspace.open(a);
        app.workspace.split(b);
        app.host_drawer = true;
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            app.resize(ctx);
            assert!(!app.host_drawer);
            app.resize(ctx);
            assert_eq!(app.workspace.primary, Some(a));
            assert_eq!(app.workspace.secondary, Some(b));
            assert_eq!(app.workspace.focus, Some(b));
            app.resize(ctx);
            app.disconnect(0);
            app.resize(ctx);
            assert_eq!(app.workspace.primary, Some(b));
            assert_eq!(app.workspace.secondary, None);
            assert_eq!(app.workspace.focus, Some(b));
            assert_eq!(app.workspace.order, vec![b]);
        });
    }
}
