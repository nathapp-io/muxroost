use eframe::egui::{self, Color32, FontId, Painter, Pos2, Stroke};

// How one terminal cell is drawn.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Style {
    pub fg: Color32,
    pub bg: Color32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

impl Style {
    pub(super) const PLAIN: Self = Self {
        fg: Color32::LIGHT_GRAY,
        bg: Color32::TRANSPARENT,
        bold: false,
        italic: false,
        underline: false,
    };

    pub(super) fn of(cell: &vt100::Cell) -> Self {
        let mut fg = super::color(cell.fgcolor(), Self::PLAIN.fg);
        let mut bg = super::color(cell.bgcolor(), Self::PLAIN.bg);
        if cell.dim() {
            let behind = if bg == Color32::TRANSPARENT {
                crate::theme::BG
            } else {
                bg
            };
            fg = fg.lerp_to_gamma(behind, 0.4);
        }
        if cell.inverse() {
            if bg == Color32::TRANSPARENT {
                bg = Color32::BLACK;
            }
            std::mem::swap(&mut fg, &mut bg);
        }
        Self {
            fg,
            bg,
            bold: cell.bold(),
            italic: cell.italic(),
            underline: cell.underline(),
        }
    }

    // Cells that share this can be laid out as one piece of text.
    pub(super) fn text(self) -> (Color32, bool, bool) {
        (self.fg, self.bold, self.italic)
    }
}

pub(super) struct Fonts {
    pub regular: FontId,
    pub bold: FontId,
    // A bold face with other advances is placed one cell at a time.
    pub bold_fits: bool,
}

impl Fonts {
    pub(super) fn new(ctx: &egui::Context, size: f32) -> Self {
        let regular = FontId::monospace(size);
        let bold = FontId::new(size, crate::fonts::bold_family(ctx));
        let bold_fits = ctx
            .fonts(|f| (f.glyph_width(&regular, 'M') - f.glyph_width(&bold, 'M')).abs() * 80. < 1.);
        Self {
            regular,
            bold,
            bold_fits,
        }
    }

    pub(super) fn draw(&self, painter: &Painter, at: Pos2, text: &str, style: Style) {
        let font = if style.bold {
            &self.bold
        } else {
            &self.regular
        };
        if !style.italic {
            painter.text(at, egui::Align2::LEFT_TOP, text, font.clone(), style.fg);
            return;
        }
        let format = egui::TextFormat {
            font_id: font.clone(),
            color: style.fg,
            italics: true,
            ..Default::default()
        };
        let job = egui::text::LayoutJob::single_section(text.to_owned(), format);
        let galley = painter.layout_job(job);
        painter.galley(at, galley, style.fg);
    }
}

pub(super) fn underline(painter: &Painter, from: Pos2, width: f32, height: f32, color: Color32) {
    let y = from.y + height - 1.5;
    painter.hline(from.x..=from.x + width, y, Stroke::new(1_f32, color));
}
