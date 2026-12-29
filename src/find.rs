// A one-shot snapshot keeps match positions stable while the PTY is active.
use eframe::egui::{self, Color32, Key, Modifiers};
use tokio::sync::oneshot;

pub(crate) struct Find {
    lines: Vec<String>,
    pending: Option<oneshot::Receiver<Vec<String>>>,
    query: String,
    hits: Vec<(usize, usize)>,
    current: usize,
    focus: bool,
    reveal: bool,
    screen_only: bool,
}

impl Find {
    pub fn new(
        lines: Vec<String>,
        pending: Option<oneshot::Receiver<Vec<String>>>,
        screen_only: bool,
    ) -> Self {
        Self {
            lines,
            pending,
            query: String::new(),
            hits: Vec::new(),
            current: 0,
            focus: true,
            reveal: false,
            screen_only,
        }
    }

    #[cfg(test)]
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    fn index(&mut self) {
        self.hits.clear();
        if !self.query.is_empty() {
            for (row, line) in self.lines.iter().enumerate() {
                self.hits
                    .extend(line.match_indices(&self.query).map(|(byte, _)| (row, byte)));
            }
        }
        self.current = self.hits.len().saturating_sub(1);
        self.reveal = true;
    }

    fn step(&mut self, backwards: bool) {
        let n = self.hits.len();
        if n > 0 {
            self.current = (self.current + if backwards { n - 1 } else { 1 }) % n;
            self.reveal = true;
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) -> bool {
        if let Some(rx) = &mut self.pending {
            match rx.try_recv() {
                Err(oneshot::error::TryRecvError::Empty) => (),
                reply => {
                    self.pending = None;
                    if let Ok(lines) = reply {
                        if !lines.is_empty() {
                            self.lines = lines;
                            self.screen_only = false;
                            self.index();
                        }
                    }
                }
            }
        }
        let mut close = false;
        ui.horizontal_wrapped(|ui| {
            let previous = ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Enter));
            let next = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            let field = crate::theme::text_input(
                ui,
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Find exact text")
                    .desired_width((ui.available_width() - 210.).max(90.)),
            );
            if self.focus {
                field.request_focus();
                self.focus = false;
            }
            if field.changed() {
                self.index();
            }
            let count = self.hits.len();
            ui.label(format!(
                "{}/{}",
                if count == 0 { 0 } else { self.current + 1 },
                count
            ));
            let prev = ui
                .add_enabled(count > 0, egui::Button::new("↑"))
                .on_hover_text("Previous · Shift+Enter")
                .clicked();
            let forward = ui
                .add_enabled(count > 0, egui::Button::new("↓"))
                .on_hover_text("Next · Enter")
                .clicked();
            if previous || next || prev || forward {
                self.step(previous || prev);
                field.request_focus();
            }
            close = ui.button("Close").clicked();
        });
        if self.pending.is_some() {
            ui.weak("Loading tmux history…");
        } else if self.screen_only {
            ui.weak("History unavailable · Searching the visible screen");
        } else {
            ui.weak("History snapshot · Enter for next · Shift+Enter for previous");
        }
        let line_height = ui.text_style_height(&egui::TextStyle::Monospace);
        let selected = self.hits.get(self.current).copied();
        let reveal = std::mem::take(&mut self.reveal);
        let height = (ui.ctx().screen_rect().height() * 0.48).max(56.);
        let mut scroll = egui::ScrollArea::both()
            .max_height(height)
            .auto_shrink([false, false]);
        if reveal {
            if let Some((row, _)) = selected {
                let stride = line_height + ui.spacing().item_spacing.y;
                scroll = scroll.vertical_scroll_offset((row as f32 * stride - height / 2.).max(0.));
            }
        }
        scroll.show_rows(ui, line_height, self.lines.len(), |ui, range| {
            for row in range {
                let line = &self.lines[row];
                let mut job = egui::text::LayoutJob::default();
                let base = egui::TextFormat {
                    font_id: egui::TextStyle::Monospace.resolve(ui.style()),
                    color: crate::theme::INK,
                    ..Default::default()
                };
                let mut pos = 0;
                let mut focus = None;
                let first = self.hits.partition_point(|&(r, _)| r < row);
                for &(r, start) in &self.hits[first..] {
                    if r != row {
                        break;
                    }
                    let end = start + self.query.len();
                    job.append(&line[pos..start], 0., base.clone());
                    let active = selected == Some((row, start));
                    if active {
                        focus = Some(start);
                    }
                    job.append(
                        &line[start..end],
                        0.,
                        egui::TextFormat {
                            background: if active {
                                crate::theme::GOLD
                            } else {
                                crate::theme::MINT
                            },
                            color: Color32::BLACK,
                            ..base.clone()
                        },
                    );
                    pos = end;
                }
                job.append(&line[pos..], 0., base);
                let label = ui.add(egui::Label::new(job).extend().selectable(true));
                if reveal {
                    if let Some(start) = focus {
                        let font = egui::TextStyle::Monospace.resolve(ui.style());
                        let x = ui.fonts(|f| {
                            f.layout_no_wrap(line[..start].into(), font, Color32::WHITE)
                                .size()
                                .x
                        });
                        ui.scroll_to_rect(
                            egui::Rect::from_min_size(
                                label.rect.min + egui::vec2(x, 0.),
                                egui::vec2(10., line_height),
                            ),
                            Some(egui::Align::Center),
                        );
                    }
                }
            }
        });
        close
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loading_history_reindexes_and_enter_moves_between_distant_matches() {
        let (tx, rx) = oneshot::channel();
        let mut find = Find::new(vec!["visible".into()], Some(rx), true);
        find.query = "needle".into();
        let mut lines = vec!["plain".to_owned(); 1000];
        lines[1] = "needle".into();
        lines[998] = "界 needle".into();
        tx.send(lines).unwrap();
        let ctx = egui::Context::default();
        let frame = |find: &mut Find, mods: Option<Modifiers>| {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(640., 396.),
                )),
                events: mods
                    .into_iter()
                    .map(|modifiers| egui::Event::Key {
                        key: Key::Enter,
                        physical_key: None,
                        modifiers,
                        pressed: true,
                        repeat: false,
                    })
                    .collect(),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| find.show(ui));
            });
        };
        frame(&mut find, None);
        assert_eq!(find.current, 1);
        assert_eq!(find.hits, [(1, 0), (998, 4)]);
        assert!(!find.screen_only);
        frame(&mut find, Some(Modifiers::NONE));
        assert_eq!(find.current, 0);
        frame(&mut find, Some(Modifiers::SHIFT));
        assert_eq!(find.current, 1);
    }

    #[test]
    fn literal_unicode_matches_wrap_in_both_directions() {
        let mut f = Find::new(vec!["界[ok] [ok]".into(), "[ok]".into()], None, false);
        f.query = "[ok]".into();
        f.index();
        assert_eq!(f.hits, [(0, 3), (0, 8), (1, 0)]);
        assert_eq!(f.current, 2);
        f.step(false);
        assert_eq!(f.current, 0);
        f.step(true);
        assert_eq!(f.current, 2);
        f.query.clear();
        f.index();
        f.step(true);
        assert!(f.hits.is_empty());
    }
}
