//! The left side: which bugs there are, and whether the game is connected.

use eframe::egui::{
    Align, Align2, Color32, ComboBox, CursorIcon, Id, Layout, Rect, RichText, Role, ScrollArea, Sense, StrokeKind, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};

use super::theme::*;
use super::widgets::{chip, cover, icon_button, lines, paint_line, primary};
use super::{App, Filter};
use crate::engine::Link;
use crate::store::{Report, Status};
use crate::text::{MONTHS, plural};

const CARD_HEIGHT: f32 = 88.0;
const THUMB: Vec2 = vec2(128.0, 72.0);
/// Large enough to stay sharp on a dense display.
pub const THUMB_SIDE: u32 = 384;

pub fn show(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Помилки").font(semibold(24.0)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, icon::SETTINGS, "Налаштування").clicked() {
                app.preferences = Some(Default::default());
            }
            if icon_button(ui, icon::ADD, "Додати знімок із файлу").clicked() {
                app.choose_reports(ui.ctx());
            }
        });
    });
    filters(app, ui);

    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        game(app, ui);
        export(app, ui);
        ui.with_layout(Layout::top_down(Align::Min), |ui| cards(app, ui));
    });
}

fn filters(app: &mut App, ui: &mut Ui) {
    let mut worlds: Vec<(String, String)> = Vec::new();
    for world in app.reports.iter().filter_map(|r| r.world.as_ref()) {
        if !worlds.iter().any(|(id, _)| *id == world.id) {
            worlds.push((world.id.clone(), world.name.clone()));
        }
    }
    if worlds.len() > 1 {
        let name = |id: &Option<String>| {
            let known = worlds.iter().find(|(known, _)| Some(known) == id.as_ref());
            known.map_or("Усі світи".to_owned(), |(_, name)| name.clone())
        };
        let combo = ComboBox::from_id_salt("world").width(ui.available_width()).truncate();
        let combo = combo.selected_text(name(&app.world)).show_ui(ui, |ui| {
            for id in std::iter::once(None).chain(worlds.iter().map(|(id, _)| Some(id.clone()))) {
                let text = name(&id);
                ui.selectable_value(&mut app.world, id, text);
            }
        });
        ui.ctx().accesskit_node_builder(combo.response.id, |node| node.set_label("Світ"));
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (name, filter) in [("Відкриті", Filter::Open), ("Виправлені", Filter::Fixed), ("Усі", Filter::All)]
        {
            let count = app.of_world().filter(|r| filter.takes(r.status)).count();
            if chip(ui, name, count, app.filter == filter).clicked() {
                app.filter = filter;
            }
        }
    });
}

fn cards(app: &mut App, ui: &mut Ui) {
    let shown: Vec<Report> = app.shown().cloned().collect();
    if shown.is_empty() {
        ui.add_space(26.0);
        let text = match app.filter {
            _ if app.reports.is_empty() => "Тут з'являться знайдені помилки.",
            Filter::Open => "Відкритих помилок немає.",
            Filter::Fixed => "Виправлених помилок ще немає.",
            Filter::All => "Помилок немає.",
        };
        ui.label(RichText::new(text).color(FAINT));
        return;
    }
    ui.spacing_mut().item_spacing.y = 4.0;
    let mut area = ScrollArea::vertical().auto_shrink(false);
    if std::mem::take(&mut app.reveal)
        && let Some(row) = shown.iter().position(|r| Some(r.number) == app.selected)
    {
        let top = row as f32 * (CARD_HEIGHT + 4.0);
        area = area.vertical_scroll_offset((top - ui.available_height() / 3.0).max(0.0));
    }
    area.show_rows(ui, CARD_HEIGHT, shown.len(), |ui, rows| {
        for report in &shown[rows] {
            card(app, ui, report);
        }
    });
}

fn card(app: &mut App, ui: &mut Ui, report: &Report) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, CARD_HEIGHT), Sense::click());
    let selected = app.selected == Some(report.number);
    let comment = report.comment.trim();
    let label = format!("№{} {comment}", report.number);
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, &label));
    let hovered = ui.rect_contains_pointer(rect);
    if selected || hovered {
        let fill = if selected { CARD_HI } else { CARD };
        ui.painter().rect_filled(rect, 9.0, fill);
    }
    if selected {
        ui.painter().rect_stroke(rect, 9.0, (1.0, alpha(ACCENT, 0.7)), StrokeKind::Inside);
    }

    let thumb = Rect::from_min_size(rect.min + Vec2::splat((CARD_HEIGHT - THUMB.y) / 2.0), THUMB);
    let shot = app.store.folder(report.number).join(&report.shot.file);
    cover(ui, thumb, 6, app.images.get(&shot, THUMB_SIDE));

    let left = thumb.right() + 11.0;
    let width = rect.right() - 10.0 - left;
    let top = thumb.top() + 7.0;
    ui.painter().text(pos2(left, top), Align2::LEFT_CENTER, format!("№{}", report.number), semibold(14.0), TEXT);
    ui.painter().text(pos2(left + width, top), Align2::RIGHT_CENTER, day(&report.taken_at), text(12.5), FAINT);
    let (words, ink) = if comment.is_empty() { ("Без коментаря", FAINT) } else { (comment, DIM) };
    let words = lines(ui, words, text(14.0), ink, width, 2);
    ui.painter().galley(pos2(left, top + 9.0), words, ink);

    let mut at = left;
    let bottom = thumb.bottom() - 6.0;
    let mut tag = |glyph: &str, words: &str, color: Color32| {
        let glyph = ui.painter().layout_no_wrap(glyph.to_owned(), icons(11.0), color);
        at += paint_line(ui, pos2(at, bottom), glyph) + 4.0;
        let words = ui.painter().layout_no_wrap(words.to_owned(), text(12.5), color);
        at += paint_line(ui, pos2(at, bottom), words) + 11.0;
    };
    if report.status == Status::Fixed {
        tag(icon::CHECK, "виправлено", GREEN);
    }
    match report.pose {
        Some(_) => tag(icon::PLACE, "є місце", FAINT),
        None => tag(icon::PLACE, "без місця", alpha(ACCENT, 0.85)),
    }
    if !report.references.is_empty() {
        tag(icon::PICTURE, &report.references.len().to_string(), FAINT);
    }

    if hovered || !app.checked.is_empty() {
        check_box(app, ui, thumb, report.number);
    }
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        app.save_comment(true);
        app.selected = Some(report.number);
    }
}

fn check_box(app: &mut App, ui: &mut Ui, thumb: Rect, number: u32) {
    let rect = Rect::from_min_size(thumb.min + vec2(5.0, 5.0), Vec2::splat(20.0));
    let on = app.checked.contains(&number);
    let response = ui.interact(rect.expand(4.0), Id::unique(("check", number)), Sense::click());
    let label = format!("Вибрати №{number}");
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, &label));
    let fill = if on { ACCENT } else { alpha(SIDE, 0.75) };
    let border = if on || response.hovered() { ACCENT } else { TEXT };
    ui.painter().rect(rect, 5.0, fill, (1.5, border), StrokeKind::Inside);
    if on {
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon::CHECK, icons(12.0), ON_ACCENT);
    }
    if response.clicked() && !app.checked.remove(&number) {
        app.checked.insert(number);
    }
}

fn export(app: &mut App, ui: &mut Ui) {
    // Checked reports go out even if the filter hides them now.
    let numbers: Vec<u32> = if app.checked.is_empty() {
        app.shown().map(|r| r.number).collect()
    } else {
        app.checked.iter().rev().copied().collect()
    };
    let n = numbers.len();
    ui.horizontal(|ui| {
        let text = match n {
            0 => "Вивантажити".to_owned(),
            n => format!("Вивантажити {n} {}", plural(n, "звіт", "звіти", "звітів")),
        };
        let button = primary(ui, n > 0, &text).on_hover_text("Зберегти звіти зі знімками в один ZIP-файл");
        if button.clicked() {
            app.choose_export(ui.ctx(), numbers);
        }
        if !app.checked.is_empty() && ui.button("Зняти вибір").clicked() {
            app.checked.clear();
        }
    });
}

fn game(app: &App, ui: &mut Ui) {
    let key = app.engine.settings().hotkey.name();
    let state = &app.game;
    let (color, title, detail) = match (&state.world, state.link) {
        _ if !state.running => (FAINT, "VRChat не запущено", format!("У грі {key} робить знімок")),
        (None, _) => (FAINT, "VRChat запущено", "Чекаю, поки ви зайдете у світ".into()),
        (Some(world), link) => match link {
            Link::Works => (GREEN, world.name.as_str(), format!("Місце записується. {key} робить знімок")),
            Link::Silent => (ACCENT, world.name.as_str(), format!("Світ не передає позицію. {key} робить знімок")),
            Link::Newer => (ACCENT, world.name.as_str(), "Щоб записувати місце, оновіть програму".into()),
        },
    };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{title}. {detail}")));
    ui.painter().rect_filled(rect, 9.0, CARD);
    ui.painter().circle_filled(pos2(rect.left() + 18.0, rect.center().y), 4.5, color);
    let left = rect.left() + 34.0;
    let width = rect.right() - 12.0 - left;
    paint_line(ui, pos2(left, rect.top() + 18.0), lines(ui, title, semibold(14.0), TEXT, width, 1));
    paint_line(ui, pos2(left, rect.top() + 38.0), lines(ui, &detail, text(13.0), DIM, width, 1));
}

/// `2026-12-30T15:42:10` as `30 гру, 15:42`.
fn day(iso: &str) -> String {
    let parse = || {
        let month = MONTHS.get(iso.get(5..7)?.parse::<usize>().ok()?.checked_sub(1)?)?;
        let day: u32 = iso.get(8..10)?.parse().ok()?;
        Some(format!("{day} {}, {}", month.chars().take(3).collect::<String>(), iso.get(11..16)?))
    };
    parse().unwrap_or_default()
}
