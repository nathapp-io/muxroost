mod compose;
mod links;
mod osc;
mod pty;
mod scrollback;
mod style;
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
use style::Style;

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
    let code =
        1 + u8::from(modifiers.shift) + 2 * u8::from(modifiers.alt) + 4 * u8::from(modifiers.ctrl);
    if let Some(direction) = cursor {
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
    let edit = match key {
        Key::Insert => Some(2),
        Key::Delete => Some(3),
        Key::PageUp => Some(5),
        Key::PageDown => Some(6),
        _ => None,
    };
    if let Some(n) = edit {
        return Some(
            if code == 1 {
                format!("\x1b[{n}~")
            } else {
                format!("\x1b[{n};{code}~")
            }
            .into_bytes(),
        );
    }
    if key == Key::Space && modifiers.ctrl && !modifiers.alt {
        return Some(vec![0]);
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

    fn text(self, lines: &[String], wrapped: &[bool]) -> String {
        let mut text = String::new();
        if self.anchor == self.end {
            return text;
        }
        let first = self.anchor.0.min(self.end.0);
        let last = self.anchor.0.max(self.end.0);
        for (row, line) in lines.iter().enumerate().take(last + 1).skip(first) {
            let Some(range) = self.range(row, line.width()) else {
                continue;
            };
            // Only live vt100 rows carry wrap flags. History is plain text.
            if row > first && !wrapped.get(row - 1).copied().unwrap_or(false) {
                text.push('\n');
            }
            let mut col = 0;
            let mut keep = false;
            for c in line.chars() {
                let width = c.width().unwrap_or(0);
                if width > 0 {
                    keep = !range.is_empty() && col < range.end && col + width > range.start;
                }
                col += width;
                if keep {
                    text.push(c);
                }
            }
        }
        text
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

#[derive(Default)]
pub(crate) struct ClipboardActions {
    pub(crate) find: bool,
    copy_selection: bool,
    copy_screen: bool,
    request_paste: bool,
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
    // Text an input method is still composing. It never reaches the shell.
    compose: String,
    shown_pass: u64,
    paste_error: Option<&'static str>,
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
// macOS can refuse openpty with ENXIO while any other process, such as tmux,
// opens a terminal at the same moment. The next attempt succeeds. The waits
// add up to 10 ms, so a lasting failure is still reported at once.
fn retry<T, E>(mut open: impl FnMut() -> Result<T, E>) -> Result<T, E> {
    for wait in 1..=4 {
        if let Ok(opened) = open() {
            return Ok(opened);
        }
        thread::sleep(std::time::Duration::from_millis(wait));
    }
    open()
}

impl Tab {
    pub fn open(
        name: String,
        h: &Host,
        p: &Pane,
        ctx: egui::Context,
        runtime: tokio::runtime::Handle,
    ) -> Result<Self, String> {
        let mut cmd = CommandBuilder::new(program(h));
        cmd.args(attach_args(h, h.embedded_attach(p)));
        let mut tab = Self::spawn(name, cmd, ctx)?;
        tab.scroll.connect(h, p, runtime);
        Ok(tab)
    }

    #[cfg(test)]
    pub(crate) fn intercept_input(&mut self) -> mpsc::Receiver<Vec<u8>> {
        let (tx, rx) = mpsc::sync_channel(8);
        self.input = tx;
        rx
    }
    #[cfg(test)]
    pub(crate) fn test_client(ctx: egui::Context) -> Self {
        Self::spawn("fixture".into(), CommandBuilder::new("/bin/cat"), ctx).unwrap()
    }

    fn spawn(name: String, mut cmd: CommandBuilder, ctx: egui::Context) -> Result<Self, String> {
        let size = PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = retry(|| native_pty_system().openpty(size)).map_err(|e| e.to_string())?;
        let (input, rx) = mpsc::sync_channel::<Vec<u8>>(32);
        let (worker, control) =
            pty::Worker::new(pair.master, rx).ok_or("The terminal could not be prepared.")?;
        cmd.env_remove("TMUX");
        cmd.env_remove("TMUX_PANE");
        cmd.env("TERM", "xterm-256color");
        let child = pair.slave.spawn_command(cmd).map_err(|e| {
            // Later lines can list every folder in PATH.
            e.to_string().lines().next().unwrap_or_default().to_owned()
        })?;
        drop(pair.slave);
        let screen = Arc::new(Mutex::new(osc::Parser::new(24, 80)));
        let view = screen.clone();
        let stopped = Arc::new(AtomicBool::new(false));
        let repaint_armed = Arc::new(AtomicBool::new(false));
        let reader_repaint = repaint_armed.clone();
        let reader_done = stopped.clone();
        let _worker =
            thread::spawn(move || worker.run(child, reader_done, reader_repaint, view, ctx));
        Ok(Self {
            name,
            paste: None,
            compose: String::new(),
            shown_pass: 0,
            paste_error: None,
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
    #[cfg(test)]
    pub(crate) fn process(&mut self, output: &[u8]) {
        update_screen(&self.screen, |parser| parser.process(output));
    }
    #[cfg(test)]
    pub(crate) fn read_history(&mut self, history: Vec<String>, offset: usize) {
        self.scroll.read(history, offset);
    }
    #[cfg(test)]
    pub(crate) fn disconnect_for_test(&mut self) {
        self.stop_input();
    }
    #[cfg(test)]
    pub(crate) fn grid_size(&self) -> (u16, u16) {
        (self.size.cols, self.size.rows)
    }

    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    fn stop_input(&mut self) {
        self.stopped.store(true, Ordering::Release);
        pty::wake(&self.control);
        self.paste = None;
        self.compose.clear();
        self.paste_error = None;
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

    // Text from outside the keyboard. Returns what may be sent now, or keeps it
    // for review and reports what cannot be sent.
    fn accept_text(&mut self, text: String, pasted: bool) -> Option<Vec<u8>> {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        self.paste_error = if text.len() > 65536 {
            Some("Paste exceeds 64 KiB. Split the text into smaller parts.")
        } else if text
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t')
        {
            Some("Paste blocked because the text contains control characters.")
        } else {
            None
        };
        if self.paste_error.is_some() {
            return None;
        }
        if text.contains(['\n', '\t']) {
            self.paste = Some(text);
            return None;
        }
        Some(if pasted {
            self.paste_bytes(&text)
        } else {
            text.into_bytes()
        })
    }

    pub(crate) fn find(&self, ctx: &egui::Context) -> crate::find::Find {
        if let Some(lines) = self.scroll.snapshot() {
            return crate::find::Find::new(lines, None, false);
        }
        let lines = self
            .screen
            .lock()
            .unwrap()
            .screen()
            .rows(0, self.size.cols)
            .collect();
        let pending = if self.stopped() {
            None
        } else {
            self.scroll.fetch(ctx)
        };
        crate::find::Find::new(lines, pending, true)
    }

    // The pane menu and focus routing must finish before clipboard input
    // is delivered. Collect clicks here and apply them in show_body.
    pub(crate) fn controls(&mut self, ui: &mut egui::Ui, title: &str) -> ClipboardActions {
        use crate::theme::{tool_button, ToolIcon};
        let mut actions = ClipboardActions::default();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (copy, paste, link) = if cfg!(target_os = "macos") {
                (
                    "Copy selection · Cmd+C",
                    "Paste · Cmd+V",
                    "Cmd+click to open links",
                )
            } else {
                (
                    "Copy selection · Ctrl+Shift+C",
                    "Paste · Ctrl+Shift+V",
                    "Ctrl+click to open links",
                )
            };
            actions.find = tool_button(
                ui,
                ToolIcon::Find,
                if cfg!(target_os = "macos") {
                    "Find in terminal · Cmd+Shift+F"
                } else {
                    "Find in terminal · Ctrl+Shift+F"
                },
                self.paste.is_none(),
            )
            .clicked();
            actions.request_paste = tool_button(
                ui,
                ToolIcon::Paste,
                paste,
                !self.stopped() && self.paste.is_none(),
            )
            .clicked();
            actions.copy_screen = tool_button(ui, ToolIcon::Screen, "Copy screen", true).clicked();
            actions.copy_selection = tool_button(
                ui,
                ToolIcon::Selection,
                copy,
                !self.selected_text.is_empty(),
            )
            .clicked();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if self.scroll.toolbar(ui, self.size.rows as usize) {
                    return;
                }
                let text = if let Some(remaining) = self
                    .copied_until
                    .and_then(|t| t.checked_duration_since(std::time::Instant::now()))
                {
                    ui.ctx().request_repaint_after(remaining);
                    egui::RichText::new("Copied").color(crate::theme::MINT)
                } else {
                    egui::RichText::new(title)
                };
                ui.add(egui::Label::new(text).truncate())
                    .on_hover_text(format!("{title}\n{link}"));
            });
        });
        actions
    }

    #[cfg(test)]
    fn show(&mut self, ui: &mut egui::Ui, active: bool, font_size: f32, background_opacity: f32) {
        let actions = ui.horizontal(|ui| self.controls(ui, "fixture")).inner;
        self.show_body(ui, active, font_size, background_opacity, actions);
    }

    pub(crate) fn show_body(
        &mut self,
        ui: &mut egui::Ui,
        active: bool,
        font_size: f32,
        background_opacity: f32,
        actions: ClipboardActions,
    ) {
        self.live();
        // A hidden terminal misses the end of a composition. Never resume one,
        // because composing holds back every key.
        let pass = ui.ctx().cumulative_pass_nr();
        if pass > self.shown_pass + 1 {
            self.compose.clear();
        }
        self.shown_pass = pass;
        let focused = active && ui.input(|i| i.focused);
        let ClipboardActions {
            copy_selection,
            copy_screen,
            mut request_paste,
            find: _,
        } = actions;
        if let Some(error) = self.paste_error {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(crate::theme::GOLD, error);
                if ui.button("Dismiss").clicked() {
                    self.paste_error = None;
                }
            });
        }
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
                self.scroll.live();
                self.send(self.paste_bytes(text));
                self.paste = None;
            } else if cancel || self.stopped() {
                self.paste = None;
            }
            reviewing = true;
        }
        let fonts = style::Fonts::new(ui.ctx(), font_size);
        let (cw, ch) = ui.fonts(|f| {
            (
                f.glyph_width(&fonts.regular, 'M'),
                f.row_height(&fonts.regular),
            )
        });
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
        let mut wrapped = Vec::new();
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
            if self.selection.anchor.0 != self.selection.end.0
                || response.dragged()
                || response.drag_stopped()
            {
                wrapped = (0..rows).map(|row| screen.row_wrapped(row)).collect();
            }
            let mut styles = Vec::with_capacity(usize::from(rows) * usize::from(cols));
            for row in 0..rows {
                for col in 0..cols {
                    if let Some(cell) = screen.cell(row, col) {
                        // The second half of a wide character looks like the first.
                        let style = match styles.last() {
                            Some(&first) if col > 0 && cell.is_wide_continuation() => first,
                            _ => Style::of(cell),
                        };
                        styles.push(style);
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
        let selected = self.selection.text(&lines, &wrapped);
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
            // Coalesce adjacent cells of the same background into a single quad.
            let width = usize::from(cols);
            if let Some(row) = styles.get(i * width..(i + 1) * width) {
                let mut start = 0;
                for run in row.chunk_by(|a, b| a.bg == b.bg) {
                    let bg = run[0].bg;
                    if bg != egui::Color32::TRANSPARENT {
                        painter.rect_filled(
                            egui::Rect::from_min_size(
                                origin + egui::vec2(start as f32 * cw, 0.),
                                egui::vec2(run.len() as f32 * cw, ch),
                            ),
                            0.,
                            bg.gamma_multiply(background_opacity),
                        );
                    }
                    start += run.len();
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
            let mut style = Style::PLAIN;
            let mut run = String::new();
            for c in line.chars() {
                let next = styles
                    .get(i * cols as usize + col)
                    .copied()
                    .unwrap_or(style);
                let width = c.width().unwrap_or(0);
                // Fallback glyphs can have different advances. Anchor the
                // following text to its terminal column, even for narrow symbols.
                let separate = !c.is_ascii() || (next.bold && !fonts.bold_fits);
                if !run.is_empty() && (next.text() != style.text() || separate) {
                    let at = origin + egui::vec2(start as f32 * cw, 0.);
                    fonts.draw(&painter, at, &run, style);
                    run.clear();
                }
                if run.is_empty() {
                    start = col;
                    style = next;
                }
                run.push(c);
                col += width;
                if separate {
                    let at = origin + egui::vec2(start as f32 * cw, 0.);
                    fonts.draw(&painter, at, &run, style);
                    run.clear();
                }
            }
            if !run.is_empty() {
                let at = origin + egui::vec2(start as f32 * cw, 0.);
                fonts.draw(&painter, at, &run, style);
            }
            if let Some(row) = styles.get(i * width..(i + 1) * width) {
                let mut start = 0;
                for run in row.chunk_by(|a, b| (a.underline, a.fg) == (b.underline, b.fg)) {
                    if run[0].underline {
                        let at = origin + egui::vec2(start as f32 * cw, 0.);
                        style::underline(&painter, at, run.len() as f32 * cw, ch, run[0].fg);
                    }
                    start += run.len();
                }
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
                    } => modifiers.mac_cmd || modifiers.ctrl,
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
        // egui can run a frame twice. The second pass must not end a composition.
        let repeated = ui.ctx().output(|o| o.num_completed_passes) > 0;
        let accepts = focused && !self.stopped() && !reviewing;
        if !accepts && !repeated && !self.compose.is_empty() {
            self.compose.clear();
            compose::cancel();
        }
        if accepts || (repeated && !self.compose.is_empty()) {
            let row = if self.scroll.reading() { rows - 1 } else { r };
            let at = compose::position(&self.compose, c, cols);
            let cell = egui::Rect::from_min_size(
                area.min + egui::vec2(at as f32 * cw, row as f32 * ch),
                egui::vec2(cw, ch),
            );
            // This also tells the system that an input method may be used.
            ui.output_mut(|o| {
                o.ime = Some(egui::output::IMEOutput {
                    rect: cell,
                    cursor_rect: cell,
                });
            });
            compose::draw(&painter, &fonts, cell, &self.compose);
        }
        if !accepts {
            return;
        }
        // winit normally delivers Ctrl(+Shift)+V or Cmd+V as Event::Paste.
        // Request the clipboard only if the backend did not already supply it.
        let events = ui.input(|i| i.events.clone());
        let received = events.iter().any(|e| matches!(e, Event::Paste(_)));
        for e in events {
            let composing = !self.compose.is_empty();
            let bytes = match e {
                Event::Ime(event) => {
                    let Some(text) = compose::update(&mut self.compose, event) else {
                        if !self.compose.is_empty() {
                            self.scroll.live();
                        }
                        ui.ctx().request_repaint();
                        continue;
                    };
                    // Dictation can commit several lines. Review them like a paste.
                    let Some(bytes) = self.accept_text(text, false) else {
                        ui.ctx().request_repaint();
                        if self.paste.is_some() {
                            break;
                        }
                        continue;
                    };
                    bytes
                }
                // These belong to the input method until it finishes.
                Event::Text(_) | Event::Key { .. } | Event::Cut | Event::Copy if composing => {
                    continue
                }
                Event::Text(t) => t.into_bytes(),
                Event::Paste(t) => {
                    let Some(bytes) = self.accept_text(t, true) else {
                        ui.ctx().request_repaint();
                        if self.paste.is_some() {
                            break;
                        }
                        continue;
                    };
                    bytes
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    repeat,
                    ..
                } if (key == Key::Insert && modifiers == egui::Modifiers::SHIFT)
                    || (key == Key::V
                        && !modifiers.alt
                        && (modifiers.command
                            || (cfg!(not(target_os = "macos")) && modifiers.ctrl))) =>
                {
                    request_paste |= !repeat;
                    continue;
                }
                // egui-winit converts Linux Ctrl+X to Cut before the PTY sees it.
                Event::Cut
                    if !cfg!(target_os = "macos")
                        && ui.input(|i| {
                            i.modifiers.ctrl && !i.modifiers.shift && !i.modifiers.alt
                        }) =>
                {
                    vec![24]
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
            if self.scroll.reading() {
                ui.ctx().request_repaint();
            }
            self.scroll.live();
            if !self.send(bytes) {
                break;
            }
        }
        if request_paste && !received && !self.stopped() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_brief_refusal_is_retried_and_a_lasting_one_is_reported() {
        for (refusals, expected) in [(0, Ok(1)), (1, Ok(2)), (4, Ok(5)), (9, Err(5))] {
            let mut calls = 0;
            let result = super::retry(|| {
                calls += 1;
                if calls > refusals {
                    Ok(calls)
                } else {
                    Err(calls)
                }
            });
            assert_eq!(result, expected);
        }
    }

    #[test]
    fn a_client_that_cannot_start_reports_the_reason() {
        let missing = CommandBuilder::new("/nonexistent/muxroost-fixture");
        let error = Tab::spawn("fixture".into(), missing, egui::Context::default()).err();
        assert!(error.unwrap().contains("muxroost-fixture"));
        // A bare name searches PATH. Its folders stay out of the message.
        let missing = CommandBuilder::new("muxroost-missing-fixture");
        let error = Tab::spawn("fixture".into(), missing, egui::Context::default()).err();
        let error = error.unwrap();
        assert!(error.contains("muxroost-missing-fixture"));
        assert!(
            !error.contains("PATH") && !error.contains("/usr/bin"),
            "{error}"
        );
    }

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
    fn symbols_and_chinese_preserve_terminal_columns() {
        let ctx = egui::Context::default();
        let mut tab = Tab::test_client(ctx.clone());
        tab.screen.lock().unwrap().process("A✓中文B".as_bytes());
        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| tab.show(ui, true, 14., 1.));
        });
        let positions: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape {
                    Some((text.galley.text(), text.pos.x))
                } else {
                    None
                }
            })
            .collect();
        let cw = ctx.fonts(|f| f.glyph_width(&egui::FontId::monospace(14.), 'M'));
        let start = positions.iter().find(|p| p.0 == "A").unwrap().1;
        for (glyph, column) in [("✓", 1.), ("中", 2.), ("文", 4.), ("B", 6.)] {
            let x = positions.iter().find(|p| p.0 == glyph).unwrap().1;
            assert!((x - start - column * cw).abs() < 0.01);
        }
    }

    #[test]
    fn uniform_terminal_background_uses_one_shape_per_row() {
        let ctx = egui::Context::default();
        let mut tab = Tab::test_client(ctx.clone());
        let size = egui::vec2(1180., 740.);
        frame(&mut tab, &ctx, true, vec![], size);
        let (cols, rows) = tab.grid_size();
        let render = |tab: &mut Tab| {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| tab.show(ui, true, 14., 1.));
            })
            .shapes
            .len()
        };
        let plain = render(&mut tab);
        tab.screen.lock().unwrap().process(b"\x1b[44m\x1b[2J");
        let shapes = render(&mut tab);
        let start = std::time::Instant::now();
        for _ in 0..100 {
            std::hint::black_box(render(&mut tab));
        }
        eprintln!(
            "{cols}x{rows}, {shapes} shapes, 100 frames in {:?}",
            start.elapsed()
        );
        assert_eq!(shapes, plain + usize::from(rows));
        // Erase three cells in a different color in the middle of the first row.
        tab.screen
            .lock()
            .unwrap()
            .process(b"\x1b[1;5H\x1b[41m\x1b[3X");
        assert_eq!(render(&mut tab), shapes + 2);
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
    fn paste_shortcuts_request_clipboard_once_and_never_forward_ctrl_v() {
        let ctx = egui::Context::default();
        let mut tab = Tab::test_client(ctx.clone());
        let (tx, rx) = mpsc::sync_channel(8);
        let _writer = std::mem::replace(&mut tab.input, tx);
        let frame = |tab: &mut Tab, active, events| {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700., 410.),
                )),
                events,
                ..Default::default()
            };
            let out = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| tab.show(ui, active, 14., 1.));
            });
            out.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .iter()
                .filter(|cmd| matches!(cmd, egui::ViewportCommand::RequestPaste))
                .count()
        };
        let shortcut = |key, modifiers| Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        };
        let insert = shortcut(Key::Insert, egui::Modifiers::SHIFT);
        let v = shortcut(Key::V, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
        assert_eq!(frame(&mut tab, true, vec![insert]), 1);
        assert_eq!(frame(&mut tab, true, vec![v.clone()]), 1);
        assert!(rx.try_recv().is_err());
        assert_eq!(
            frame(&mut tab, true, vec![v.clone(), Event::Paste("test".into())]),
            0
        );
        assert_eq!(rx.try_recv().unwrap(), b"test");
        assert_eq!(
            frame(&mut tab, false, vec![v, Event::Paste("ignored".into())]),
            0
        );
        assert!(rx.try_recv().is_err());
        frame(&mut tab, true, vec![Event::Paste("x".repeat(65537))]);
        assert!(tab.paste_error.is_some());
        assert!(rx.try_recv().is_err());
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
            assert_eq!(selection.text(&lines, &[]), text);
        }
    }

    #[test]
    fn live_selection_joins_wrapped_rows_and_keeps_hard_breaks() {
        let ctx = egui::Context::default();
        for size in [egui::vec2(640., 396.), egui::vec2(1140., 760.)] {
            let mut tab = Tab::test_client(ctx.clone());
            frame(&mut tab, &ctx, true, vec![], size);
            let cols = tab.size.cols as usize;
            let url = format!("https://example.org/{}", "a".repeat(cols - 16));
            tab.screen
                .lock()
                .unwrap()
                .process(format!("{url}\r\nnext").as_bytes());
            assert!(tab.screen.lock().unwrap().screen().row_wrapped(0));
            tab.selection = Selection {
                anchor: (2, 4),
                end: (0, 0),
            };
            tab.selected_text = format!("{url}\nnext");
            frame(&mut tab, &ctx, true, vec![Event::Copy], size);
            assert_eq!(tab.selected_text, format!("{url}\nnext"));
            assert!(tab.copied_until.is_some());
            let (tx, rx) = mpsc::sync_channel(4);
            let _writer = std::mem::replace(&mut tab.input, tx);
            let ctrl_c = Event::Key {
                key: Key::C,
                physical_key: Some(Key::C),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::CTRL,
            };
            tab.copied_until = None;
            frame(&mut tab, &ctx, true, vec![ctrl_c.clone()], size);
            assert!(tab.copied_until.is_some());
            assert!(rx.try_recv().is_err());
            tab.selection = Selection::default();
            frame(&mut tab, &ctx, true, vec![ctrl_c], size);
            assert_eq!(rx.try_recv().unwrap(), [3]);
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn linux_editor_cut_key_reaches_only_the_focused_terminal() {
        let ctx = egui::Context::default();
        let mut tab = Tab::test_client(ctx.clone());
        let (tx, rx) = mpsc::sync_channel(8);
        let _writer = std::mem::replace(&mut tab.input, tx);
        for (active, focused, modifiers) in [
            (false, true, egui::Modifiers::CTRL),
            (true, false, egui::Modifiers::CTRL),
            (true, true, egui::Modifiers::NONE),
            (true, true, egui::Modifiers::CTRL),
        ] {
            let raw = egui::RawInput {
                modifiers,
                focused,
                events: vec![Event::Cut],
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| tab.show(ui, active, 14., 1.));
            });
            assert_eq!(
                rx.try_recv().ok(),
                (active && focused && modifiers.ctrl).then_some(vec![24])
            );
        }
    }

    #[test]
    fn control_space_and_paging_keep_terminal_modifiers() {
        use egui::Modifiers as M;
        assert_eq!(encode_key(Key::Space, M::CTRL, false), Some(vec![0]));
        assert_eq!(
            encode_key(Key::PageUp, M::CTRL, false).unwrap(),
            b"\x1b[5;5~"
        );
        assert_eq!(
            encode_key(Key::PageDown, M::SHIFT | M::ALT, false).unwrap(),
            b"\x1b[6;4~"
        );
        assert_eq!(encode_key(Key::Insert, M::NONE, false).unwrap(), b"\x1b[2~");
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
        assert_eq!(
            Selection { anchor: a, end: b }.text(&lines, &[]),
            "βc\n\nsome"
        );
        assert_eq!(
            Selection { anchor: b, end: a }.text(&lines, &[]),
            "βc\n\nsome"
        );
        assert_eq!(
            Selection {
                anchor: a,
                end: (1, 2)
            }
            .text(&lines, &[]),
            "β"
        );
        assert_eq!(Selection::default().text(&lines, &[]), "");
    }
}
