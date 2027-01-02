use super::*;
use tokio::{runtime::Handle, sync::oneshot};
use vt100::{MouseProtocolEncoding as Encoding, MouseProtocolMode as Mode};

struct Source {
    host: Host,
    pane: Pane,
    runtime: Handle,
}

#[derive(Default)]
pub(super) struct Scrollback {
    source: Option<Source>,
    pending: Option<oneshot::Receiver<Vec<String>>>,
    history: Vec<String>,
    offset: usize,
    remainder: f32,
    message: Option<(&'static str, std::time::Instant)>,
}

fn wheel_bytes(encoding: Encoding, col: u16, row: u16, steps: isize) -> Vec<u8> {
    let button = if steps > 0 { 64 } else { 65 };
    let event = match encoding {
        Encoding::Sgr => format!("\x1b[<{button};{col};{row}M").into_bytes(),
        Encoding::Utf8 => {
            let coord = |n: u16| char::from_u32(32 + u32::from(n)).unwrap_or(' ');
            format!(
                "\x1b[M{}{}{}",
                char::from(button + 32),
                coord(col),
                coord(row)
            )
            .into_bytes()
        }
        Encoding::Default => vec![
            27,
            b'[',
            b'M',
            button + 32,
            32 + col.min(223) as u8,
            32 + row.min(223) as u8,
        ],
    };
    event.repeat(steps.unsigned_abs().min(12))
}

impl Scrollback {
    #[cfg(test)]
    pub(super) fn read(&mut self, history: Vec<String>, offset: usize) {
        self.history = history;
        self.offset = offset;
    }

    pub(super) fn connect(&mut self, host: &Host, pane: &Pane, runtime: Handle) {
        self.source = Some(Source {
            host: host.clone(),
            pane: pane.clone(),
            runtime,
        });
    }

    pub(super) fn connection(&self) -> Option<(&Host, &Pane, &Handle)> {
        self.source.as_ref().map(|s| (&s.host, &s.pane, &s.runtime))
    }

    pub(super) fn reading(&self) -> bool {
        self.offset > 0 || !self.history.is_empty()
    }

    pub(super) fn live(&mut self) {
        self.pending = None;
        self.history.clear();
        self.offset = 0;
        self.remainder = 0.;
    }

    pub(super) fn snapshot(&self) -> Option<Vec<String>> {
        (!self.history.is_empty()).then(|| self.history.clone())
    }

    pub(super) fn fetch(&self, ctx: &egui::Context) -> Option<oneshot::Receiver<Vec<String>>> {
        let source = self.source.as_ref()?;
        let (mut tx, rx) = oneshot::channel();
        let (host, pane, ctx) = (source.host.clone(), source.pane.clone(), ctx.clone());
        source.runtime.spawn(async move {
            tokio::select! {
                _ = tx.closed() => (),
                history = host.history(&pane) => {
                    let _ = tx.send(history.unwrap_or_default());
                    ctx.request_repaint();
                }
            }
        });
        Some(rx)
    }

    fn move_by(&mut self, steps: isize, ctx: &egui::Context) {
        // Avoid repeating a failed SSH request on every trackpad event.
        if self
            .message
            .is_some_and(|(_, until)| until > std::time::Instant::now())
        {
            return;
        }
        self.message = None;
        self.offset = self.offset.saturating_add_signed(steps).min(1000);
        if self.offset == 0 {
            self.live();
        } else if self.pending.is_none() && self.history.is_empty() {
            self.pending = self.fetch(ctx);
        }
        ctx.request_repaint();
    }

    fn poll(&mut self, rows: usize) {
        if let Some(rx) = &mut self.pending {
            self.history = match rx.try_recv() {
                Ok(lines) => lines,
                Err(oneshot::error::TryRecvError::Empty) => return,
                Err(oneshot::error::TryRecvError::Closed) => Vec::new(),
            };
            self.pending = None;
            if self.history.len() <= rows {
                let msg = if self.history.is_empty() {
                    "Live · History unavailable. Try Page Up."
                } else {
                    "Live · No older tmux lines. Try Page Up."
                };
                self.message = Some((
                    msg,
                    std::time::Instant::now() + std::time::Duration::from_secs(4),
                ));
                self.live();
            }
        }
        if !self.history.is_empty() {
            self.offset = self.offset.min(self.history.len().saturating_sub(rows));
            if self.history.len() <= rows {
                self.live();
            }
        }
    }

    fn wheel_steps(&mut self, delta: f32, height: f32) -> isize {
        self.remainder += delta / height;
        let steps = self.remainder.trunc();
        self.remainder -= steps;
        steps as isize
    }

    pub(super) fn visible(&self, rows: usize) -> Option<Vec<String>> {
        if self.history.is_empty() {
            return None;
        }
        let end = self.history.len().saturating_sub(self.offset);
        Some(self.history[end.saturating_sub(rows)..end].to_vec())
    }

    fn range_label(&self, rows: usize) -> String {
        if self.pending.is_some() {
            return "Loading tmux history…".into();
        }
        let total = self.history.len();
        let end = total.saturating_sub(self.offset);
        let start = end.saturating_sub(rows) + 1;
        let edge = if start == 1 {
            " · Top"
        } else if end == total {
            " · Bottom"
        } else {
            ""
        };
        format!("History · {start}–{end} of {total}{edge}")
    }

    pub(super) fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        rows: usize,
        title: &crate::theme::SessionTitle,
    ) -> bool {
        self.poll(rows);
        if self.reading() {
            let range = self.range_label(rows);
            if ui
                .button("Live")
                .on_hover_text("Return to live output · Esc")
                .clicked()
            {
                self.live();
                ui.ctx().request_repaint();
            }
            if ui.available_width() > 20. {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!("{} · {range}", title.fit(ui, "")))
                            .color(crate::theme::GOLD),
                    )
                    .truncate(),
                )
                .on_hover_text(format!("{} · {range}", title.full()));
            }
            return true;
        }
        if let Some((message, until)) = self.message {
            if let Some(remaining) = until.checked_duration_since(std::time::Instant::now()) {
                ui.ctx().request_repaint_after(remaining);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!("{} · {message}", title.fit(ui, "")))
                            .color(crate::theme::GOLD),
                    )
                    .truncate(),
                )
                .on_hover_text(format!("{} · {message}", title.full()));
                return true;
            }
        }
        false
    }
}

impl Tab {
    pub(super) fn scroll_input(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        cell: egui::Vec2,
        focused: bool,
    ) {
        let ctx = ui.ctx();
        let rows = self.size.rows as usize;
        let loading = self.scroll.pending.is_some();
        self.scroll.poll(rows);
        if loading && self.scroll.pending.is_none() {
            // The header was drawn before this frame consumed the reply.
            ctx.request_repaint();
        }
        // Wheel scrollback never takes ownership of terminal navigation keys.
        if focused
            && self.scroll.reading()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.scroll.live();
            self.selection = Selection::default();
            ctx.request_repaint();
            return;
        }
        if response.hovered() && ctx.output(|o| o.num_completed_passes == 0) {
            let (delta, pos) = ui.input(|i| (i.raw_scroll_delta.y, i.pointer.hover_pos()));
            let wheel = self.scroll.wheel_steps(delta, cell.y);
            if wheel != 0 {
                self.selection = Selection::default();
                let mouse = {
                    let parser = self.screen.lock().unwrap();
                    let screen = parser.screen();
                    (screen.mouse_protocol_mode() != Mode::None)
                        .then(|| screen.mouse_protocol_encoding())
                };
                if let (Some(encoding), Some(pos), false) = (mouse, pos, self.scroll.reading()) {
                    if focused && !self.stopped() {
                        let d = pos - response.rect.min;
                        let col = (1 + (d.x / cell.x) as u16).min(self.size.cols);
                        let row = (1 + (d.y / cell.y) as u16).min(self.size.rows);
                        self.send(wheel_bytes(encoding, col, row, wheel));
                    }
                } else {
                    self.scroll.move_by(wheel, ctx);
                    self.scroll.poll(rows);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_coordinates_direction_and_fractional_trackpad_motion() {
        assert_eq!(
            wheel_bytes(Encoding::Sgr, 5, 4, 2),
            b"\x1b[<64;5;4M\x1b[<64;5;4M"
        );
        assert_eq!(wheel_bytes(Encoding::Sgr, 300, 2, -1), b"\x1b[<65;300;2M");
        assert_eq!(
            wheel_bytes(Encoding::Default, 2, 3, -1),
            [27, 91, 77, 97, 34, 35]
        );
        let mut s = Scrollback::default();
        assert_eq!(s.wheel_steps(6., 16.), 0);
        assert_eq!(s.wheel_steps(10., 16.), 1);
        assert_eq!(s.wheel_steps(-32., 16.), -2);
    }

    #[test]
    fn focused_mouse_tracking_terminal_receives_wheel_instead_of_history() {
        let ctx = egui::Context::default();
        let mut tab = Tab::test_client(ctx.clone());
        tab.screen
            .lock()
            .unwrap()
            .process(b"\x1b[?1000h\x1b[?1006h");
        let (tx, rx) = mpsc::sync_channel(4);
        let _writer = std::mem::replace(&mut tab.input, tx);
        for delta in [0., 48., -48.] {
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800., 500.),
                )),
                events: vec![Event::PointerMoved(egui::pos2(120., 120.))],
                ..Default::default()
            };
            if delta != 0. {
                raw.events.push(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0., delta),
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| tab.show(ui, true, 14., 1.));
            });
        }
        assert!(rx.try_recv().unwrap().starts_with(b"\x1b[<64;"));
        assert!(rx.try_recv().unwrap().starts_with(b"\x1b[<65;"));
        assert_eq!(tab.scroll.offset, 0);
    }

    #[test]
    fn history_scroll_clamps_at_top_and_returns_live_at_bottom() {
        let ctx = egui::Context::default();
        let mut s = Scrollback {
            history: (0..10).map(|i| i.to_string()).collect(),
            ..Default::default()
        };
        s.move_by(100, &ctx);
        s.poll(3);
        assert_eq!(s.visible(3).unwrap(), ["0", "1", "2"]);
        s.move_by(-5, &ctx);
        assert_eq!(s.visible(3).unwrap(), ["5", "6", "7"]);
        s.move_by(-2, &ctx);
        assert!(s.visible(3).is_none());
        assert_eq!(s.offset, 0);
    }

    #[test]
    fn page_and_arrow_keys_reach_the_terminal_without_entering_history() {
        use egui::Modifiers as M;
        let ctx = egui::Context::default();
        let mut tab = Tab::test_client(ctx.clone());
        let (tx, rx) = mpsc::sync_channel(16);
        let _writer = std::mem::replace(&mut tab.input, tx);
        for size in [egui::vec2(640., 396.), egui::vec2(1180., 740.)] {
            let frame = |tab: &mut Tab, event: Option<(Key, M)>| {
                let raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    events: event
                        .into_iter()
                        .flat_map(|(key, modifiers)| {
                            [true, false].map(|pressed| Event::Key {
                                key,
                                modifiers,
                                physical_key: Some(key),
                                pressed,
                                repeat: false,
                            })
                        })
                        .collect(),
                    ..Default::default()
                };
                let _ = ctx.run(raw, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let active = crate::dashboard::terminal_focus(
                            ui,
                            ui.available_rect_before_wrap(),
                            false,
                        );
                        tab.show(ui, active, 14., 1.);
                    });
                });
            };
            frame(&mut tab, None);
            frame(&mut tab, None);
            for (key, mods, expected) in [
                (Key::PageUp, M::SHIFT, "\x1b[5;2~"),
                (Key::PageDown, M::SHIFT, "\x1b[6;2~"),
                (Key::PageUp, M::NONE, "\x1b[5~"),
                (Key::PageDown, M::NONE, "\x1b[6~"),
                (Key::ArrowUp, M::NONE, "\x1b[A"),
                (Key::ArrowDown, M::NONE, "\x1b[B"),
            ] {
                frame(&mut tab, Some((key, mods)));
                assert_eq!(rx.try_recv().unwrap(), expected.as_bytes());
                assert!(!tab.scroll.reading());
            }
            tab.scroll.history = (0..200).map(|i| i.to_string()).collect();
            tab.scroll.offset = 3;
            frame(&mut tab, Some((Key::ArrowUp, M::NONE)));
            assert_eq!(rx.try_recv().unwrap(), b"\x1b[A");
            assert!(!tab.scroll.reading());
        }
    }

    #[test]
    fn history_boundaries_are_visible() {
        let mut s = Scrollback {
            history: (1..=25).map(|n| n.to_string()).collect(),
            offset: 22,
            ..Default::default()
        };
        s.poll(24);
        assert_eq!(s.range_label(24), "History · 1–24 of 25 · Top");
        let (tx, rx) = oneshot::channel();
        tx.send(vec!["short".into()]).unwrap();
        s.pending = Some(rx);
        s.poll(24);
        assert!(!s.reading());
        assert!(s.message.unwrap().0.contains("No older tmux lines"));
    }

    #[test]
    fn escape_and_paste_cancel_pending_history_before_it_can_replace_live_output() {
        let ctx = egui::Context::default();
        let mut tab = Tab::test_client(ctx.clone());
        let (input, output) = mpsc::sync_channel(4);
        let _writer = std::mem::replace(&mut tab.input, input);
        for event in [
            Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
            Event::Paste("live".into()),
        ] {
            let (tx, rx) = oneshot::channel();
            tab.scroll.pending = Some(rx);
            tab.scroll.offset = 3;
            let raw = egui::RawInput {
                events: vec![event],
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| tab.show(ui, true, 14., 1.));
            });
            assert!(tx.is_closed());
            assert!(!tab.scroll.reading());
        }
        assert_eq!(output.try_recv().unwrap(), b"live");
        assert!(output.try_recv().is_err());
    }

    #[test]
    fn wheel_in_full_and_compact_terminals() {
        use egui::{Event, Modifiers as M};
        let ctx = egui::Context::default();
        let mut tab = Tab::test_client(ctx.clone());
        for size in [egui::vec2(640., 396.), egui::vec2(1180., 740.)] {
            let frame = |tab: &mut Tab, events| {
                let input = egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| tab.show(ui, true, 14., 1.));
                });
            };
            frame(&mut tab, vec![Event::PointerMoved(egui::pos2(180., 160.))]);
            let (tx, rx) = oneshot::channel();
            tab.scroll.pending = Some(rx);
            let wheel = |y| Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0., y),
                modifiers: M::NONE,
            };
            frame(&mut tab, vec![wheel(60.)]);
            assert!(tab.scroll.offset > 0);
            tx.send((0..200).map(|i| i.to_string()).collect()).unwrap();
            frame(&mut tab, vec![]);
            assert!(!tab.scroll.history.is_empty());
            frame(&mut tab, vec![wheel(-120.)]);
            assert_eq!(tab.scroll.offset, 0);
        }
    }
}
