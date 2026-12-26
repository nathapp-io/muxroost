mod links;
mod osc;
mod pty;
mod scrollback;
use crate::remote::{Host, Pane};
use eframe::egui::{self, Event, Key};
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use std::{
    io::{Read, Write},
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
};

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

fn encode_key(key: Key, modifiers: egui::Modifiers, application_cursor: bool) -> Option<Vec<u8>> {
    // xterm CSI modifier parameter, also understood by tmux.
    let cursor = match key {
        Key::ArrowUp => Some('A'),
        Key::ArrowDown => Some('B'),
        Key::ArrowRight => Some('C'),
        Key::ArrowLeft => Some('D'),
        Key::Home => Some('H'),
        Key::End => Some('F'),
        _ => None,
    };
    if let Some(direction) = cursor {
        let code = 1
            + u8::from(modifiers.shift)
            + 2 * u8::from(modifiers.alt)
            + 4 * u8::from(modifiers.ctrl);
        return Some(
            if code == 1 && application_cursor {
                format!("\x1bO{direction}")
            } else if code == 1 {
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
    attach_args(h, h.attach(p))
}

fn attach_args(h: &Host, command: String) -> Vec<String> {
    if h.local() {
        return vec!["-c".into(), command];
    }
    let mut args: Vec<_> = h.ssh_port_args().collect();
    args.extend([
        "-tt".into(),
        "-oRemoteCommand=none".into(),
        "-oStrictHostKeyChecking=yes".into(),
        "--".into(),
        h.alias.clone(),
        command,
    ]);
    args
}

pub fn command(h: &Host, p: &Pane) -> String {
    if h.local() {
        return h.attach(p);
    }
    let parts = args(h, p);
    format!(
        "ssh {}",
        shlex::try_join(parts.iter().map(String::as_str)).expect("validated SSH arguments")
    )
}

fn external_command(h: &Host, p: &Pane, terminal: &str, macos: bool) -> Command {
    let mut cmd = if macos {
        let mut c = Command::new("osascript");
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
        let mut c = Command::new(terminal);
        c.args(["-e", program(h)]).args(args(h, p));
        c
    };
    // A new terminal owns its lifetime and must not keep the launcher's pipes open.
    cmd.env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    cmd
}

pub(crate) const HANDOFF_ERROR: &str =
    "External terminal could not open the session. Use Copy attach in the preview to run the command yourself.";

pub fn external(
    h: &Host,
    p: &Pane,
    terminal: &str,
    errors: mpsc::Sender<()>,
) -> std::io::Result<()> {
    let cmd = external_command(h, p, terminal, cfg!(target_os = "macos"));
    launch(cmd, errors)
}

fn launch(mut cmd: Command, errors: mpsc::Sender<()>) -> std::io::Result<()> {
    let mut child = cmd.spawn()?;
    let started = std::time::Instant::now();
    thread::spawn(move || {
        // A terminal can exit nonzero long after a successful handoff.
        // osascript exits once Terminal accepts or rejects the request.
        let success = child.wait().is_ok_and(|status| status.success());
        if !success && (cfg!(target_os = "macos") || started.elapsed().as_secs() < 5) {
            let _ = errors.send(());
        }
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
                                keep = !range.is_empty()
                                    && col < range.end
                                    && col + width > range.start;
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

// Keep the guard outside the unwind boundary. A malformed terminal update
// must never leave a poisoned lock or a partially mutated screen for the UI.
fn update_screen(screen: &Mutex<osc::Parser>, update: impl FnOnce(&mut osc::Parser)) -> bool {
    let mut parser = screen.lock().unwrap();
    let (rows, cols) = parser.screen().size();
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| update(&mut parser))).is_err() {
        *parser = osc::Parser::new(rows, cols);
        return false;
    }
    true
}

pub struct Tab {
    pub name: String,
    control: pty::Handle,
    #[cfg(test)]
    worker: thread::JoinHandle<()>,
    screen: Arc<Mutex<osc::Parser>>,
    link: links::Action,
    input: mpsc::SyncSender<Vec<u8>>,
    size: PtySize,
    stopped: Arc<AtomicBool>,
    repaint_armed: Arc<AtomicBool>,
    paste: Option<String>,
    scroll: scrollback::Scrollback,
    selection: Selection,
    selected_text: String,
    copied_until: Option<std::time::Instant>,
}

impl Drop for Tab {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        pty::wake(&self.control);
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
        cmd.args(attach_args(h, h.embedded_attach(p)));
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
        let (input, rx) = mpsc::sync_channel::<Vec<u8>>(32);
        let (worker, control) = pty::Worker::new(pair.master, rx)?;
        cmd.env_remove("TMUX");
        cmd.env_remove("TMUX_PANE");
        cmd.env("TERM", "xterm-256color");
        let child = pair.slave.spawn_command(cmd).ok()?;
        drop(pair.slave);
        let screen = Arc::new(Mutex::new(osc::Parser::new(24, 80)));
        let view = screen.clone();
        let stopped = Arc::new(AtomicBool::new(false));
        let repaint_armed = Arc::new(AtomicBool::new(false));
        let reader_repaint = repaint_armed.clone();
        let reader_done = stopped.clone();
        let _worker =
            thread::spawn(move || worker.run(child, reader_done, reader_repaint, view, ctx));
        Some(Self {
            name,
            paste: None,
            link: Default::default(),
            control,
            #[cfg(test)]
            worker: _worker,
            screen,
            input,
            size,
            stopped,
            repaint_armed,
            scroll: Default::default(),
            selection: Selection::default(),
            selected_text: String::new(),
            copied_until: None,
        })
    }

    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    fn stop_input(&mut self) {
        self.stopped.store(true, Ordering::Release);
        pty::wake(&self.control);
        self.paste = None;
        self.scroll = Default::default();
    }

    pub(crate) fn live(&mut self) -> bool {
        if self.stopped() {
            self.stop_input();
            return false;
        }
        true
    }

    fn send(&mut self, bytes: Vec<u8>) -> bool {
        if self.stopped() || self.input.try_send(bytes).is_err() {
            self.stop_input();
            return false;
        }
        pty::wake(&self.control);
        true
    }

    fn paste_bytes(&self, text: &str) -> Vec<u8> {
        if self.screen.lock().unwrap().screen().bracketed_paste() {
            [b"\x1b[200~".as_slice(), text.as_bytes(), b"\x1b[201~"].concat()
        } else {
            text.as_bytes().to_vec()
        }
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
        self.link.toolbar(ui, &self.scroll);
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
                        .add_enabled(!self.stopped(), egui::Button::new("Paste into terminal"))
                        .clicked();
                });
            });
            if send && focused {
                self.send(self.paste_bytes(text));
                self.paste = None;
            } else if cancel || self.stopped() {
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
            let size = PtySize {
                rows,
                cols,
                ..self.size
            };
            if !self.stopped()
                && self
                    .control
                    .lock()
                    .unwrap()
                    .as_ref()
                    .is_none_or(|c| c.master.resize(size).is_err())
            {
                self.stop_input();
            }
            self.size = size;
            if !update_screen(&self.screen, |parser| parser.set_size(rows, cols)) {
                self.stop_input();
            }
            self.selection = Selection::default();
        }
        if !reviewing && !self.stopped() {
            self.scroll_input(ui, &response, egui::vec2(cw, ch), focused);
        }
        let hover = if !reviewing && response.hovered() && !response.dragged() {
            response.hover_pos()
        } else {
            None
        };
        let mut link_context = links::Context::default();

        let (lines, (r, c), hide_cursor, styles) = if let Some(history) =
            self.scroll.visible(rows as usize)
        {
            (history, (0, 0), true, vec![])
        } else {
            // Arm before reading the snapshot so later output cannot be missed.
            self.repaint_armed.store(
                ui.input(|i| i.viewport().minimized != Some(true)),
                Ordering::Release,
            );
            let parser = self.screen.lock().unwrap();
            if let Some(pos) = hover {
                let d = pos - area.min;
                link_context = links::Context::at(&parser, (d.y / ch) as u16, (d.x / cw) as u16);
            }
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
        if let Some(pos) = hover {
            self.link_input(ui, &response, egui::vec2(cw, ch), &lines, link_context, pos);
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
        if !self.stopped() && focused && !self.scroll.reading() && !hide_cursor {
            let pos = area.min + egui::vec2(c as f32 * cw, (r + 1) as f32 * ch - 2.);
            ui.painter().line_segment(
                [pos, pos + egui::vec2(cw, 0.)],
                (2., egui::Color32::LIGHT_GREEN),
            );
        }
        if self.stopped() || !focused || reviewing {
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
                    self.paste_bytes(&text)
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
                    let application_cursor =
                        self.screen.lock().unwrap().screen().application_cursor();
                    let Some(bytes) = encode_key(key, modifiers, application_cursor) else {
                        continue;
                    };
                    bytes
                }
                _ => continue,
            };
            self.scroll.live();
            if !self.send(bytes) {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapters_keep_the_same_guarded_destination_as_copy_attach() {
        let host = Host {
            alias: "dev@fixture".into(),
            port: std::num::NonZeroU16::new(2222),
            socket: Some("work".into()),
            tmux_path: None,
        };
        let pane = Pane {
            server: 21,
            started: 10,
            session: 7,
            window: 3,
            pane: 4,
            activity: 1,
            attached: false,
            title: "untrusted $(title)".into(),
            command: "bash".into(),
            work: Default::default(),
            event: String::new(),
        };
        let embedded = host.embedded_attach(&pane);
        assert!(embedded.contains("-T hyperlinks if-shell -F"));
        assert_eq!(embedded.matches("attach-session").count(), 2);
        assert!(!embedded.contains("display-message"));
        assert!(embedded.contains("21:10:$7"));
        assert!(!embedded.contains("untrusted"));
        let copied = command(&host, &pane);
        assert!(!copied.contains("hyperlinks"));
        assert!(!copied.contains("untrusted"));
        assert_eq!(shlex::split(&copied).unwrap()[1..], args(&host, &pane));
        let linux = external_command(&host, &pane, "xterm", false);
        assert_eq!(linux.get_program(), "xterm");
        let argv: Vec<_> = linux.get_args().map(|arg| arg.to_str().unwrap()).collect();
        assert_eq!(&argv[..2], ["-e", "ssh"]);
        assert_eq!(&argv[2..], args(&host, &pane));
        let mac = external_command(&host, &pane, "unused", true);
        assert_eq!(mac.get_program(), "osascript");
        let mut argv: Vec<_> = mac.get_args().collect();
        assert_eq!(argv.pop().unwrap(), copied.as_str());
        assert_eq!(argv.pop().unwrap(), "--");
    }

    #[test]
    fn launcher_reports_spawn_and_early_exit_failures() {
        let (tx, rx) = mpsc::channel();
        assert!(launch(Command::new("/missing/muxroost-terminal"), tx.clone()).is_err());
        let mut failed = Command::new("/bin/sh");
        failed.args(["-c", "exit 1"]);
        launch(failed, tx).unwrap();
        rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap();
    }

    fn wait_until(mut check: impl FnMut() -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        while !check() {
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for terminal"
            );
            thread::sleep(std::time::Duration::from_millis(25));
        }
    }

    #[test]
    #[ignore = "requires the private OpenSSH fixture from tests/ssh-probe.sh"]
    fn interrupted_ssh_discards_input_before_reattach() {
        let dir = std::env::var("MUXROOST_SSH_FIXTURE").unwrap();
        let ctx = egui::Context::default();
        let connect = || {
            let mut cmd = CommandBuilder::new("/usr/bin/ssh");
            cmd.args([
                "-F",
                &format!("{dir}/config"),
                "-T",
                "-oBatchMode=yes",
                "-oStrictHostKeyChecking=yes",
                "fixture",
                "muxroost-input",
            ]);
            let tab = Tab::spawn("fixture".into(), cmd, ctx.clone()).unwrap();
            wait_until(|| {
                tab.screen
                    .lock()
                    .unwrap()
                    .screen()
                    .contents()
                    .contains("ready")
            });
            tab
        };
        let mut tab = connect();
        assert!(tab.send(b"before\r".to_vec()));
        wait_until(|| {
            tab.screen
                .lock()
                .unwrap()
                .screen()
                .contents()
                .contains("received:before")
        });
        assert!(tab.send(b"partial".to_vec()));
        tab.paste = Some("review\n".into());
        assert!(tab.send(b"\rdisconnect-fixture\r".to_vec()));
        wait_until(|| !tab.live());
        assert!(tab.paste.is_none());
        assert!(!tab.send(b"stale\r".to_vec()));
        drop(tab);
        let mut next = connect();
        assert!(next.send(b"fresh\r".to_vec()));
        wait_until(|| {
            next.screen
                .lock()
                .unwrap()
                .screen()
                .contents()
                .contains("received:fresh")
        });
        let text = next.screen.lock().unwrap().screen().contents();
        for old in ["partial", "review", "stale"] {
            assert!(!text.contains(old));
        }
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[ignore = "requires the disposable X11 server from tests/terminal.sh"]
    async fn external_handoff() {
        assert_eq!(std::env::var("MUXROOST_TEST_XVFB").as_deref(), Ok("1"));
        assert!(std::env::var_os("TMUX_TMPDIR").is_some());
        let host = Host {
            alias: ":local".into(),
            port: None,
            socket: Some("p3".into()),
            tmux_path: None,
        };
        let pane = host.list().await.unwrap().remove(0);
        assert!(!pane.attached);
        let (tx, rx) = mpsc::channel();
        external(&host, &pane, "xterm", tx).unwrap();
        let clients = || {
            let out = Command::new("tmux")
                .args(["-L", "p3", "list-clients", "-F", "#{session_id}"])
                .output()
                .unwrap();
            assert!(out.status.success());
            String::from_utf8(out.stdout).unwrap().lines().count()
        };
        wait_until(|| clients() == 1);
        let tab = Tab::open(
            "fixture".into(),
            &host,
            &pane,
            egui::Context::default(),
            tokio::runtime::Handle::current(),
        )
        .unwrap();
        wait_until(|| clients() == 2);
        drop(tab);
        wait_until(|| clients() == 1);
        assert!(rx.try_recv().is_err());
        assert!(host.list().await.unwrap()[0].same(&pane));
    }

    fn frame(
        tab: &mut Tab,
        ctx: &egui::Context,
        focused: bool,
        events: Vec<Event>,
        size: egui::Vec2,
    ) {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            focused,
            events,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| tab.show(ui, true, 14., 1.));
        });
    }

    #[test]
    fn closing_a_blocked_writer_stops_the_worker() {
        let mut cmd = CommandBuilder::new("/bin/sh");
        cmd.args(["-c", "exec sleep 30"]);
        let mut tab = Tab::spawn("fixture".into(), cmd, egui::Context::default()).unwrap();
        for _ in 0..8 {
            assert!(tab.send(vec![b'x'; 65536]));
        }
        thread::sleep(std::time::Duration::from_millis(50));
        tab.stop_input();
        wait_until(|| tab.worker.is_finished());
        assert!(tab.control.lock().unwrap().is_none());
    }

    #[test]
    fn hidden_exited_clients_release_resources_without_ui_polling() {
        #[cfg(target_os = "linux")]
        let resources = || {
            (
                std::fs::read_dir("/proc/self/task").unwrap().count(),
                std::fs::read_dir("/proc/self/fd").unwrap().count(),
            )
        };
        #[cfg(target_os = "linux")]
        let before = resources();
        let tabs: Vec<_> = (0..8)
            .map(|_| {
                Tab::spawn(
                    "fixture".into(),
                    CommandBuilder::new("/usr/bin/true"),
                    egui::Context::default(),
                )
                .unwrap()
            })
            .collect();
        wait_until(|| tabs.iter().all(|tab| tab.worker.is_finished()));
        #[cfg(target_os = "linux")]
        eprintln!(
            "threads and descriptors before {before:?}, with eight exited tabs {:?}",
            resources()
        );
        for tab in tabs {
            assert!(tab.stopped());
            assert!(tab.control.lock().unwrap().is_none());
            assert!(matches!(
                tab.input.try_send(vec![1]),
                Err(mpsc::TrySendError::Disconnected(_))
            ));
        }
    }

    #[test]
    fn hidden_output_updates_the_screen_without_waking_the_ui() {
        let ctx = egui::Context::default();
        let mut tab = Tab::test_client(ctx.clone());
        let settle = || {
            for _ in 0..4 {
                let _ = ctx.run(Default::default(), |_| {});
            }
            assert!(!ctx.has_requested_repaint());
        };
        settle();
        assert!(tab.send(b"hidden".to_vec()));
        wait_until(|| {
            tab.screen
                .lock()
                .unwrap()
                .screen()
                .contents()
                .contains("hidden")
        });
        assert!(!ctx.has_requested_repaint());
        frame(&mut tab, &ctx, true, vec![], egui::vec2(640., 396.));
        settle();
        assert!(tab.send(b"visible".to_vec()));
        wait_until(|| ctx.has_requested_repaint());
        assert!(tab
            .screen
            .lock()
            .unwrap()
            .screen()
            .contents()
            .contains("visible"));
        settle();
        assert!(tab.send(b"more".to_vec()));
        wait_until(|| {
            tab.screen
                .lock()
                .unwrap()
                .screen()
                .contents()
                .contains("more")
        });
        assert!(!ctx.has_requested_repaint());
    }

    #[test]
    fn failed_parser_update_leaves_an_unpoisoned_empty_screen() {
        let screen = Mutex::new(osc::Parser::new(4, 114));
        assert!(!update_screen(&screen, |parser| {
            parser.process(b"partial output");
            panic!("simulated failure");
        }));
        let parser = screen.lock().unwrap();
        assert_eq!(parser.screen().size(), (4, 114));
        assert_eq!(parser.screen().contents(), "");
    }

    #[test]
    fn editor_modes_and_focus_apply_to_paste_and_navigation() {
        let ctx = egui::Context::default();
        let mut tab = Tab::test_client(ctx.clone());
        let (tx, rx) = mpsc::sync_channel(16);
        let _writer = std::mem::replace(&mut tab.input, tx);
        tab.screen.lock().unwrap().process(b"\x1b[?1h\x1b[?2004h");
        let key = |key, modifiers| Event::Key {
            key,
            modifiers,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
        };
        let size = egui::vec2(640., 396.);
        frame(
            &mut tab,
            &ctx,
            false,
            vec![
                Event::Paste("ignored".into()),
                key(Key::Enter, egui::Modifiers::NONE),
            ],
            size,
        );
        assert!(rx.try_recv().is_err());
        frame(
            &mut tab,
            &ctx,
            true,
            vec![
                Event::Paste("日本語".into()),
                key(Key::ArrowUp, egui::Modifiers::NONE),
                key(Key::Home, egui::Modifiers::NONE),
                key(Key::End, egui::Modifiers::CTRL),
                Event::Paste("unsafe\x1b[201~".into()),
                Event::Paste("first\r\nsecond".into()),
            ],
            size,
        );
        assert_eq!(
            rx.try_recv().unwrap(),
            "\x1b[200~日本語\x1b[201~".as_bytes()
        );
        assert_eq!(rx.try_recv().unwrap(), b"\x1bOA");
        assert_eq!(rx.try_recv().unwrap(), b"\x1bOH");
        assert_eq!(rx.try_recv().unwrap(), b"\x1b[1;5F");
        assert!(rx.try_recv().is_err());
        assert_eq!(tab.paste.as_deref(), Some("first\nsecond"));
    }

    #[test]
    fn pty_resize_and_disconnect_discard_pending_review() {
        let ctx = egui::Context::default();
        let mut tab = Tab::test_client(ctx.clone());
        for size in [egui::vec2(1140., 760.), egui::vec2(640., 396.)] {
            frame(&mut tab, &ctx, true, vec![], size);
            let actual = tab
                .control
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .master
                .get_size()
                .unwrap();
            assert_eq!(
                (actual.rows, actual.cols),
                tab.screen.lock().unwrap().screen().size()
            );
        }
        tab.paste = Some("never send\n".into());
        tab.stopped.store(true, Ordering::Release);
        pty::wake(&tab.control);
        wait_until(|| tab.worker.is_finished());
        assert!(!tab.live());
        assert!(tab.paste.is_none());
    }

    #[test]
    fn either_cell_of_a_wide_selection_copies_the_whole_character() {
        let lines = ["a界e\u{301}z".to_owned()];
        for (left, right, text) in [(1, 2, "界"), (2, 3, "界"), (3, 4, "e\u{301}")] {
            let selection = Selection {
                anchor: (0, left),
                end: (0, right),
            };
            assert_eq!(selection.text(&lines), text);
        }
    }

    #[test]
    fn distinguish_tab_and_backtab() {
        assert_eq!(
            encode_key(Key::Tab, egui::Modifiers::SHIFT, false).unwrap(),
            b"\x1b[Z"
        );
        assert_eq!(
            encode_key(Key::Tab, egui::Modifiers::NONE, false).unwrap(),
            b"\t"
        );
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
                encode_key(key, M::NONE, false).unwrap(),
                format!("\x1b[{suffix}").as_bytes()
            );
            assert_eq!(
                encode_key(key, M::SHIFT, false).unwrap(),
                format!("\x1b[1;2{suffix}").as_bytes()
            );
            assert_eq!(
                encode_key(key, M::CTRL | M::SHIFT, false).unwrap(),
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
