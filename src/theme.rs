use super::egui::{self, pos2, vec2, Color32 as Color, Rect, Response, Stroke, Ui};

pub(crate) const BG: Color = Color::from_rgb(17, 20, 24);
pub(crate) const CARD: Color = Color::from_rgb(23, 27, 33);
pub(crate) const EDGE: Color = Color::from_rgb(43, 48, 56);
// Input borders need more contrast than decorative edges.
pub(crate) const INPUT_EDGE: Color = Color::from_rgb(104, 114, 129);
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

pub(crate) fn text_input(ui: &mut Ui, edit: egui::TextEdit<'_>) -> Response {
    let before = ui.visuals().widgets.clone();
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.bg_stroke.color = INPUT_EDGE;
    widgets.hovered.bg_stroke.color = INPUT_EDGE;
    let response = ui.add(edit);
    ui.visuals_mut().widgets = before;
    response
}

// One line of text that ends with "…" when it does not fit.
pub(crate) fn shortened(
    painter: &egui::Painter,
    text: &str,
    size: f32,
    color: Color,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        egui::FontId::proportional(size),
        color,
    );
    job.wrap.max_width = width.max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    painter.layout_job(job)
}

/// Keep both ends of a session title identifiable. A single truncated
/// label otherwise lets a long first field hide the entire second field.
pub(crate) struct SessionTitle<'a> {
    pub host: &'a str,
    pub session: &'a str,
    pub session_first: bool,
    pub protected: bool,
}

impl SessionTitle<'_> {
    pub fn full(&self) -> String {
        let lock = if self.protected {
            "🔒 Protected · "
        } else {
            ""
        };
        format!("{lock}{} / {}", self.host, self.session)
    }

    pub fn fit(&self, ui: &Ui, prefix: &str) -> String {
        let (first, second) = if self.session_first {
            (self.session, self.host)
        } else {
            (self.host, self.session)
        };
        let size = egui::TextStyle::Body.resolve(ui.style()).size;
        let measure = |s: &str, limit| shortened(ui.painter(), s, size, INK, limit);
        let width = ui.available_width() - measure(prefix, f32::INFINITY).size().x;
        let lock = if !self.protected {
            ""
        } else if width >= 15. * size {
            "🔒 Protected · "
        } else {
            "🔒 "
        };
        let fixed = measure(&format!("{lock} / "), f32::INFINITY).size().x;
        let budget = (width - fixed - 2.).max(1.);
        // Give unused space back to the leading field when the other is short.
        let reserved = measure(second, budget * 0.5).size().x;
        let leading = measure(first, budget - reserved);
        let leading = leading
            .rows
            .first()
            .map(|row| row.text())
            .unwrap_or_default();
        format!("{prefix}{lock}{leading} / {second}")
    }
}

pub(crate) fn window_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/muxroost.png"))
        .expect("invalid embedded MuxRoost icon")
}

pub(crate) fn mark(ui: &mut Ui) {
    let id = egui::Id::new("muxroost-shell-owl");
    let texture = ui
        .ctx()
        .data(|data| data.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/shell-owl.png"))
                .expect("invalid embedded Shell Owl mark");
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [icon.width as usize, icon.height as usize],
                &icon.rgba,
            );
            let texture = ui
                .ctx()
                .load_texture("Shell Owl", image, egui::TextureOptions::LINEAR);
            ui.ctx()
                .data_mut(|data| data.insert_temp(id, texture.clone()));
            texture
        });
    ui.image((texture.id(), vec2(34., 34.)));
}

pub(crate) fn toolbar_spacing(ui: &mut Ui) {
    let spacing = ui.spacing_mut();
    spacing.interact_size.y = 28.;
    spacing.button_padding = vec2(6., 2.);
    spacing.item_spacing = vec2(3., 2.);
}

pub(crate) enum ToolIcon {
    Dashboard,
    Single,
    Back,
    Previous,
    Next,
    Settings,
    Sidebar(bool),
    Expand,
    Minimize,
    Pin(bool),
    Find,
    Selection,
    Screen,
    Paste,
}

pub(crate) fn tool_button(ui: &mut Ui, icon: ToolIcon, label: &str, enabled: bool) -> Response {
    toolbar_button(ui, icon, label, enabled, None)
}

pub(crate) fn toolbar_button(
    ui: &mut Ui,
    icon: ToolIcon,
    label: &str,
    enabled: bool,
    caption: Option<&str>,
) -> Response {
    let selected = matches!(icon, ToolIcon::Pin(true) | ToolIcon::Sidebar(true));
    let caption = caption.map(|text| {
        ui.painter().layout_no_wrap(
            text.to_owned(),
            egui::TextStyle::Button.resolve(ui.style()),
            INK,
        )
    });
    let width = 28. + caption.as_ref().map_or(0., |text| text.size().x + 8.);
    let response = ui
        .add_enabled(
            enabled,
            egui::Button::new("")
                .frame(false)
                .min_size(vec2(width, 28.)),
        )
        .on_hover_text(label)
        .on_disabled_hover_text(label);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, response.enabled(), label)
    });
    let painter = ui
        .painter()
        .with_clip_rect(ui.clip_rect().intersect(response.rect));
    let highlighted = response.hovered() || response.has_focus();
    if selected || highlighted {
        painter.rect_filled(
            response.rect,
            5,
            if selected {
                Color::from_rgb(32, 57, 51)
            } else {
                EDGE
            },
        );
    }
    let color = if !response.enabled() {
        DIM.gamma_multiply(0.42)
    } else if selected {
        MINT
    } else if highlighted {
        INK
    } else {
        Color::from_rgb(193, 203, 215)
    };
    let pen = Stroke::new(1.5_f32, color);
    let mut center = response.rect.center();
    if let Some(text) = caption {
        center.x = response.rect.left() + 14.;
        painter.galley_with_override_text_color(
            center + vec2(14., -text.size().y / 2.),
            text,
            color,
        );
    }
    let at = |x, y| center + vec2(x - 8., y - 8.);
    let line = |points: &[(f32, f32)]| {
        painter.add(egui::Shape::line(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            pen,
        ));
    };
    let outline = |x, y, w, h| {
        painter.rect_stroke(
            Rect::from_min_size(at(x, y), vec2(w, h)),
            1.5,
            pen,
            egui::StrokeKind::Middle,
        );
    };
    match icon {
        ToolIcon::Dashboard => {
            for y in [1., 9.] {
                for x in [1., 9.] {
                    outline(x, y, 5.5, 5.5);
                }
            }
        }
        ToolIcon::Single => outline(1., 2., 14., 12.),
        ToolIcon::Sidebar(_) => {
            outline(1., 2., 14., 12.);
            line(&[(6., 2.), (6., 14.)]);
        }
        ToolIcon::Settings => {
            for (y, x) in [(3., 5.), (8., 11.), (13., 5.)] {
                line(&[(1., y), (x - 2., y)]);
                line(&[(x + 2., y), (15., y)]);
                painter.circle_stroke(at(x, y), 2., pen);
            }
        }
        ToolIcon::Previous => line(&[(11., 2.), (5., 8.), (11., 14.)]),
        ToolIcon::Next => line(&[(5., 2.), (11., 8.), (5., 14.)]),
        ToolIcon::Back => {
            line(&[(7., 2.), (1., 8.), (7., 14.)]);
            line(&[(1., 8.), (15., 8.)]);
        }
        ToolIcon::Minimize => line(&[(2., 12.), (14., 12.)]),
        ToolIcon::Expand => {
            line(&[(9., 1.), (15., 1.), (15., 7.)]);
            line(&[(1., 9.), (1., 15.), (7., 15.)]);
            line(&[(15., 1.), (1., 15.)]);
        }
        ToolIcon::Pin(_) => {
            line(&[(4., 2.), (12., 2.)]);
            line(&[
                (5., 2.),
                (5., 7.),
                (2., 10.),
                (14., 10.),
                (11., 7.),
                (11., 2.),
            ]);
            line(&[(8., 10.), (8., 16.)]);
        }
        ToolIcon::Find => {
            painter.circle_stroke(at(6.5, 6.5), 5., pen);
            line(&[(10., 10.), (15., 15.)]);
        }
        ToolIcon::Selection => {
            line(&[(4., 10.), (1., 10.), (1., 1.), (10., 1.), (10., 4.)]);
            outline(6., 6., 9., 9.);
        }
        ToolIcon::Screen => {
            outline(1., 2., 14., 10.);
            line(&[(8., 12.), (8., 15.)]);
            line(&[(4., 15.), (12., 15.)]);
        }
        ToolIcon::Paste => {
            line(&[
                (5., 3.),
                (2., 3.),
                (2., 15.),
                (14., 15.),
                (14., 3.),
                (11., 3.),
            ]);
            outline(5., 1., 6., 4.);
            line(&[(5., 8.), (11., 8.)]);
            line(&[(5., 11.), (10., 11.)]);
        }
    }
    response
}

pub(crate) enum Icon {
    Hosts,
    Minimize,
    Mini,
}

pub(crate) fn icon_button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let size = ui.spacing().interact_size.y.min(36.);
    let response = ui
        .add(egui::Button::new("").min_size(vec2(size, size)))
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
    fn shell_owl_assets_decode_and_render() {
        let icon = window_icon();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba[3], 0);
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                mark(ui);
                mark(ui);
            });
        });
    }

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
