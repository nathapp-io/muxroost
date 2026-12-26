use super::*;
use std::path::PathBuf;
use tokio::sync::oneshot;
use url::Url;

#[derive(Debug, PartialEq)]
pub(super) enum Target {
    Web(String),
    File(PathBuf),
}

// Codex often prints a source position after a path. The desktop opener
// expects just the file, and the confirmation must show exactly what it opens.
fn source_path(raw: &str) -> &str {
    let numeric = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if let Some((path, anchor)) = raw.rsplit_once("#L") {
        let (line, col) = anchor.split_once('C').unwrap_or((anchor, "0"));
        if numeric(line) && numeric(col) {
            return path;
        }
    }
    let mut path = raw;
    for _ in 0..2 {
        if let Some((prefix, _)) = path.rsplit_once(':').filter(|(_, part)| numeric(part)) {
            path = prefix;
        } else {
            break;
        }
    }
    path
}

impl Target {
    fn parse(raw: &str, local: bool) -> Option<Self> {
        if raw.chars().any(char::is_control) || raw.contains('\\') {
            return None;
        }
        if raw.starts_with("https://") || raw.starts_with("http://") {
            let url = Url::parse(raw).ok()?;
            return (url.has_host() && url.username().is_empty() && url.password().is_none())
                .then(|| Self::Web(url.to_string()));
        }
        if !local {
            return None;
        }
        let raw = source_path(raw);
        let path = if raw.starts_with("file:///") || raw.starts_with("file://localhost/") {
            Url::parse(raw).ok()?.to_file_path().ok()?
        } else if let Some(tail) = raw.strip_prefix("~/") {
            std::env::var_os("HOME").map(PathBuf::from)?.join(tail)
        } else {
            let filename = raw.rsplit_once('.').is_some_and(|(name, ext)| {
                !name.is_empty()
                    && ext.bytes().any(|b| b.is_ascii_alphabetic())
                    && ext.bytes().all(|b| b.is_ascii_alphanumeric())
            });
            if (!raw.contains('/') && !filename) || raw.starts_with("//") || raw.contains(':') {
                return None;
            }
            PathBuf::from(raw)
        };
        if path.to_str()?.chars().any(char::is_control) {
            return None;
        }
        Some(Self::File(path))
    }
    fn label(&self) -> String {
        match self {
            Self::Web(u) => u.clone(),
            Self::File(p) => p.display().to_string(),
        }
    }
}

struct Hit {
    start: usize,
    end: usize,
    target: Target,
    hidden: bool,
}

fn detect(line: &str, col: usize, local: bool) -> Option<Hit> {
    let hit = |start: usize, end: usize, url: &str, hidden: bool| {
        let start = line[..start].width();
        let end = line[..end].width();
        if !(start..end).contains(&col) {
            return None;
        }
        Some(Hit {
            start,
            end,
            target: Target::parse(url, local)?,
            hidden,
        })
    };
    // Some CLIs print Markdown verbatim instead of emitting OSC 8.
    // Consume each complete destination once. Repeatedly looking for a
    // closing parenthesis in the same long suffix can stall the UI.
    let mut cursor = 0;
    let mut column = 0;
    while let Some(relative) = line[cursor..].find("](") {
        let close = cursor + relative;
        let mid = close + 2;
        let label = line[cursor..close].rfind(['[', ']']).map(|i| cursor + i);
        let mut next = mid;
        if let Some(start) = label.filter(|&i| line.as_bytes()[i] == b'[') {
            let mut depth = 0;
            let Some(length) = line[mid..].find(|c| {
                match c {
                    '(' => depth += 1,
                    ')' if depth == 0 => return true,
                    ')' => depth -= 1,
                    _ => (),
                }
                false
            }) else {
                break;
            };
            let end = mid + length;
            next = end + 1;
            if column + line[cursor..next].width() > col {
                if let Some(found) = hit(start, next, &line[mid..end], true) {
                    return Some(found);
                }
                break;
            }
        }
        column += line[cursor..next].width();
        cursor = next;
    }
    let mut offset = 0;
    let mut column = 0;
    for part in line.split_inclusive(char::is_whitespace) {
        let width = part.width();
        if column + width <= col {
            column += width;
            offset += part.len();
            continue;
        }
        let word = part
            .trim_end()
            .trim_start_matches(['(', '[', '<', '"', '\'', '`']);
        let start = offset + part.trim_end().len() - word.len();
        let mut token = word.trim_end_matches(['.', ',', ';', ':', '!', ']', '>', '"', '\'', '`']);
        if token.ends_with(')') && token.matches(')').count() > token.matches('(').count() {
            token = &token[..token.len() - 1];
        }
        return hit(start, start + token.len(), token, false);
    }
    None
}

#[derive(Default)]
pub(super) enum Action {
    #[default]
    Idle,
    Pending(oneshot::Receiver<Result<Option<Target>, String>>),
    Review(Target),
    Error(String),
}

impl Action {
    fn start(
        &mut self,
        tab: &scrollback::Scrollback,
        target: Target,
        review: bool,
        ctx: &egui::Context,
    ) {
        let Some((host, pane, runtime)) = tab.connection() else {
            return;
        };
        let (host, pane, ctx) = (host.clone(), pane.clone(), ctx.clone());
        let (tx, rx) = oneshot::channel();
        *self = Self::Pending(rx);
        runtime.spawn(async move {
            let result = async {
                if let Target::File(path) = &target {
                    if !host.local() {
                        return Err("Remote files cannot be opened locally".into());
                    }
                    if review {
                        let full = if path.is_absolute() {
                            path.clone()
                        } else {
                            host.local_directory(&pane)
                                .await
                                .map_err(|_| "Cannot read the current pane directory")?
                                .join(path)
                        };
                        let (full, meta) = tokio::task::spawn_blocking(move || {
                            std::fs::metadata(&full).map(|meta| (full, meta))
                        })
                        .await
                        .map_err(|_| "File lookup interrupted")?
                        .map_err(|_| "File or directory unavailable")?;
                        if !meta.is_file() && !meta.is_dir() {
                            return Err("Unsupported file".into());
                        }
                        return Ok(Some(Target::File(full)));
                    }
                    if !path.is_absolute() {
                        return Err("Expected an absolute path".into());
                    }
                } else if review {
                    return Ok(Some(target));
                }
                let launcher = if cfg!(target_os = "macos") {
                    "open"
                } else {
                    "xdg-open"
                };
                let status = tokio::process::Command::new(launcher)
                    .arg(target.label())
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .await
                    .map_err(|_| "Cannot start desktop opener")?;
                if !status.success() {
                    return Err("Could not open link".into());
                }
                Ok(None)
            }
            .await;
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui, tab: &scrollback::Scrollback) {
        if let Self::Pending(rx) = self {
            *self = match rx.try_recv() {
                Ok(Ok(Some(target))) => Self::Review(target),
                Ok(Ok(None)) => Self::Idle,
                Ok(Err(e)) => Self::Error(e),
                Err(oneshot::error::TryRecvError::Empty) => return,
                Err(_) => Self::Error("Link request interrupted".into()),
            };
        }
        match self {
            Self::Review(target) => {
                let label = target.label();
                ui.horizontal_wrapped(|ui| {
                    ui.label("Open destination?");
                    ui.monospace(label);
                    if ui.button("Cancel").clicked() {
                        *self = Self::Idle;
                    } else if ui.button("Open").clicked() {
                        if let Self::Review(t) = std::mem::take(self) {
                            self.start(tab, t, false, ui.ctx());
                        }
                    }
                });
            }
            Self::Error(e) => {
                let message = e.clone();
                ui.horizontal(|ui| {
                    ui.label(message);
                    if ui.button("Dismiss").clicked() {
                        *self = Self::Idle;
                    }
                });
            }
            _ => {}
        }
    }
}

#[derive(Default)]
pub(super) struct Context {
    osc: Option<(usize, usize, String)>,
    above: usize,
    below: usize,
}

impl Context {
    pub(super) fn at(parser: &osc::Parser, row: u16, col: u16) -> Self {
        let screen = parser.screen();
        let mut first = row;
        let mut last = row;
        while first > 0 && screen.row_wrapped(first - 1) {
            first -= 1;
        }
        while last + 1 < screen.size().0 && screen.row_wrapped(last) {
            last += 1;
        }
        Self {
            osc: parser.link(row, col),
            above: (row - first).into(),
            below: (last - row).into(),
        }
    }

    fn hit(self, lines: &[String], row: usize, col: usize, local: bool) -> Option<Hit> {
        let line = lines.get(row)?;
        if let Some((start, end, url)) = self.osc {
            return Some(Hit {
                start,
                end,
                target: Target::parse(&url, local)?,
                hidden: true,
            });
        }
        if self.above + self.below == 0 {
            return detect(line, col, local);
        }
        let start = row - self.above;
        let offset = lines[start..row].iter().map(|s| s.width()).sum::<usize>();
        let joined = lines[start..=row + self.below].concat();
        let mut hit = detect(&joined, col + offset, local)?;
        hit.start = hit.start.saturating_sub(offset);
        hit.end = (hit.end - offset).min(line.width());
        Some(hit)
    }
}

impl Tab {
    pub(super) fn link_input(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        cell: egui::Vec2,
        lines: &[String],
        context: Context,
        pos: egui::Pos2,
    ) {
        let delta = pos - response.rect.min;
        let row = (delta.y / cell.y) as usize;
        let col = (delta.x / cell.x) as usize;
        let local = self.scroll.connection().is_some_and(|(h, _, _)| h.local());
        let Some(hit) = context.hit(lines, row, col, local) else {
            return;
        };
        let modified =
            ui.input(|i| i.modifiers.command || (!cfg!(target_os = "macos") && i.modifiers.ctrl));
        let origin = response.rect.min + egui::vec2(0., (row + 1) as f32 * cell.y - 1.);
        ui.painter_at(response.rect).line_segment(
            [
                origin + egui::vec2(hit.start as f32 * cell.x, 0.),
                origin + egui::vec2(hit.end as f32 * cell.x, 0.),
            ],
            (1., crate::theme::MINT),
        );
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        response.clone().on_hover_text(hit.target.label());
        if response.clicked_by(egui::PointerButton::Primary) && matches!(self.link, Action::Idle) {
            let review = !modified || hit.hidden || matches!(hit.target, Target::File(_));
            self.link.start(&self.scroll, hit.target, review, ui.ctx());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn plain_and_modifier_click_review_the_actual_osc_target() {
        let ctx = egui::Context::default();
        let mut tab = Tab::test_client(ctx.clone());
        let host = Host {
            alias: ":local".into(),
            port: None,
            socket: None,
            tmux_path: None,
        };
        let pane = Pane {
            server: 1,
            started: 1,
            activity: 1,
            attached: true,
            command: String::new(),
            session: 1,
            window: 1,
            pane: 1,
            title: String::new(),
            event: String::new(),
            work: Default::default(),
        };
        tab.scroll
            .connect(&host, &pane, tokio::runtime::Handle::current());
        let pos = egui::pos2(34., 36.);
        let frame = |tab: &mut Tab, command: bool, button: Option<bool>| {
            let modifiers = egui::Modifiers {
                command,
                ..Default::default()
            };
            let mut events = vec![Event::PointerMoved(pos)];
            if let Some(pressed) = button {
                events.push(Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                });
            }
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800., 500.),
                )),
                modifiers,
                events,
                ..Default::default()
            };
            ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| tab.show(ui, true, 14., 1.));
            })
            .platform_output
            .cursor_icon
        };
        frame(&mut tab, false, None);
        tab.screen
            .lock()
            .unwrap()
            .process(b"\x1b]8;;https://example.org/gallery\x07Gallery\x1b]8;;\x07");
        frame(&mut tab, false, Some(true));
        frame(&mut tab, false, Some(false));
        tokio::task::yield_now().await;
        frame(&mut tab, false, None);
        assert!(
            matches!(&tab.link,Action::Review(Target::Web(u)) if u=="https://example.org/gallery")
        );
        tab.link = Action::Idle;
        frame(&mut tab, false, None);
        tab.screen
            .lock()
            .unwrap()
            .process(b"\r\x1b]8;;https://example.org/gallery\x07Gallery\x1b]8;;\x07");
        assert_eq!(frame(&mut tab, true, None), egui::CursorIcon::PointingHand);
        frame(&mut tab, true, Some(true));
        frame(&mut tab, true, Some(false));
        tokio::task::yield_now().await;
        frame(&mut tab, false, None);
        assert!(
            matches!(&tab.link,Action::Review(Target::Web(u)) if u=="https://example.org/gallery")
        );

        tab.link = Action::Idle;
        frame(&mut tab, false, None);
        tab.screen
            .lock()
            .unwrap()
            .process(b"\rhttps://example.org/docs#L12");
        assert_eq!(frame(&mut tab, false, None), egui::CursorIcon::PointingHand);
        frame(&mut tab, false, Some(true));
        frame(&mut tab, false, Some(false));
        tokio::task::yield_now().await;
        frame(&mut tab, false, None);
        assert!(
            matches!(&tab.link,Action::Review(Target::Web(u)) if u=="https://example.org/docs#L12")
        );
    }

    #[test]
    fn codex_source_references_are_local_and_web_fragments_survive() {
        for (line, expected) in [
            ("src/main.rs:101:7", "src/main.rs"),
            ("[main](src/main.rs#L10C9)", "src/main.rs"),
            ("README.md", "README.md"),
            ("README.md:5", "README.md"),
            ("file:///tmp/file%20name.rs#L4", "/tmp/file name.rs"),
        ] {
            assert_eq!(
                detect(line, 2, true).unwrap().target,
                Target::File(expected.into())
            );
            assert!(detect(line, 2, false).is_none());
        }
        assert!(detect("12.34", 1, true).is_none());
        let web = "https://example.org/src#L123";
        assert_eq!(detect(web, 2, false).unwrap().target.label(), web);
    }

    #[test]
    fn wrapped_link_uses_only_soft_line_breaks() {
        let mut parser = osc::Parser::new(4, 12);
        parser.process(b"https://example.org/page\r\nnext");
        let lines = parser.screen().rows(0, 12).collect::<Vec<_>>();
        for row in [0, 1] {
            let ctx = Context::at(&parser, row, 2);
            assert_eq!(
                ctx.hit(&lines, row.into(), 2, false)
                    .unwrap()
                    .target
                    .label(),
                "https://example.org/page"
            );
        }
        assert!(Context::at(&parser, 2, 0)
            .hit(&lines, 2, 0, false)
            .is_none());
    }
    #[test]
    fn markdown_or_visible_local_gallery() {
        let path = "./mockups/logos/index.html";
        let line = format!("[Open the logo gallery]({path})");
        assert_eq!(
            detect(&line, 6, true).unwrap().target,
            Target::File(path.into())
        );
        assert!(detect(&line, 6, false).is_none());
        assert_eq!(
            detect(path, 0, true).unwrap().target,
            Target::File(path.into())
        );
        assert_eq!(
            Target::parse("file:///tmp/test%20gallery", true),
            Some(Target::File("/tmp/test gallery".into()))
        );
    }
    #[test]
    fn long_markdown_lines_keep_the_last_target_clickable() {
        let prefix = "[link](https://example.org) ".repeat(1000);
        let line = format!("{prefix}[last](https://example.org/final)");
        assert_eq!(
            detect(&line, prefix.len() + 1, false)
                .unwrap()
                .target
                .label(),
            "https://example.org/final"
        );
        assert!(detect(&"[label](".repeat(8000), 1, false).is_none());
    }

    #[test]
    fn markdown_link_excludes_log_prefix_and_keeps_parentheses() {
        let line = "[info] see [guide](https://example.org/docs_(v2))";
        assert!(detect(line, 2, false).is_none());
        let hit = detect(line, 13, false).unwrap();
        assert_eq!(hit.target.label(), "https://example.org/docs_(v2)");
        assert!(hit.hidden);
        assert_eq!(hit.start, 11);
        assert_eq!(hit.end, line.len());
    }

    #[test]
    fn terminal_columns_and_web_punctuation() {
        let text = "台 (https://example.org/a_(b)).";
        let found = detect(text, 4, false).unwrap();
        assert_eq!(found.start, 4);
        assert_eq!(found.target.label(), "https://example.org/a_(b)");
        assert!(detect(text, 3, false).is_none());
        assert!(detect(text, found.end, false).is_none());
    }
    #[test]
    fn no_local_launch_from_ssh_or_other_schemes() {
        for token in [
            "file:///tmp/file",
            "/etc",
            "./docs",
            "~/Downloads",
            "src/main.rs",
        ] {
            assert!(Target::parse(token, false).is_none());
        }
        for token in [
            "javascript:alert(1)",
            "data:text/html,abc",
            "ftp://foo",
            "file://other/tmp",
            "https://user@host/",
            "file:///tmp/a%00b",
        ] {
            assert!(Target::parse(token, true).is_none());
        }
    }
}
