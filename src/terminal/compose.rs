use super::style::{underline, Fonts, Style};
use eframe::egui::{self, ImeEvent, Painter, Rect};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

// Track the text being composed. Returns text only when the user commits it.
pub(super) fn update(composing: &mut String, event: ImeEvent) -> Option<String> {
    match event {
        ImeEvent::Preedit(text) => {
            *composing = text.chars().filter(|c| !c.is_control()).collect();
            None
        }
        ImeEvent::Commit(text) => {
            composing.clear();
            (!text.is_empty()).then_some(text)
        }
        ImeEvent::Enabled | ImeEvent::Disabled => {
            composing.clear();
            None
        }
    }
}

// Tell the input method to forget its text too. Otherwise it could continue
// the same composition in the next terminal.
pub(super) fn cancel() {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn mux_discard_marked_text();
        }
        // SAFETY: takes no arguments and does nothing off the main thread.
        unsafe { mux_discard_marked_text() };
    }
}

// Start at the cursor, but keep the end of the text inside the terminal.
pub(super) fn position(text: &str, cursor: u16, cols: u16) -> u16 {
    let width = text.width().max(1).min(usize::from(cols)) as u16;
    cursor.min(cols - width)
}

pub(super) fn draw(painter: &Painter, fonts: &Fonts, cell: Rect, text: &str) {
    if text.is_empty() {
        return;
    }
    let size = cell.size();
    let width = text.width() as f32 * size.x;
    let area = Rect::from_min_size(cell.min, egui::vec2(width, size.y));
    painter.rect_filled(area, 0, crate::theme::EDGE);
    let style = Style {
        fg: crate::theme::INK,
        ..Style::PLAIN
    };
    let mut at = cell.min;
    for c in text.chars() {
        fonts.draw(painter, at, c.encode_utf8(&mut [0; 4]), style);
        at.x += c.width().unwrap_or(0) as f32 * size.x;
    }
    underline(painter, cell.min, width, size.y, style.fg);
}
