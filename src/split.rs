use crate::theme::{EDGE, MINT};
use eframe::egui::{self, pos2, vec2, CursorIcon, Rect, Sense, Stroke, Ui};

pub(crate) const HEADER: f32 = 36.;
pub(crate) const ROW: f32 = 54.;
const DIVIDER: f32 = 12.;
// Room for the header and two rows, and for the preview controls and a few lines.
const MIN_LIST: f32 = HEADER + 2. * ROW;
const MIN_PREVIEW: f32 = 230.;
const MIN_LIST_WIDTH: f32 = 440.;
const MIN_PREVIEW_WIDTH: f32 = 440.;
const SIDE_BY_SIDE: f32 = 1100.;

pub(crate) struct Areas {
    pub list: Rect,
    pub preview: Rect,
    pub beside: bool,
}

struct Layout {
    areas: Areas,
    divider: Rect,
    // Smallest and largest list the user can choose now, and its current size.
    range: (f32, f32),
    list: f32,
}

// The preview controls take more rows in a very narrow window.
fn min_preview(width: f32) -> f32 {
    if width < 340. {
        MIN_PREVIEW + 60.
    } else {
        MIN_PREVIEW
    }
}

fn beside(width: f32) -> bool {
    width >= SIDE_BY_SIDE
}

// `share` holds the list's part of the space, stacked and side by side.
fn layout(area: Rect, rows: usize, share: [f32; 2]) -> Layout {
    let beside = beside(area.width());
    let mut list = area;
    let mut divider = area;
    let mut preview = area;
    let (range, size);
    if beside {
        range = (MIN_LIST_WIDTH, area.width() - DIVIDER - MIN_PREVIEW_WIDTH);
        size = (area.width() * share[1]).clamp(range.0, range.1);
        list.max.x = area.left() + size;
        divider.min.x = list.right();
        divider.max.x = divider.left() + DIVIDER;
        preview.min.x = divider.right();
    } else {
        // A short list leaves its unused space to the preview.
        let content = HEADER + ROW * rows as f32;
        let least = MIN_LIST.min(content);
        let most = (area.height() - DIVIDER - min_preview(area.width()))
            .min(content)
            .max(least);
        range = (least, most);
        size = (area.height() * share[0]).clamp(least, most);
        list.max.y = area.top() + size;
        divider.min.y = list.bottom();
        divider.max.y = divider.top() + DIVIDER;
        preview.min.y = divider.bottom();
    }
    Layout {
        areas: Areas {
            list,
            preview,
            beside,
        },
        divider,
        range,
        list: size,
    }
}

// Reserve the rest of the page and let the user move the line between the
// list and the preview. `page` is the visible height of the scrolling page.
pub(crate) fn show(ui: &mut Ui, page: f32, rows: usize, share: &mut [f32; 2]) -> Areas {
    let used = ui.cursor().top() - ui.min_rect().top();
    let width = ui.available_width();
    let least = if beside(width) {
        MIN_LIST.max(MIN_PREVIEW)
    } else {
        MIN_LIST + DIVIDER + min_preview(width)
    };
    let height = (page - used - 1.).max(least);
    let area = Rect::from_min_size(ui.cursor().min, vec2(width, height));
    ui.allocate_rect(area, Sense::hover());

    let current = layout(area, rows, *share);
    let index = usize::from(current.areas.beside);
    let movable = current.range.1 - current.range.0 >= 1.;
    let sense = if movable {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let label = "Drag to resize the preview. Double-click to reset.";
    let mut response = ui.interact(current.divider, ui.id().with("split"), sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, movable, label));
    if movable {
        response = response.on_hover_cursor(if current.areas.beside {
            CursorIcon::ResizeHorizontal
        } else {
            CursorIcon::ResizeVertical
        });
    }
    if response.double_clicked() {
        share[index] = crate::Preferences::default().split[index];
    } else if response.dragged() {
        if let Some(pos) = response.interact_pointer_pos() {
            let (at, total) = if current.areas.beside {
                (pos.x - area.left(), area.width())
            } else {
                (pos.y - area.top(), area.height())
            };
            let size = (at - DIVIDER / 2.).clamp(current.range.0, current.range.1);
            // Save only a size that moved the line on screen.
            if (size - current.list).abs() >= 0.5 {
                share[index] = (size / total).clamp(0.1, 0.9);
            }
        }
    }
    let Layout {
        areas: next,
        divider,
        ..
    } = layout(area, rows, *share);
    let active = movable && (response.hovered() || response.dragged());
    let stroke = if active {
        Stroke::new(2_f32, MINT)
    } else {
        Stroke::new(1_f32, EDGE)
    };
    let center = divider.center();
    if next.beside {
        ui.painter().vline(center.x, divider.y_range(), stroke);
    } else {
        ui.painter().hline(divider.x_range(), center.y, stroke);
    }
    if movable {
        // A short grip shows that the line can move.
        let grip = if next.beside {
            vec2(0., 14.)
        } else {
            vec2(14., 0.)
        };
        ui.painter().line_segment(
            [
                pos2(center.x, center.y) - grip,
                pos2(center.x, center.y) + grip,
            ],
            Stroke::new(3_f32, if active { MINT } else { crate::theme::DIM }),
        );
    }
    next
}

pub(crate) fn child(ui: &mut Ui, salt: &str, rect: Rect) -> Ui {
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(salt).max_rect(rect));
    child.set_clip_rect(ui.clip_rect().intersect(rect));
    child
}
