// vt100 0.15 discards OSC 8. Observe the same byte stream with the same
// decoder, using vt100's actual cursor positions (including wide cells).
use std::{collections::VecDeque, sync::Arc};
use unicode_width::UnicodeWidthChar;

pub(super) struct Parser {
    term: vt100::Parser,
    decoder: vte::Parser,
    links: Links,
}

#[derive(Default)]
struct Links {
    active: Option<Arc<str>>,
    rows: VecDeque<Vec<Option<Arc<str>>>>,
    before: (u16, u16),
    after: (u16, u16),
    region: (u16, u16),
}

impl Parser {
    pub(super) fn new(rows: u16, cols: u16) -> Self {
        Self {
            term: vt100::Parser::new(rows, cols, 0),
            decoder: vte::Parser::new(),
            links: Links {
                rows: vec![Vec::new(); rows.into()].into(),
                ..Default::default()
            },
        }
    }
    pub(super) fn screen(&self) -> &vt100::Screen {
        self.term.screen()
    }
    pub(super) fn set_size(&mut self, rows: u16, cols: u16) {
        self.term.set_size(rows, cols);
        self.links.clear();
        self.links.rows.resize_with(rows.into(), Vec::new);
    }
    pub(super) fn process(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.links.before = self.term.screen().cursor_position();
            self.term.process(std::slice::from_ref(&b));
            self.links.after = self.term.screen().cursor_position();
            self.links.region = self.term.screen().scroll_region();
            self.decoder.advance(&mut self.links, b);
        }
    }
    pub(super) fn link(&self, row: u16, col: u16) -> Option<(usize, usize, String)> {
        let cells = self.links.rows.get(usize::from(row))?;
        let col = usize::from(col);
        let url = cells.get(col)?.as_ref()?;
        let (mut start, mut end) = (col, col + 1);
        while start > 0 && cells[start - 1].as_ref() == Some(url) {
            start -= 1;
        }
        while cells.get(end).and_then(Option::as_ref) == Some(url) {
            end += 1;
        }
        Some((start, end, url.to_string()))
    }
}

impl Links {
    fn clear(&mut self) {
        self.rows.iter_mut().for_each(Vec::clear);
    }

    fn scroll(&mut self) {
        let (top, bottom) = self.region;
        if self.before.0 == bottom {
            if let Some(mut row) = self.rows.remove(top.into()) {
                row.clear();
                self.rows.insert(bottom.into(), row);
            }
        }
    }
}
impl vte::Perform for Links {
    fn osc_dispatch(&mut self, params: &[&[u8]], _: bool) {
        if params.first() == Some(&b"8".as_slice()) {
            self.active = None;
            // vte bounds OSC at 16 parameters and 1024 bytes. Reject
            // potentially truncated targets rather than opening a prefix.
            if (3..16).contains(&params.len())
                && params.iter().map(|p| p.len()).sum::<usize>() < 1024
            {
                let raw = params[2..].join(&b';');
                if let Ok(url) = std::str::from_utf8(&raw) {
                    if !url.is_empty() {
                        self.active = Some(Arc::from(url));
                    }
                }
            }
        }
    }
    fn print(&mut self, ch: char) {
        let (row, end) = self.after;
        if row == self.before.0 && end <= self.before.1 && ch.width() != Some(0) {
            self.scroll();
        }
        let start = if row == self.before.0 && end >= self.before.1 {
            self.before.1
        } else {
            0
        };
        let cells = &mut self.rows[usize::from(row)];
        if self.active.is_some() && cells.len() < usize::from(end) {
            cells.resize(usize::from(end), None);
        }
        let end = cells.len().min(usize::from(end));
        if usize::from(start) < end {
            cells[usize::from(start)..end].fill(self.active.clone());
        }
    }
    fn execute(&mut self, b: u8) {
        if (10..=12).contains(&b) && self.before.0 == self.after.0 {
            self.scroll();
        }
    }
    fn esc_dispatch(&mut self, _: &[u8], _: bool, b: u8) {
        if matches!(b, b'c' | b'M') {
            self.clear();
            self.active = None;
        }
    }
    fn csi_dispatch(&mut self, params: &vte::Params, inter: &[u8], _: bool, c: char) {
        let (row, col) = self.before;
        let n = params.iter().next().map_or(0, |p| p[0]);
        match c {
            'K' | 'J' => {
                if c == 'J' {
                    for (r, cells) in self.rows.iter_mut().enumerate() {
                        if (n == 0 && r > row.into()) || (n == 1 && r < row.into()) || n >= 2 {
                            cells.clear();
                        }
                    }
                }
                let cells = &mut self.rows[usize::from(row)];
                match n {
                    0 => cells.truncate(col.into()),
                    1 => {
                        let end = cells.len().min(usize::from(col) + 1);
                        cells[..end].fill(None);
                    }
                    _ => cells.clear(),
                }
            }
            'X' => {
                let cells = &mut self.rows[usize::from(row)];
                let end = cells.len().min(usize::from(col.saturating_add(n.max(1))));
                if end > col.into() {
                    cells[usize::from(col)..end].fill(None);
                }
            }
            '@' | 'P' => self.rows[usize::from(row)].clear(),
            'L' | 'M' | 'S' | 'T' => self.clear(),
            'h' | 'l'
                if inter == b"?" && params.iter().any(|p| matches!(p[0], 47 | 1047 | 1049)) =>
            {
                self.clear();
                self.active = None;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn terminal_operations_are_limited_to_the_grid() {
        for op in ['@', 'L', 'T'] {
            let contents = |count| {
                let mut p = Parser::new(4, 10);
                p.process(
                    format!("abc界def\r\nsecond\r\nthird\x1b[1;5H\x1b[{count}{op}").as_bytes(),
                );
                p.screen().contents()
            };
            assert_eq!(contents(u16::MAX), contents(10));
        }
    }

    #[test]
    fn shrink_across_wide_character_then_erase_last_cell() {
        for alternate in [false, true] {
            let mut parser = Parser::new(5, 115);
            if alternate {
                parser.process(b"\x1b[?1049h");
            }
            parser.process("\x1b[1;113Ha界".as_bytes());
            assert!(parser.screen().cell(0, 113).unwrap().is_wide());
            parser.set_size(5, 114);
            parser.process(b"\x1b[1;114H\x1b[K");
            assert_eq!(parser.screen().contents(), format!("{}a", " ".repeat(112)));
        }
    }

    #[test]
    fn osc_labels_survive_split_input_wrap_and_scroll() {
        let mut p = Parser::new(2, 6);
        for byte in "\x1b]8;id=1;https://example.org/a;b\x1b\\台abcdZ\x1b]8;;\x07!".as_bytes() {
            p.process(&[*byte]);
        }
        assert_eq!(p.link(0, 1), Some((0, 6, "https://example.org/a;b".into())));
        assert!(p.link(1, 0).is_some());
        assert!(p.link(1, 1).is_none());
        p.process(b"\r\n");
        assert!(p.link(0, 0).is_some());
        assert!(p.link(0, 1).is_none());
    }
    #[test]
    fn stale_links_removed_on_redraw_erase_and_resize() {
        let mut p = Parser::new(3, 20);
        p.process(b"\x1b]8;;./gallery.html\x07gallery\x1b]8;;\x1b\\\rX");
        assert!(p.link(0, 0).is_none());
        assert!(p.link(0, 1).is_some());
        p.process(b"\x1b[K");
        assert!(p.link(0, 1).is_none());
        p.process(b"\x1b]8;;./path\x07test\x1b]8;;\x07");
        p.set_size(4, 40);
        assert!(p.link(0, 2).is_none());
    }

    #[test]
    fn partial_scroll_preserves_fixed_links() {
        let mut p = Parser::new(4, 20);
        p.process(
            b"heading\x1b[2;1H\x1b]8;;https://example.org\x07link\x1b]8;;\x07\x1b[2;4r\x1b[4;1H\n",
        );
        assert_eq!(p.link(0, 0), None);
        assert_eq!(p.link(1, 0), None);
        p.process(b"\x1b[2;3r\x1b[4;1H\x1b]8;;https://fixed.org\x07fixed\x1b]8;;\x07\x1b[3;1H\n");
        assert_eq!(p.link(3, 0).unwrap().2, "https://fixed.org");
    }
}
