//! Small controls shared by the parts of the window.

use std::sync::Arc;

use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Align2, Button, Color32, CursorIcon, FontId, Galley, Image, Pos2, Rect, Response, RichText, Role, Sense, Stroke,
    StrokeKind, TextureHandle, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use super::theme::*;

/// Up to `rows` lines that end with an ellipsis when the text does not fit.
pub fn lines(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32, rows: usize) -> Arc<Galley> {
    let mut job = LayoutJob::simple(text.to_owned(), font, color, width.max(1.0));
    job.wrap = TextWrapping { max_rows: rows, overflow_character: Some('…'), ..job.wrap };
    ui.painter().layout_job(job)
}

/// Paints a line with its left end at `pos`, centred on it vertically. Returns its width.
pub fn paint_line(ui: &Ui, pos: Pos2, galley: Arc<Galley>) -> f32 {
    let size = galley.size();
    ui.painter().galley(pos2(pos.x, pos.y - size.y / 2.0), galley, TEXT);
    size.x
}

pub fn primary(ui: &mut Ui, enabled: bool, text: &str) -> Response {
    let button = Button::new(RichText::new(text).font(semibold(15.0)).color(ON_ACCENT))
        .fill(ACCENT)
        .stroke(Stroke::NONE)
        .min_size(vec2(0.0, 36.0));
    ui.add_enabled(enabled, button)
}

pub fn secondary(ui: &mut Ui, text: &str) -> Response {
    ui.add(Button::new(text).min_size(vec2(0.0, 36.0)))
}

/// A square button with a glyph; `label` is the tooltip and the accessible name.
pub fn icon_button(ui: &mut Ui, glyph: &str, label: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let visuals = ui.style().interact(&response);
    ui.painter().rect(rect, 7.0, visuals.bg_fill, visuals.bg_stroke, StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, icons(15.0), visuals.fg_stroke.color);
    response.on_hover_text(label)
}

/// A filter button with a count.
pub fn chip(ui: &mut Ui, name: &str, count: usize, selected: bool) -> Response {
    let ink = if selected { ON_ACCENT } else { TEXT };
    let number_ink = if selected { ON_ACCENT } else { DIM };
    let name_text = ui.painter().layout_no_wrap(name.to_owned(), text(14.0), ink);
    let number = ui.painter().layout_no_wrap(count.to_string(), semibold(14.0), number_ink);
    let width = name_text.size().x + number.size().x + 27.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
    let label = format!("{name} {count}");
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, &label));
    let (fill, border) = match (selected, response.hovered()) {
        (true, _) => (ACCENT, ACCENT),
        (false, true) => (CONTROL, BORDER),
        (false, false) => (CARD, BORDER),
    };
    ui.painter().rect(rect, 14.0, fill, Stroke::new(1.0, border), StrokeKind::Inside);
    let left = rect.left() + 10.0;
    let end = left + paint_line(ui, pos2(left, rect.center().y), name_text);
    paint_line(ui, pos2(end + 7.0, rect.center().y), number);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Fills the whole box with the picture and cuts off what sticks out.
pub fn cover(ui: &Ui, rect: Rect, radius: u8, texture: Option<&TextureHandle>) {
    ui.painter().rect_filled(rect, radius, CARD_HI);
    let Some(texture) = texture else { return };
    let size = texture.size_vec2();
    let scale = (rect.width() / size.x).max(rect.height() / size.y);
    let shown = rect.size() / (size * scale);
    let uv = Rect::from_center_size(pos2(0.5, 0.5), shown);
    Image::from_texture(texture).uv(uv).corner_radius(radius).paint_at(ui, rect);
}

/// The point of a mark on a picture.
pub fn paint_mark(ui: &Ui, center: Pos2, number: usize, hot: bool) {
    let radius = if hot { 14.0 } else { 12.0 };
    let painter = ui.painter();
    painter.circle(center, radius + 1.5, Color32::TRANSPARENT, Stroke::new(3.0, Color32::from_black_alpha(170)));
    painter.circle(center, radius, alpha(ACCENT, 0.25), Stroke::new(2.5, ACCENT));
    painter.circle_filled(center, 2.0, ACCENT);
    let tag = center + vec2(radius + 8.0, -radius);
    let text = painter.layout_no_wrap(number.to_string(), semibold(13.0), ON_ACCENT);
    let back = Rect::from_center_size(tag, text.size() + vec2(8.0, 0.0));
    painter.rect_filled(back, 6.0, ACCENT);
    painter.galley(back.center() - text.size() / 2.0, text, ON_ACCENT);
}
