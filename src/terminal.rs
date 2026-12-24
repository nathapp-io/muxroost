mod scrollback;
use crate::remote::{Host, Pane};
use eframe::egui::{self, Event, Key};
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use std::{
    io::{Read, Write},
    sync::{mpsc, Arc, Mutex},
    thread,
};

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

fn encode_key(key: Key, modifiers: egui::Modifiers) -> Option<Vec<u8>> {
    // xterm CSI modifier parameter, also understood by tmux.
    let arrow = match key {
        Key::ArrowUp => Some('A'),
        Key::ArrowDown => Some('B'),
        Key::ArrowRight => Some('C'),
        Key::ArrowLeft => Some('D'),
        _ => None,
    };
    if let Some(direction) = arrow {
        let code = 1
            + u8::from(modifiers.shift)
            + 2 * u8::from(modifiers.alt)
            + 4 * u8::from(modifiers.ctrl);
        return Some(
            if code == 1 {
                format!("\x1b[{direction}")
            } else {
                format!("\x1b[1;{code}{direction}")
            }
            .into_bytes(),
        );
    }
    Some(if modifiers.ctrl && (Key::A..=Key::Z).contains(&key) {
        vec![key as u8 - Key::A as u8 + 1]
    } else {
        let seq = match key {
            Key::F1 => "\x1bOP",
            Key::F2 => "\x1bOQ",
            Key::F3 => "\x1bOR",
            Key::F4 => "\x1bOS",
            Key::F5 => "\x1b[15~",
            Key::F6 => "\x1b[17~",
            Key::F7 => "\x1b[18~",
            Key::F8 => "\x1b[19~",
            Key::F9 => "\x1b[20~",
            Key::F10 => "\x1b[21~",
            Key::F11 => "\x1b[23~",
            Key::F12 => "\x1b[24~",
            Key::Enter => "\r",
            Key::Tab if modifiers.shift => "\x1b[Z",
            Key::Tab => "\t",
            Key::Backspace => "\x7f",
            Key::Escape => "\x1b",
            Key::Home => "\x1b[H",
            Key::End => "\x1b[F",
            Key::Delete => "\x1b[3~",
            Key::PageUp if modifiers.shift => "\x1b[5;2~",
            Key::PageDown if modifiers.shift => "\x1b[6;2~",
            Key::PageUp => "\x1b[5~",
            Key::PageDown => "\x1b[6~",
            _ => return None,
        };
        seq.as_bytes().to_vec()
    })
}

fn program(h: &Host) -> &'static str {
    if h.local() {
        "/bin/sh"
    } else {
        "ssh"
    }
}

fn color(v: vt100::Color, default: egui::Color32) -> egui::Color32 {
    use egui::Color32 as C;
    match v {
        vt100::Color::Default => default,
        vt100::Color::Rgb(r, g, b) => C::from_rgb(r, g, b),
        vt100::Color::Idx(i) => {
            const PALETTE: [[u8; 3]; 16] = [
                [24, 32, 44],
                [239, 108, 119],
                [104, 211, 147],
                [235, 195, 116],
                [108, 159, 252],
                [204, 147, 244],
                [102, 207, 210],
                [207, 216, 229],
                [120, 137, 161],
                [255, 151, 157],
                [148, 235, 172],
                [255, 216, 142],
                [154, 195, 255],
                [228, 178, 255],
                [143, 238, 245],
                [250, 252, 255],
            ];
            if i < 16 {
                let [r, g, b] = PALETTE[i as usize];
                C::from_rgb(r, g, b)
            } else if i >= 232 {
                C::from_gray(8 + (i - 232) * 10)
            } else {
                let n = i - 16;
                let ch = |i: u8| if i == 0 { 0 } else { 55 + 40 * i };
                C::from_rgb(ch(n / 36), ch(n / 6 % 6), ch(n % 6))
            }
        }
    }
}

pub fn args(h: &Host, p: &Pane) -> Vec<String> {
    if h.local() {
        return vec!["-c".into(), h.attach(p)];
    }
    let mut args: Vec<_> = h.ssh_port_args().collect();
    args.extend([
        "-tt".into(),
        "-oRemoteCommand=none".into(),
        "-oStrictHostKeyChecking=yes".into(),
        "--".into(),
        h.alias.clone(),
        h.attach(p),
    ]);
    args
}

pub fn command(h: &Host, p: &Pane) -> String {
    if h.local() {
        return h.attach(p);
    }
    let mut parts = args(h, p);
    let attach = parts.pop().unwrap();
    format!(
        "ssh {} \"{}\"",
        parts.join(" "),
        attach.replace('"', "\\\"").replace('$', "\\$")
    )
}

pub fn external(h: &Host, p: &Pane, terminal: &str) -> std::io::Result<()> {
    let mut cmd = if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("osascript");
        c.args([
            "-e",
            "on run argv",
            "-e",
            "tell application \"Terminal\" to do script (item 1 of argv)",
            "-e",
            "end run",
            "--",
            &command(h, p),
        ]);
        c
    } else {
        let mut c = std::process::Command::new(terminal);
        c.args(["-e", program(h)]).args(args(h, p));
        c
    };
    let mut child = cmd.spawn()?;
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

type Point = (usize, usize);

#[derive(Clone, Copy, Default)]
struct Selection {
    anchor: Point,
    end: Point,
}

impl Selection {
    fn range(self, row: usize, width: usize) -> Option<std::ops::Range<usize>> {
        let (start, end) = (self.anchor.min(self.end), self.anchor.max(self.end));
        if row < start.0 || row > end.0 || start == end {
            return None;
        }
        let left = if row == start.0 {
            start.1.min(width)
        } else {
            0
        };
        let right = if row == end.0 {
            end.1.min(width)
        } else {
            width
        };
        Some(left..right)
    }

    fn text(self, lines: &[String]) -> String {
        lines
            .iter()
            .enumerate()
            .filter_map(|(row, line)| {
                let range = self.range(row, line.width())?;
                let mut col = 0;
                let mut keep = false;
                Some(
                    line.chars()
                        .filter(|c| {
                            let width = c.width().unwrap_or(0);
                            if width > 0 {
                                keep = range.contains(&col);
                            }
                            col += width;
                            keep
                        })
                        .collect::<String>(),
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub struct Tab {
    pub name: String,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    screen: Arc<Mutex<vt100::Parser>>,
    input: mpsc::SyncSender<Vec<u8>>,
    size: PtySize,
    pub closed: bool,
    paste: Option<String>,
    scroll: scrollback::Scrollback,
    selection: Selection,
    selected_text: String,
    copied_until: Option<std::time::Instant>,
}

impl Drop for Tab {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Tab {
    pub fn open(
        name: String,
        h: &Host,
        p: &Pane,
        ctx: egui::Context,
        runtime: tokio::runtime::Handle,
    ) -> Option<Self> {
        let mut cmd = CommandBuilder::new(program(h));
        cmd.args(args(h, p));
        let mut tab = Self::spawn(name, cmd, ctx)?;
        tab.scroll.connect(h, p, runtime);
        Some(tab)
    }

    #[cfg(test)]
    pub(crate) fn test_client(ctx: egui::Context) -> Self {
        Self::spawn("fixture".into(), CommandBuilder::new("/bin/cat"), ctx).unwrap()
    }

    fn spawn(name: String, mut cmd: CommandBuilder, ctx: egui::Context) -> Option<Self> {
        let size = PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = native_pty_system().openpty(size).ok()?;
        let mut reader = pair.master.try_clone_reader().ok()?;
        let mut writer = pair.master.take_writer().ok()?;
        cmd.env_remove("TMUX");
        cmd.env_remove("TMUX_PANE");
        cmd.env("TERM", "xterm-256color");
        let child = pair.slave.spawn_command(cmd).ok()?;
        drop(pair.slave);
        let screen = Arc::new(Mutex::new(vt100::Parser::new(24, 80, 1000)));
        let view = screen.clone();
        thread::spawn(move || {
            let mut buf = [0; 8192];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                view.lock().unwrap().process(&buf[..n]);
                ctx.request_repaint();
            }
            ctx.request_repaint();
        });
        let (input, rx) = mpsc::sync_channel::<Vec<u8>>(32);
        thread::spawn(move || {
            for bytes in rx {
                if writer.write_all(&bytes).is_err() {
                    break;
                }
            }
        });
        Some(Self {
            name,
            paste: None,
            master: pair.master,
            child,
            screen,
            input,
            size,
            closed: false,
            scroll: Default::default(),
            selection: Selection::default(),
            selected_text: String::new(),
            copied_until: None,
        })
    }
    pub(crate) fn live(&mut self) -> bool {
        if !self.closed && !matches!(self.child.try_wait(), Ok(None)) {
            self.closed = true;
        }
        !self.closed
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        active: bool,
        font_size: f32,
        background_opacity: f32,
    ) {
        if !self.live() {
            ui.label("Disconnected. Close this tab and attach again.");
        }
        let focused = active && ui.input(|i| i.focused);
        let mut copy_selection = false;
        let mut copy_screen = false;
        ui.horizontal_wrapped(|ui| {
            copy_selection = ui
                .add_enabled(
                    !self.selected_text.is_empty(),
                    egui::Button::new("Copy selection"),
                )
                .clicked();
            copy_screen = ui.button("Copy screen").clicked();
            let showing_history = self.scroll.toolbar(ui, self.size.rows as usize);
            if self
                .copied_until
                .is_some_and(|t| t > std::time::Instant::now())
            {
                ui.label("Copied");
            } else if !showing_history {
                let hint = if cfg!(target_os = "macos") {
                    "Drag to select · Cmd+C"
                } else {
                    "Drag to select · Ctrl+Shift+C"
                };
                ui.add(egui::Label::new(egui::RichText::new(hint).weak()).truncate())
                    .on_hover_text(hint);
            }
        });
        let mut reviewing = self.paste.is_some();
        if let Some(text) = &self.paste {
            let mut send = false;
            let mut cancel = false;
            ui.group(|ui| {
                ui.colored_label(
                    egui::Color32::YELLOW,
                    "Pasting multiple lines can run commands.",
                );
                egui::ScrollArea::vertical()
                    .max_height(100.)
                    .show(ui, |ui| {
                        ui.monospace(text);
                    });
                ui.horizontal(|ui| {
                    cancel = ui.button("Cancel").clicked();
                    send = ui
                        .add_enabled(!self.closed, egui::Button::new("Paste into terminal"))
                        .clicked();
                });
            });
            if send && focused {
                let mut bytes = text.as_bytes().to_vec();
                if self.screen.lock().unwrap().screen().bracketed_paste() {
                    bytes = [b"\x1b[200~".as_slice(), &bytes, b"\x1b[201~"].concat();
                }
                if self.input.try_send(bytes).is_err() {
                    self.closed = true;
                }
                self.paste = None;
            }
            if cancel || self.closed {
                self.paste = None;
            }
            reviewing = true;
        }
        let font = egui::FontId::monospace(font_size);
        let (cw, ch) = ui.fonts(|f| (f.glyph_width(&font, 'M'), f.row_height(&font)));
        let cols = (ui.available_width() / cw).clamp(10., 300.) as u16;
        let rows = (ui.available_height() / ch).clamp(3., 150.) as u16;
        let area = ui.available_rect_before_wrap();
        let response = ui
            .allocate_rect(area, egui::Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::Text);
        if (rows, cols) != (self.size.rows, self.size.cols) {
            self.size.rows = rows;
            self.size.cols = cols;
            let _ = self.master.resize(self.size);
            self.screen.lock().unwrap().set_size(rows, cols);
            self.selection = Selection::default();
        }
        if !reviewing {
            self.scroll_input(ui, &response, egui::vec2(cw, ch), focused);
        }
        let (lines, (r, c), hide_cursor, styles) =
            if let Some(history) = self.scroll.visible(rows as usize) {
                (history, (0, 0), true, vec![])
            } else {
                let parser = self.screen.lock().unwrap();
                let screen = parser.screen();
                let mut styles = vec![];
                for row in 0..rows {
                    for col in 0..cols {
                        if let Some(cell) = screen.cell(row, col) {
                            let mut fg = color(cell.fgcolor(), egui::Color32::LIGHT_GRAY);
                            let mut bg = color(cell.bgcolor(), egui::Color32::TRANSPARENT);
                            if cell.inverse() {
                                if bg == egui::Color32::TRANSPARENT {
                                    bg = egui::Color32::BLACK;
                                }
                                std::mem::swap(&mut fg, &mut bg);
                            }
                            styles.push((fg, bg));
                        }
                    }
                }
                (
                    screen.rows(0, cols).collect::<Vec<String>>(),
                    screen.cursor_position(),
                    screen.hide_cursor(),
                    styles,
                )
            };
        let point = |pos: egui::Pos2| {
            let delta = pos - area.min;
            let row = (delta.y / ch).floor().clamp(0., (rows - 1) as f32) as usize;
            let col = (delta.x / cw).round().clamp(0., cols as f32) as usize;
            (row, col)
        };
        if response.clicked() {
            self.selection = Selection::default();
        }
        if response.drag_started() {
            if let Some(pos) = ui.input(|i| i.pointer.press_origin()) {
                self.selection = Selection {
                    anchor: point(pos),
                    end: point(pos),
                };
            }
        }
        if response.dragged() || response.drag_stopped() {
            if let Some(pos) = response.interact_pointer_pos() {
                self.selection.end = point(pos);
            }
        }
        let selected = self.selection.text(&lines);
        // Never copy unrelated output if the shell scrolled after a drag.
        if !response.dragged() && !response.drag_stopped() && selected != self.selected_text {
            self.selection = Selection::default();
            self.selected_text.clear();
        } else {
            self.selected_text = selected;
        }
        let painter = ui.painter_at(area);
        for (i, line) in lines.iter().enumerate() {
            let origin = area.min + egui::vec2(0., i as f32 * ch);
            for col in 0..cols as usize {
                if let Some((_, bg)) = styles.get(i * cols as usize + col) {
                    if *bg != egui::Color32::TRANSPARENT {
                        painter.rect_filled(
                            egui::Rect::from_min_size(
                                origin + egui::vec2(col as f32 * cw, 0.),
                                egui::vec2(cw, ch),
                            ),
                            0.,
                            bg.gamma_multiply(background_opacity),
                        );
                    }
                }
            }
            if let Some(range) = self.selection.range(i, line.width()) {
                let pos = origin + egui::vec2(range.start as f32 * cw, 0.);
                let size = egui::vec2(range.len() as f32 * cw, ch);
                painter.rect_filled(
                    egui::Rect::from_min_size(pos, size),
                    0.,
                    egui::Color32::from_rgb(28, 86, 135),
                );
            }
            let mut col = 0;
            let mut start = 0;
            let mut fg = egui::Color32::LIGHT_GRAY;
            let mut run = String::new();
            for c in line.chars() {
                let next = styles
                    .get(i * cols as usize + col)
                    .map(|s| s.0)
                    .unwrap_or(fg);
                let width = c.width().unwrap_or(0);
                if !run.is_empty() && (next != fg || width != 1) {
                    painter.text(
                        origin + egui::vec2(start as f32 * cw, 0.),
                        egui::Align2::LEFT_TOP,
                        &run,
                        font.clone(),
                        fg,
                    );
                    run.clear();
                }
                if run.is_empty() {
                    start = col;
                    fg = next;
                }
                run.push(c);
                col += width;
                if width > 1 {
                    painter.text(
                        origin + egui::vec2(start as f32 * cw, 0.),
                        egui::Align2::LEFT_TOP,
                        &run,
                        font.clone(),
                        fg,
                    );
                    run.clear();
                }
            }
            if !run.is_empty() {
                painter.text(
                    origin + egui::vec2(start as f32 * cw, 0.),
                    egui::Align2::LEFT_TOP,
                    run,
                    font.clone(),
                    fg,
                );
            }
        }
        let shortcut = focused
            && ui.input(|i| {
                i.events.iter().any(|event| match event {
                    Event::Copy => true,
                    Event::Key {
                        key: Key::C,
                        pressed: true,
                        modifiers,
                        ..
                    } => modifiers.mac_cmd || (modifiers.ctrl && modifiers.shift),
                    _ => false,
                })
            });
        if focused
            && (copy_screen || ((copy_selection || shortcut) && !self.selected_text.is_empty()))
        {
            let text = if copy_screen {
                lines.join("\n").trim_end_matches('\n').to_owned()
            } else {
                self.selected_text.clone()
            };
            ui.ctx().copy_text(text);
            self.copied_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(2));
            ui.ctx().request_repaint();
        }
        if focused && !self.scroll.reading() && !hide_cursor {
            let pos = area.min + egui::vec2(c as f32 * cw, (r + 1) as f32 * ch - 2.);
            ui.painter().line_segment(
                [pos, pos + egui::vec2(cw, 0.)],
                (2., egui::Color32::LIGHT_GREEN),
            );
        }
        if self.closed || !focused || reviewing {
            return;
        }
        for e in ui.input(|i| i.events.clone()) {
            let bytes = match e {
                Event::Text(t) => t.into_bytes(),
                Event::Paste(t) => {
                    let text = t.replace("\r\n", "\n").replace('\r', "\n");
                    if text.len() > 65536
                        || text
                            .chars()
                            .any(|c| c.is_control() && c != '\n' && c != '\t')
                    {
                        continue;
                    }
                    if text.contains(['\n', '\t']) {
                        self.paste = Some(text);
                        break;
                    }
                    text.into_bytes()
                }
                Event::Copy
                    if !cfg!(target_os = "macos")
                        && self.selected_text.is_empty()
                        && ui.input(|i| i.modifiers.ctrl && !i.modifiers.shift) =>
                {
                    vec![3]
                }
                Event::Copy => continue,
                Event::Key {
                    key: Key::C,
                    modifiers,
                    ..
                } if modifiers.mac_cmd
                    || (modifiers.ctrl && (modifiers.shift || !self.selected_text.is_empty())) =>
                {
                    continue
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    let Some(bytes) = encode_key(key, modifiers) else {
                        continue;
                    };
                    bytes
                }
                _ => continue,
            };
            self.scroll.live();
            if self.input.try_send(bytes).is_err() {
                self.closed = true;
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguish_tab_and_backtab() {
        assert_eq!(
            encode_key(Key::Tab, egui::Modifiers::SHIFT).unwrap(),
            b"\x1b[Z"
        );
        assert_eq!(encode_key(Key::Tab, egui::Modifiers::NONE).unwrap(), b"\t");
    }

    #[test]
    fn arrows_preserve_modifiers() {
        use egui::Modifiers as M;
        for (key, suffix) in [
            (Key::ArrowLeft, "D"),
            (Key::ArrowRight, "C"),
            (Key::ArrowUp, "A"),
            (Key::ArrowDown, "B"),
        ] {
            assert_eq!(
                encode_key(key, M::NONE).unwrap(),
                format!("\x1b[{suffix}").as_bytes()
            );
            assert_eq!(
                encode_key(key, M::SHIFT).unwrap(),
                format!("\x1b[1;2{suffix}").as_bytes()
            );
            assert_eq!(
                encode_key(key, M::CTRL | M::SHIFT).unwrap(),
                format!("\x1b[1;6{suffix}").as_bytes()
            );
        }
    }

    #[test]
    fn copy_exact_selection_in_either_direction() {
        let lines = [
            "outside".into(),
            "aβc".into(),
            "".into(),
            "some text".into(),
        ];
        let a = (1, 1);
        let b = (3, 4);
        assert_eq!(Selection { anchor: a, end: b }.text(&lines), "βc\n\nsome");
        assert_eq!(Selection { anchor: b, end: a }.text(&lines), "βc\n\nsome");
        assert_eq!(
            Selection {
                anchor: a,
                end: (1, 2)
            }
            .text(&lines),
            "β"
        );
        assert_eq!(Selection::default().text(&lines), "");
    }
}
