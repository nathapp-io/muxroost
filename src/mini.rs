use super::*;
use egui::{vec2, Frame, Rect, Vec2};
use theme::{BG, CARD, DIM, EDGE, GOLD, MINT};

pub(crate) const MINI_KEYS: &str = if cfg!(target_os = "macos") {
    "Cmd+Shift+M"
} else {
    "Ctrl+Shift+M"
};
pub(crate) const PIN_KEYS: &str = if cfg!(target_os = "macos") {
    "Cmd+Shift+P"
} else {
    "Ctrl+Shift+P"
};

pub(crate) const OPEN_MOD: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};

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
    terminal: Option<sessions::Key>,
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

// egui supplies monitor dimensions but no work-area origin or display ID.
// Resize in place so a compositor move (even between equal-size displays)
// survives polling and expansion. Never replay old global coordinates.
impl App {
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
            if let Some(key) = desktop.terminal.filter(|key| self.tabs.contains_key(key)) {
                if self.workspace.primary == Some(key) || self.workspace.secondary == Some(key) {
                    self.workspace.focus = Some(key);
                } else {
                    self.workspace.open(key);
                }
                self.settings = false;
                self.watch = None;
            }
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

    fn toggle_pin(&mut self, ctx: &egui::Context) {
        self.prefs.pinned = !self.prefs.pinned;
        ctx.send_viewport_cmd(Win::WindowLevel(if self.prefs.pinned {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        }));
    }

    pub(crate) fn window_shortcuts(&mut self, ctx: &egui::Context) {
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
                    egui::Key::M => mini |= !repeat,
                    egui::Key::P => pin |= !repeat,
                    egui::Key::B if in_terminal => back |= !repeat,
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
            .on_hover_text(PIN_KEYS)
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

    fn back_to_list(&mut self, ctx: &egui::Context) {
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
                        .on_hover_text(format!("Sessions · {OPEN_MOD}+Shift+B"))
                        .clicked();
                    expand = ui.button("Expand").on_hover_text(MINI_KEYS).clicked();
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
        rows.sort_by_key(|row| !row.pinned);
        let needs = rows.iter().filter(|row| row.needs).count();
        let active = rows
            .iter()
            .filter(|row| matches!(row.state.as_str(), "working" | "active"))
            .count();
        self.mini_size(ctx, bounds(rows.len(), available(ctx)));
        let desktop = self.mini.as_mut().unwrap();
        // Resolve digits against the last painted order. A poll can reorder
        // rows before we handle input, or remove the intended session entirely.
        let mut open = ctx.input(|i| terminal_shortcut(i, &desktop.displayed));
        desktop.displayed = rows.iter().take(9).map(|row| row.key).collect();
        let mut expand = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        egui::TopBottomPanel::top("mini-header")
            .exact_height(HEADER)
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
                        .on_hover_text(MINI_KEYS)
                        .clicked();
                    self.pin_window(ui);
                    if theme::icon_button(ui, theme::Icon::Minimize, "Minimize").clicked() {
                        ctx.send_viewport_cmd(Win::Minimized(true));
                    }
                    ui.add(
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
                        .truncate(),
                    );
                });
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
                            let color = dashboard::tone(&row.state);
                            let dot = rect.left_center() + vec2(13., 0.);
                            if matches!(row.state.as_str(), "active" | "working") {
                                painter.circle_filled(dot, 8., color.gamma_multiply(0.16));
                            }
                            painter.circle_filled(dot, 4., color);
                            if index < 9 {
                                painter.text(rect.left_center() + vec2(32.,0.),egui::Align2::CENTER_CENTER,(index+1).to_string(),egui::FontId::monospace(12.), DIM);
                            }
                            let center = rect.left_center() + vec2(47., 0.);
                            let text = painter.with_clip_rect(Rect::from_min_max(
                                rect.min,
                                rect.right_bottom() - vec2(92., 0.),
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
                            painter.text(
                                rect.right_center() - vec2(16., 0.),
                                egui::Align2::RIGHT_CENTER,
                                &row.state,
                                egui::FontId::proportional(13.),
                                dashboard::tone(&row.state),
                            );
                            let hint = match row.state.as_str() {
                                "watching" => "Waiting for a second tmux sample",
                                "active" => "Recent tmux activity. Agent progress is unconfirmed.",
                                "quiet" => "No recent tmux activity. A job may still be running.",
                                _ => "Reported by an agent hook",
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
