//! The right side: one bug with its picture, comment, place and references.

use std::time::Instant;

use eframe::egui::{
    self, Align, CursorIcon, Frame, Id, Label, Layout, Margin, Rect, RichText, ScrollArea, Sense, StrokeKind, TextEdit,
    Ui, Vec2, pos2, vec2,
};

use super::theme::*;
use super::widgets::{cover, icon_button, paint_mark, secondary};
use super::{App, Comment, open};
use crate::courier::Delivery;
use crate::engine::COLLECTING;
use crate::language::{say, tr};
use crate::pose::{Lens, Pose};
use crate::store::{Image, Mark, Report, Status};
use crate::text;

const SHOT_SIDE: u32 = 2048;
const REFERENCE: Vec2 = vec2(176.0, 110.0);
const REFERENCE_SIDE: u32 = 512;
const PLACE_WIDTH: f32 = 256.0;
/// Closer than this, in points, a click takes a mark away instead of adding one.
const MARK_REACH: f32 = 15.0;

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(report) = app.selected.and_then(|number| app.report(number).cloned()) else {
        return empty(app, ui);
    };
    header(app, ui, &report);
    ui.add_space(4.0);
    ScrollArea::vertical().id_salt(report.number).auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(ui.available_width() - 12.0);
        if let Some(image) = &report.shot {
            shot(app, ui, &report, image);
            ui.add_space(6.0);
        }
        let width = ui.available_width();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(width - PLACE_WIDTH - 22.0, 0.0), Layout::top_down(Align::Min), |ui| {
                comment(app, ui, &report);
                ui.add_space(6.0);
                answer(ui, &report);
                issue(ui, &report);
                references(app, ui, &report);
            });
            ui.add_space(14.0);
            ui.allocate_ui_with_layout(vec2(PLACE_WIDTH, 0.0), Layout::top_down(Align::Min), |ui| {
                if report.is_text() {
                    world(app, ui, &report);
                } else {
                    place(ui, &report);
                }
                delivery(app, ui, &report);
            });
        });
        ui.add_space(18.0);
    });
}

fn empty(app: &App, ui: &mut Ui) {
    let key = app.engine.settings().hotkey.name();
    let height = ui.available_height();
    ui.vertical_centered(|ui| {
        ui.set_max_width(560.0);
        ui.add_space(height * 0.26);
        ui.label(RichText::new(tr("Знайшли помилку у світі?", "Found a bug in a world?")).font(semibold(22.0)));
        ui.add_space(2.0);
        for line in [
            say!("Станьте так, щоб її було видно, і натисніть {key}.", "Stand where it can be seen and press {key}."),
            tr(
                "Або зробіть фото камерою VRChat. Так зручніше у шоломі.",
                "Or take a photo with VRChat's camera. That is easier in a headset.",
            )
            .to_owned(),
            tr(
                "Готове зображення можна перетягнути сюди чи вставити через Ctrl+V.",
                "You can also drag a picture here or paste it with Ctrl+V.",
            )
            .to_owned(),
            tr(
                "Побажання можна написати й без знімка. Для цього є кнопка з повідомленням над списком.",
                "A suggestion needs no picture. Use the button with a message above the list.",
            )
            .to_owned(),
        ] {
            ui.label(RichText::new(line).color(DIM));
        }
    });
}

fn title(ui: &mut Ui, text: &str) -> egui::Response {
    ui.label(RichText::new(text).font(semibold(15.0)))
}

fn header(app: &mut App, ui: &mut Ui, report: &Report) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(text::number(report.number)).font(semibold(24.0)));
        ui.add_space(4.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(12.0);
            if icon_button(ui, icon::DELETE, tr("Видалити звіт", "Delete the report")).clicked() {
                app.delete(report.number);
            }
            if icon_button(ui, icon::FOLDER, tr("Показати файли звіту", "Show the report's files")).clicked()
            {
                open(&app.store.folder(report.number));
            }
            if let Some(shot) = &report.shot
                && icon_button(ui, icon::OPEN, tr("Відкрити знімок", "Open the picture")).clicked()
            {
                open(&app.store.folder(report.number).join(&shot.file));
            }
            let closed = report.status != Status::Open;
            let label = if closed {
                tr("Повернути до відкритих", "Reopen")
            } else if report.is_text() {
                tr("Позначити зробленим", "Mark as done")
            } else {
                tr("Позначити виправленою", "Mark as fixed")
            };
            if secondary(ui, label).clicked() {
                let status = if closed { Status::Open } else { Status::Fixed };
                app.change(report.number, |r| r.status = status);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let mut line = text::date(&report.taken_at);
                if let Some(world) = &report.world {
                    line = format!("{line}, {}", world.name);
                }
                ui.add(Label::new(RichText::new(line).color(DIM)).truncate());
            });
        });
    });
}

fn shot(app: &mut App, ui: &mut Ui, report: &Report, image: &Image) {
    let size = vec2(image.width.max(1) as f32, image.height.max(1) as f32);
    let most = vec2(ui.available_width(), (ui.ctx().content_rect().height() * 0.56).max(260.0));
    let scale = (most.x / size.x).min(most.y / size.y);
    let (back, _) = ui.allocate_exact_size(vec2(most.x, size.y * scale), Sense::hover());
    let rect = Rect::from_center_size(back.center(), size * scale);
    let path = app.store.folder(report.number).join(&image.file);
    // Until the large picture is there, the one from the list stands in for it.
    let small = app.images.get(&path, super::list::THUMB_SIDE).cloned();
    let texture = app.images.get(&path, SHOT_SIDE).cloned().or(small);
    cover(ui, rect, 8, texture.as_ref());

    let response = ui.interact(rect, Id::unique(("shot", report.number)), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, tr("Знімок", "Picture")));
    let at = |mark: &Mark| rect.min + rect.size() * vec2(mark.x, mark.y);
    let pointer = response.hover_pos().or(response.interact_pointer_pos());
    let near = pointer.and_then(|p| report.marks.iter().position(|mark| at(mark).distance(p) < MARK_REACH));
    for (i, mark) in report.marks.iter().enumerate() {
        paint_mark(ui, at(mark), i + 1, near == Some(i));
    }
    if response.clicked()
        && let Some(p) = pointer
    {
        app.change(report.number, |r| match near {
            Some(i) => drop(r.marks.remove(i)),
            None => {
                let part = (p - rect.min) / rect.size();
                r.marks.push(Mark { x: part.x.clamp(0.0, 1.0), y: part.y.clamp(0.0, 1.0) });
            }
        });
    }
    let hint = if near.is_some() {
        tr("Клацніть, щоб прибрати позначку", "Click to remove the mark")
    } else {
        tr("Клацніть там, де помилка", "Click where the bug is")
    };
    response.on_hover_cursor(CursorIcon::Crosshair).on_hover_text_at_pointer(hint);
}

fn comment(app: &mut App, ui: &mut Ui, report: &Report) {
    let (words, hint, rows) = if report.is_text() {
        let hint = tr("Що варто змінити чи додати у світі", "What should be changed or added in the world");
        (tr("Побажання або зауваження", "Suggestion or remark"), hint, 9)
    } else {
        let hint = tr("Що тут не так і як має бути", "What is wrong here and how it should be");
        (tr("Коментар", "Comment"), hint, 3)
    };
    let name = title(ui, words).id;
    let loaded = app.comment.as_ref().is_some_and(|c| {
        // Somebody else may have changed the text on the disk.
        c.number == report.number && (c.changed.is_some() || c.text == report.comment)
    });
    if !loaded {
        app.save_comment(true);
        app.comment = Some(Comment { number: report.number, text: report.comment.clone(), changed: None });
    }
    let Some(comment) = &mut app.comment else { return };
    let edit = TextEdit::multiline(&mut comment.text)
        .id_salt(("comment", report.number))
        .hint_text(hint)
        .margin(vec2(10.0, 8.0))
        .desired_rows(rows)
        .desired_width(f32::INFINITY);
    let edit = ui.add(edit).labelled_by(name);
    if std::mem::take(&mut app.write) {
        edit.request_focus();
    }
    if edit.changed() {
        comment.changed = Some(Instant::now());
        ui.ctx().request_repaint_after(super::SAVE_AFTER);
    }
}

/// What the author of the world has answered.
fn answer(ui: &mut Ui, report: &Report) {
    let Some(answer) = &report.answer else { return };
    let inside = Frame::new().inner_margin(Margin { left: 14, ..Margin::ZERO }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        title(ui, tr("Відповідь автора світу", "Answer of the author of the world"));
        // Lines of text stand closer to each other than buttons.
        ui.spacing_mut().interact_size.y = 0.0;
        ui.spacing_mut().item_spacing = vec2(0.0, 3.0);
        for line in answer.lines() {
            if line.trim().is_empty() {
                ui.add_space(6.0);
                continue;
            }
            ui.horizontal_wrapped(|ui| {
                for (part, link) in text::links(line) {
                    if link {
                        ui.hyperlink(part);
                    } else {
                        ui.label(part);
                    }
                }
            });
        }
    });
    let edge = inside.response.rect;
    ui.painter().vline(edge.left() + 1.0, edge.y_range(), (2.0, ACCENT));
    ui.add_space(10.0);
}

/// Where everybody can follow what happens with the bug.
fn issue(ui: &mut Ui, report: &Report) {
    let Some(issue) = &report.issue else { return };
    ui.hyperlink_to(tr("Відкрити issue на GitHub", "Open the issue on GitHub"), issue).on_hover_text(issue);
    ui.add_space(10.0);
}

/// To which world a suggestion belongs.
fn world(app: &mut App, ui: &mut Ui, report: &Report) {
    let name = title(ui, tr("Світ", "World")).id;
    let current = report.world.as_ref();
    let mut worlds = app.worlds();
    if let Some(world) = current.filter(|current| !worlds.iter().any(|w| w.id == current.id)) {
        worlds.push(world.clone());
    }
    let shown = current.map_or("", |w| w.name.as_str());
    if worlds.len() == 1 {
        ui.label(RichText::new(shown).color(DIM));
        return;
    }
    let combo = egui::ComboBox::from_id_salt(("world of", report.number)).width(ui.available_width()).truncate();
    let combo = combo.selected_text(shown).show_ui(ui, |ui| {
        for world in worlds {
            if ui.selectable_label(current.is_some_and(|w| w.id == world.id), &world.name).clicked() {
                app.change(report.number, |r| r.world = Some(world));
            }
        }
    });
    combo.response.labelled_by(name);
}

fn place(ui: &mut Ui, report: &Report) {
    let Some(pose) = &report.pose else {
        title(ui, tr("Місце невідоме", "Unknown location"));
        let reason = text::no_pose(report.no_pose);
        let mut chars = reason.chars();
        let first: String = chars.next().into_iter().flat_map(char::to_uppercase).collect();
        ui.label(RichText::new(format!("{first}{}.", chars.as_str())).color(DIM));
        return;
    };
    let right = ui.max_rect().right();
    let row = title(ui, tr("Місце", "Location")).rect;
    // The button is taller than the title, so it stands beside the rows and does not push them down.
    let corner = Rect::from_min_size(pos2(right - 36.0, row.top()), Vec2::splat(36.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(corner), |ui| {
        if icon_button(ui, icon::COPY, tr("Скопіювати x y z yaw pitch fov", "Copy x y z yaw pitch fov")).clicked()
        {
            ui.ctx().copy_text(pose.numbers());
        }
    });
    egui::Grid::new("place").num_columns(2).spacing([16.0, 2.0]).min_row_height(20.0).show(ui, |ui| {
        for (name, value) in rows(pose) {
            ui.label(RichText::new(name).color(DIM));
            ui.label(value);
            ui.end_row();
        }
    });
    let mut note = |text: &str| ui.label(RichText::new(text).size(13.0).color(FAINT));
    if let Some(words) = text::pose_note(report) {
        note(words);
    }
    if let Some(version) = report.world.as_ref().and_then(|w| w.version.as_ref()) {
        note(&say!("Версія світу: {version}", "World version: {version}"));
    }
}

/// Whether the author of the world has the report.
fn delivery(app: &mut App, ui: &mut Ui, report: &Report) {
    let collects = report.world.as_ref().is_some_and(|w| COLLECTING.iter().any(|(id, _)| *id == w.id));
    if collects && !app.engine.courier.has_key() {
        ui.add_space(6.0);
        if ui
            .link(RichText::new(tr("Як надіслати це автору світу?", "How to send this to the author?")).size(13.0))
            .clicked()
        {
            app.preferences = Some(Default::default());
        }
        return;
    }
    let text = match app.engine.courier.delivery(report) {
        Delivery::Aside => return,
        Delivery::NeedsComment if report.is_text() => tr(
            "Напишіть текст, і програма надішле його автору світу.",
            "Write the text, and the program will send it to the author of the world.",
        ),
        Delivery::NeedsComment => tr(
            "Напишіть коментар, і програма надішле звіт автору світу.",
            "Write a comment, and the program will send the report to the author of the world.",
        ),
        Delivery::Waiting => tr("Чекає на надсилання автору світу.", "Waiting to be sent to the author of the world."),
        Delivery::Sent => tr("Надіслано автору світу.", "Sent to the author of the world."),
        Delivery::Refused => tr("Сервер не прийняв цей звіт.", "The server did not accept this report."),
    };
    ui.add_space(6.0);
    ui.label(RichText::new(text).size(13.0).color(FAINT));
}

fn rows(pose: &Pose) -> [(&'static str, String); 4] {
    let v = &pose.camera;
    let p = &pose.player;
    let camera = if pose.lens == Lens::Photo { tr("Камера гри", "Game camera") } else { tr("Очі", "Eyes") };
    [
        (camera, format!("{:.2}  {:.2}  {:.2}", v.x, v.y, v.z)),
        (tr("Напрям", "Direction"), format!("yaw {:.1}°  pitch {:.1}°", v.yaw, v.pitch)),
        (tr("Кут огляду", "Field of view"), format!("{:.1}°", v.fov)),
        (tr("Ноги", "Feet"), format!("{:.2}  {:.2}  {:.2}", p.x, p.y, p.z)),
    ]
}

fn references(app: &mut App, ui: &mut Ui, report: &Report) {
    ui.horizontal(|ui| {
        title(
            ui,
            if report.is_text() {
                tr("Зображення", "Pictures")
            } else {
                tr("Референси", "References")
            },
        );
        if ui.button(tr("Додати", "Add")).clicked() {
            app.choose_references(ui.ctx(), report.number);
        }
    });
    if report.references.is_empty() {
        let hint = if report.is_text() {
            tr(
                "Якщо зображення допоможе пояснити думку, перетягніть його сюди або вставте через Ctrl+V.",
                "If a picture helps to explain what you mean, drag it here or paste it with Ctrl+V.",
            )
        } else {
            tr(
                "Фото, за якими видно, як має бути. Їх можна перетягнути сюди або вставити через Ctrl+V.",
                "Photos that show how it should look. You can drag them here or paste them with Ctrl+V.",
            )
        };
        ui.label(RichText::new(hint).color(FAINT));
    }
    let size = vec2(REFERENCE.x.min(ui.available_width()), REFERENCE.y);
    ui.horizontal_wrapped(|ui| {
        for image in &report.references {
            let path = app.store.folder(report.number).join(&image.file);
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &image.file));
            cover(ui, rect, 7, app.images.get(&path, REFERENCE_SIDE));
            if ui.rect_contains_pointer(rect) {
                ui.painter().rect_stroke(rect, 7.0, (1.0, alpha(ACCENT, 0.7)), StrokeKind::Inside);
                let corner = Rect::from_min_size(pos2(rect.right() - 32.0, rect.top() + 6.0), Vec2::splat(26.0));
                let remove = ui.interact(corner, Id::unique(("remove", report.number, &image.file)), Sense::click());
                let label = say!("Прибрати {}", "Remove {}", image.file);
                remove.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
                let fill = if remove.hovered() { CONTROL_HI } else { alpha(SIDE, 0.85) };
                ui.painter().rect_filled(corner, 6.0, fill);
                let center = corner.center();
                ui.painter().text(center, egui::Align2::CENTER_CENTER, icon::CLOSE, icons(11.0), TEXT);
                if remove.on_hover_text(tr("Прибрати референс", "Remove the reference")).clicked() {
                    match app.store.remove_reference(report.number, &image.file) {
                        Ok(()) => app.images.forget(&path),
                        Err(e) => app.notify(
                            say!("Не вдалося прибрати референс: {e:#}", "Could not remove the reference: {e:#}"),
                            true,
                        ),
                    }
                    continue;
                }
            }
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                open(&path);
            }
        }
    });
}
