//! The left side: which bugs there are, and whether the game is connected.

use eframe::egui::{
    Align, Align2, Color32, ComboBox, CursorIcon, Id, Layout, Rect, RichText, Role, ScrollArea, Sense, StrokeKind, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};

use super::theme::*;
use super::widgets::{chip, cover, icon_button, lines, paint_line, primary};
use super::{App, Filter};
use crate::engine::Link;
use crate::language::{say, tr};
use crate::store::{Report, Status};
use crate::text::{number, reports, short_date};

const CARD_HEIGHT: f32 = 88.0;
const THUMB: Vec2 = vec2(128.0, 72.0);
/// Large enough to stay sharp on a dense display.
pub const THUMB_SIDE: u32 = 384;

pub fn show(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Помилки", "Bugs")).font(semibold(24.0)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, icon::SETTINGS, tr("Налаштування", "Settings")).clicked() {
                app.preferences = Some(Default::default());
            }
            if icon_button(ui, icon::ADD, tr("Додати знімок із файлу", "Add a picture from a file")).clicked()
            {
                app.choose_reports(ui.ctx());
            }
            let label = tr("Написати побажання без знімка", "Write a suggestion without a picture");
            if icon_button(ui, icon::MESSAGE, label).clicked() {
                app.write_suggestion();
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
            known.map_or(tr("Усі світи", "All worlds").to_owned(), |(_, name)| name.clone())
        };
        let combo = ComboBox::from_id_salt("world").width(ui.available_width()).truncate();
        let combo = combo.selected_text(name(&app.world)).show_ui(ui, |ui| {
            for id in std::iter::once(None).chain(worlds.iter().map(|(id, _)| Some(id.clone()))) {
                let text = name(&id);
                ui.selectable_value(&mut app.world, id, text);
            }
        });
        ui.ctx().accesskit_node_builder(combo.response.id, |node| node.set_label(tr("Світ", "World")));
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (name, filter) in [
            (tr("Відкриті", "Open"), Filter::Open),
            (tr("Закриті", "Closed"), Filter::Closed),
            (tr("Усі", "All"), Filter::All),
        ] {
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
            _ if app.reports.is_empty() => {
                tr("Тут з'являться знайдені помилки.", "The bugs you find will appear here.")
            }
            Filter::Open => tr("Відкритих помилок немає.", "There are no open bugs."),
            Filter::Closed => tr("Закритих помилок ще немає.", "There are no closed bugs yet."),
            Filter::All => tr("Помилок немає.", "There are no bugs."),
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
    let label = format!("{} {comment}", number(report.number));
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
    match report.pictures().next() {
        Some(picture) => {
            let path = app.store.folder(report.number).join(&picture.file);
            cover(ui, thumb, 6, app.images.get(&path, THUMB_SIDE));
        }
        None => {
            ui.painter().rect_filled(thumb, 6.0, CONTROL);
            ui.painter().text(thumb.center(), Align2::CENTER_CENTER, icon::MESSAGE, icons(22.0), FAINT);
        }
    }

    let left = thumb.right() + 11.0;
    let width = rect.right() - 10.0 - left;
    let top = thumb.top() + 7.0;
    ui.painter().text(pos2(left, top), Align2::LEFT_CENTER, number(report.number), semibold(14.0), TEXT);
    ui.painter().text(pos2(left + width, top), Align2::RIGHT_CENTER, short_date(&report.taken_at), text(12.5), FAINT);
    let (words, ink) = match comment {
        "" if report.is_text() => (tr("Ще нічого не написано", "Nothing is written yet"), FAINT),
        "" => (tr("Без коментаря", "No comment"), FAINT),
        comment => (comment, DIM),
    };
    let words = lines(ui, words, text(14.0), ink, width, 2);
    ui.painter().galley(pos2(left, top + 9.0), words, ink);

    let mut at = left;
    let bottom = thumb.bottom() - 6.0;
    // The most important ones come first. What does not fit is left out.
    let mut tag = |glyph: &str, words: &str, color: Color32| {
        let glyph = ui.painter().layout_no_wrap(glyph.to_owned(), icons(11.0), color);
        let words = ui.painter().layout_no_wrap(words.to_owned(), text(12.5), color);
        if at + glyph.size().x + 4.0 + words.size().x > left + width {
            return;
        }
        at += paint_line(ui, pos2(at, bottom), glyph) + 4.0;
        at += paint_line(ui, pos2(at, bottom), words) + 11.0;
    };
    match report.status {
        Status::Open => {}
        Status::Fixed if report.is_text() => tag(icon::CHECK, tr("зроблено", "done"), GREEN),
        Status::Fixed => tag(icon::CHECK, tr("виправлено", "fixed"), GREEN),
        Status::Declined => tag(icon::CLOSE, tr("відхилено", "declined"), DIM),
    }
    if report.answer.is_some() {
        tag(icon::ANSWER, tr("відповідь", "answer"), ACCENT);
    }
    match report.pose {
        _ if report.is_text() => tag(icon::MESSAGE, tr("побажання", "suggestion"), FAINT),
        Some(_) => tag(icon::PLACE, tr("є місце", "location"), FAINT),
        None => tag(icon::PLACE, tr("без місця", "no location"), alpha(ACCENT, 0.85)),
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
    let label = say!("Вибрати №{number}", "Select #{number}");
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
            0 => tr("Вивантажити", "Export").to_owned(),
            n => say!("Вивантажити {}", "Export {}", reports(n)),
        };
        let button = primary(ui, n > 0, &text).on_hover_text(tr(
            "Зберегти звіти зі знімками в один ZIP-файл",
            "Save the reports with their pictures into one ZIP file",
        ));
        if button.clicked() {
            app.choose_export(ui.ctx(), numbers);
        }
        if !app.checked.is_empty() && ui.button(tr("Зняти вибір", "Clear selection")).clicked() {
            app.checked.clear();
        }
    });
}

fn game(app: &App, ui: &mut Ui) {
    let key = app.engine.settings().hotkey.name();
    let state = &app.game;
    let (color, title, detail) = match (&state.world, state.link) {
        _ if !state.running => (
            FAINT,
            tr("VRChat не запущено", "VRChat is not running"),
            say!("У грі {key} робить знімок", "{key} takes a screenshot in the game"),
        ),
        (None, _) => (
            FAINT,
            tr("VRChat запущено", "VRChat is running"),
            tr("Чекаю, поки ви зайдете у світ", "Waiting for you to enter a world").into(),
        ),
        (Some(world), link) => match link {
            Link::Works => (
                GREEN,
                world.name.as_str(),
                say!("Місце записується. {key} робить знімок", "Location is recorded. {key} takes a screenshot"),
            ),
            Link::Silent => (
                ACCENT,
                world.name.as_str(),
                say!("Світ не передає позицію. {key} робить знімок", "No location here. {key} takes a screenshot"),
            ),
            Link::Newer => (
                ACCENT,
                world.name.as_str(),
                tr("Щоб записувати місце, оновіть програму", "Update the program to record the location").into(),
            ),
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
