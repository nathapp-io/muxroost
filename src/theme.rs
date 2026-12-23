use super::egui::{self, pos2, vec2, Color32 as Color, Rect, Response, Stroke, Ui};

pub(crate) const BG: Color = Color::from_rgb(17, 20, 24);
pub(crate) const CARD: Color = Color::from_rgb(23, 27, 33);
pub(crate) const EDGE: Color = Color::from_rgb(43, 48, 56);
pub(crate) const INK: Color = Color::from_rgb(239, 244, 250);
pub(crate) const DIM: Color = Color::from_rgb(161, 172, 187);
pub(crate) const MINT: Color = Color::from_rgb(102, 227, 190);
pub(crate) const GOLD: Color = Color::from_rgb(255, 193, 109);
pub(crate) const RED: Color = Color::from_rgb(255, 145, 151);

pub(crate) fn sidebar(width: f32) -> Option<f32> {
    if width <= 940. {
        None
    } else if width <= 1100. {
        Some(195.)
    } else {
        Some(222.)
    }
}

pub(crate) fn install(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = CARD;
    visuals.extreme_bg_color = BG;
    visuals.window_stroke = Stroke::new(1_f32, EDGE);
    visuals.window_corner_radius = egui::CornerRadius::same(7);
    visuals.menu_corner_radius = egui::CornerRadius::same(7);
    visuals.selection.bg_fill = Color::from_rgb(32, 57, 51);
    visuals.selection.stroke = Stroke::new(1_f32, MINT);
    visuals.widgets.noninteractive.fg_stroke.color = INK;
    visuals.widgets.noninteractive.bg_stroke.color = EDGE;
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = egui::CornerRadius::same(7);
        widget.fg_stroke.color = INK;
        widget.bg_stroke = Stroke::new(1_f32, EDGE);
    }
    visuals.widgets.inactive.weak_bg_fill = Color::from_rgb(29, 34, 41);
    visuals.widgets.inactive.bg_fill = Color::from_rgb(29, 34, 41);
    visuals.widgets.hovered.weak_bg_fill = Color::from_rgb(43, 48, 56);
    visuals.widgets.hovered.bg_fill = Color::from_rgb(43, 48, 56);
    visuals.widgets.active.weak_bg_fill = Color::from_rgb(32, 57, 51);
    visuals.widgets.active.bg_fill = Color::from_rgb(32, 57, 51);
    visuals.widgets.active.bg_stroke = Stroke::new(2_f32, MINT);
    visuals.widgets.open.bg_stroke = Stroke::new(1_f32, MINT);
    ctx.set_visuals(visuals);
    ctx.style_mut(|style| {
        style.spacing.item_spacing = vec2(8., 8.);
        style.spacing.button_padding = vec2(10., 6.);
        style.spacing.interact_size.y = 36.;
        style
            .text_styles
            .insert(egui::TextStyle::Heading, egui::FontId::proportional(24.));
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(14.));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(14.));
        style
            .text_styles
            .insert(egui::TextStyle::Small, egui::FontId::proportional(12.));
    });
}

/// Reproduce the geometry of assets/muxroost.svg with scalable egui shapes.
pub(crate) fn mark(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(34., 34.), egui::Sense::hover());
    let painter = ui.painter();
    let scale = rect.width() / 128.;
    let point = |x: f32, y: f32| rect.min + vec2(x, y) * scale;
    let line = |a, b, stroke| painter.line_segment([a, b], stroke);
    painter.rect_filled(rect, 7, Color::from_rgb(12, 18, 29));
    let terminal = Rect::from_min_max(point(16., 22.), point(112., 106.));
    let outline = Stroke::new(5. * scale, Color::from_rgb(103, 225, 196));
    painter.rect_filled(terminal, 3, Color::from_rgb(25, 36, 53));
    painter.rect_stroke(terminal, 3, outline, egui::StrokeKind::Middle);
    line(point(17., 42.), point(111., 42.), outline);
    line(point(75., 43.), point(75., 105.), outline);
    line(point(77., 74.), point(110., 74.), outline);
    let prompt = Stroke::new(6. * scale, Color::from_rgb(236, 243, 252));
    painter.add(egui::Shape::line(
        vec![point(31., 58.), point(44., 71.), point(31., 84.)],
        prompt,
    ));
    line(point(48., 85.), point(61., 85.), prompt);
    painter.circle_filled(point(29., 32.), 3. * scale, Color::from_rgb(255, 197, 110));
}

pub(crate) enum Icon {
    Hosts,
    Minimize,
    Mini,
}

pub(crate) fn icon_button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let response = ui
        .add(egui::Button::new("").min_size(vec2(36., 36.)))
        .on_hover_text(label);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });

    let rect = Rect::from_center_size(response.rect.center(), vec2(17., 17.));
    let at = |x, y| pos2(rect.left() + x, rect.top() + y);
    let stroke = Stroke::new(1.5_f32, ui.style().interact(&response).fg_stroke.color);
    let painter = ui.painter();
    match icon {
        Icon::Hosts => {
            for y in [3., 8.5, 14.] {
                painter.line_segment([at(1., y), at(16., y)], stroke);
            }
        }
        Icon::Minimize => {
            painter.line_segment([at(2., 13.), at(15., 13.)], stroke);
        }
        Icon::Mini => {
            painter.rect_stroke(rect.shrink(1.), 2, stroke, egui::StrokeKind::Inside);
            painter.rect_filled(
                Rect::from_min_max(at(8., 9.), at(14., 14.)),
                1,
                stroke.color,
            );
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_breakpoints() {
        assert_eq!(sidebar(1101.), Some(222.));
        assert_eq!(sidebar(1100.), Some(195.));
        assert_eq!(sidebar(940.), None);
        assert_eq!(sidebar(400.), None);
        assert_eq!(sidebar(940.1), Some(195.));
        assert_eq!(sidebar(1100.1), Some(222.));
    }
}
