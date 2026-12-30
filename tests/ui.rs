//! Clicks through the window without opening one. Every test leaves pictures in `target/ui`.

mod visit;
mod window;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{self, ColorImage, Key, Modifiers};
use egui_kittest::kittest::Queryable;
use image::{Rgba, RgbaImage};
use visit::{DESCENT, png};
use window::{SMALL, WIDE, Window, fill, open};
use world_bugs::gamelog::now;
use world_bugs::store::{Source, Status};

#[test]
fn an_empty_window_says_how_to_begin() {
    let mut window = open(WIDE, |_, _| {});
    assert!(window.sees("Знайшли помилку у світі?") && window.sees("натисніть F9"));
    window.shot("empty");
}

#[test]
fn the_list_and_one_report() {
    let mut window = open(WIDE, |_, store| fill(store));
    assert!(window.sees("№4") && window.sees("41.50") && !window.sees("Двері відчиняються"));
    window.shot("report");
    window.click_part("Ліхтар стоїть");
    assert!(window.sees("-12.35") && window.sees("Камера гри"));
    window.shot("report with the camera of the game");
    window.click_part("№2");
    assert!(window.sees("Місце невідоме"));
    window.shot("report without a place");
    window.click_part("Закриті");
    window.click_part("Двері відчиняються");
    window.shot("fixed");
    assert!(window.sees("Повернути до відкритих"));
}

#[test]
fn everything_fits_into_the_smallest_window() {
    let mut window = open(SMALL, |_, store| fill(store));
    window.shot("small");
    window.click_part("Ліхтар стоїть");
    window.shot("small with the camera of the game");
}

#[test]
fn a_comment_is_saved_while_it_is_typed() {
    let mut window = open(WIDE, |_, store| fill(store));
    window.click_part("№2");
    let field = window.harness.get_all_by_role(egui::Role::MultilineTextInput).next().unwrap();
    field.focus();
    window.settle();
    window.harness.get_all_by_role(egui::Role::MultilineTextInput).next().unwrap().type_text("Немає перил");
    window.settle();
    window.wait("the comment on the disk", |w| w.report(2).comment == "Немає перил");
    // Another report shows its own text, and the first keeps what was typed.
    window.click_part("№3");
    assert_eq!(window.report(2).comment, "Немає перил");
    assert!(window.report(3).comment.starts_with("Ліхтар"));
}

#[test]
fn a_suggestion_is_only_text() {
    let mut window = open(WIDE, |_, store| fill(store));
    window.click("Написати побажання без знімка");
    window.shot("empty suggestion");
    // The field has the keyboard already.
    window.harness.get_by_role(egui::Role::MultilineTextInput).type_text("Хочу взимку сніг на дахах");
    window.wait("the text on the disk", |w| w.report(5).comment == "Хочу взимку сніг на дахах");
    let made = window.report(5);
    assert!(made.is_text() && made.source == Source::Text && made.pose.is_none() && made.no_pose.is_none());
    assert_eq!(made.world.unwrap().id, DESCENT.0);
    window.harness.event(egui::Event::PasteImage(Arc::new(ColorImage::filled([4, 4], egui::Color32::RED))));
    window.wait("the pasted picture", |w| w.report(5).references.len() == 1);
    assert!(!window.sees("Місце"), "a suggestion has no place");
    window.shot("suggestion");

    // An empty one is not left behind for every click.
    window.click("Написати побажання без знімка");
    window.click_part("№4");
    window.click("Написати побажання без знімка");
    window.store.reload();
    assert_eq!(window.store.all().len(), 6);

    window.click_part("Хочу взимку");
    window.click("Позначити зробленим");
    assert_eq!(window.report(5).status, Status::Fixed);
    window.click("Як надіслати це автору світу?");
    assert!(window.sees("Погоджуюсь, надсилати"));
}

#[test]
fn the_answer_of_the_author_is_shown() {
    let mut window = open(WIDE, |_, store| {
        fill(store);
        let answer = "Дякуємо! Уночі вікна мають світитися, а вдень ні, тож це виправлено в новій версії світу.\n\nПодробиці: https://github.com/irrational-agent/vrc-world-bugs/issues/1.";
        store.update(4, |r| (r.status, r.answer) = (Status::Fixed, Some(answer.into()))).unwrap();
        store.update(3, |r| (r.status, r.answer) = (Status::Declined, Some("Ліхтар там і стоїть.".into()))).unwrap();
        store.update(4, |r| r.issue = Some("https://github.com/somebody/some-world/issues/12".into())).unwrap();
        store.update(2, |r| r.answer = Some("Подивлюся.".into())).unwrap();
    });
    window.click_part("Закриті");
    window.click_part("Вікна світяться");
    assert!(window.sees("Відповідь автора світу") && window.sees("vrc-world-bugs/issues/1"));
    assert!(window.sees("Відкрити issue на GitHub"));
    window.shot("answer");
    window.click_part("Ліхтар стоїть");
    window.shot("declined");
    window.click("Повернути до відкритих");
    let report = window.report(3);
    assert_eq!((report.status, report.answer.as_deref()), (Status::Open, Some("Ліхтар там і стоїть.")));
}

#[test]
fn all_settings_can_be_reached_in_the_smallest_window() {
    let mut window = open(SMALL, |_, store| fill(store));
    window.click("Налаштування");
    window.shot("small settings");
    let screen = window.harness.ctx.content_rect();
    window.harness.hover_at(screen.center());
    window.harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -600.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    window.harness.run_steps(30);
    window.shot("small settings below");
    let last = window.harness.get_by_label("Відкрити теку зі звітами").rect();
    assert!(screen.contains_rect(last), "{last:?} in {screen:?}");
}

#[test]
fn a_refusal_to_give_a_key_is_shown() {
    let mut window = open(WIDE, |_, store| fill(store));
    window.click("Налаштування");
    window.click("Погоджуюсь, надсилати");
    window.wait_for("Немає зв'язку із сервером");
    window.shot("settings without the server");
}

#[test]
fn a_click_on_the_picture_marks_the_place() {
    let mut window = open(WIDE, |_, store| fill(store));
    let rect = window.harness.get_by_label("Знімок").rect();
    let at = rect.min + rect.size() * egui::vec2(0.25, 0.5);
    let click = |window: &mut Window| {
        window.harness.hover_at(at);
        window.settle();
        window.harness.drag_at(at);
        window.harness.drop_at(at);
        window.settle();
    };
    click(&mut window);
    let marks = window.report(4).marks;
    assert_eq!(marks.len(), 1);
    assert!((marks[0].x - 0.25).abs() < 0.01 && (marks[0].y - 0.5).abs() < 0.01, "{marks:?}");
    window.shot("marked");
    click(&mut window);
    assert!(window.report(4).marks.is_empty());
}

#[test]
fn a_report_is_fixed_and_deleted() {
    let mut window = open(WIDE, |_, store| fill(store));
    window.click("Позначити виправленою");
    assert_eq!(window.report(4).status, Status::Fixed);
    window.click_part("Усі");
    window.click_part("№3");
    window.click("Видалити звіт");
    window.store.reload();
    assert!(window.store.get(3).is_none());
    window.wait_for("Звіт №3 у кошику");
    window.shot("deleted");
}

#[test]
fn references_are_added_and_removed() {
    let mut window = open(WIDE, |_, store| fill(store));
    let size = [30, 20];
    let image = ColorImage::filled(size, egui::Color32::from_rgb(200, 30, 90));
    window.harness.event(egui::Event::PasteImage(Arc::new(image)));
    window.wait("the pasted reference", |w| w.report(4).references.len() == 3);
    let report = window.report(4);
    let file = window.store.folder(4).join(&report.references[2].file);
    let saved = image::open(file).unwrap().to_rgba8();
    assert_eq!(saved, RgbaImage::from_pixel(30, 20, Rgba([200, 30, 90, 255])));

    let first = report.references[0].file.clone();
    let card = window.harness.get_by_label(&first).rect();
    window.harness.hover_at(card.center());
    window.settle();
    window.shot("reference under the pointer");
    window.click(&format!("Прибрати {first}"));
    assert!(window.report(4).references.iter().all(|r| r.file != first));
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

#[test]
fn a_file_dropped_on_the_window_becomes_a_reference() {
    let mut window = open(WIDE, |visit, store| {
        fill(store);
        std::fs::write(visit.dir.path().join("sample.png"), png(9)).unwrap();
    });
    let path = window.visit.dir.path().join("sample.png");
    window.harness.input_mut().hovered_files.push(egui::HoveredFile { path: Some(path.clone()), ..Default::default() });
    window.harness.step();
    window.harness.input_mut().hovered_files.push(egui::HoveredFile { path: Some(path.clone()), ..Default::default() });
    window.harness.step();
    window.harness.input_mut().dropped_files.push(Arc::new(Dropped(path)));
    window.harness.step();
    window.wait("the dropped reference", |w| w.report(4).references.len() == 3);
}

#[test]
fn the_note_over_the_game_keeps_the_comment() {
    let mut window = open(WIDE, |_, store| fill(store));
    let ask = |window: &mut Window| {
        window.harness.state().borrow_mut().as_mut().unwrap().ask_comment(2, 0);
        window.settle();
        window.settle();
    };
    ask(&mut window);
    // The field has the keyboard at once, so the person just types.
    window.harness.event(egui::Event::Text("Перила".into()));
    window.settle();
    window.harness.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    window.settle();
    window.harness.event(egui::Event::Text("висять у повітрі".into()));
    window.settle();
    window.shot("note");
    window.harness.key_press(Key::Enter);
    window.settle();
    assert_eq!(window.report(2).comment, "Перила\nвисять у повітрі");
    assert!(!window.sees("Помилка №2"));

    // A picture pasted here belongs to this report, and the text is not lost on the way out.
    ask(&mut window);
    window.harness.event(egui::Event::PasteImage(Arc::new(ColorImage::filled([4, 4], egui::Color32::RED))));
    window.wait("the pasted reference", |w| w.report(2).references.len() == 1);
    window.harness.key_press(Key::Escape);
    window.settle();
    assert_eq!(window.report(2).comment, "Перила\nвисять у повітрі");

    ask(&mut window);
    window.click("Видалити знімок");
    window.store.reload();
    assert!(window.store.get(2).is_none());
}

#[test]
fn another_key_can_be_chosen() {
    let mut window = open(WIDE, |_, store| fill(store));
    window.click("Налаштування");
    window.shot("settings");
    window.click("F9");
    assert!(window.sees("Натисніть клавішу"));
    window.harness.key_press(Key::B);
    window.settle();
    assert!(window.sees("Підійде F1–F24"));
    window.click("F9");
    window.harness.key_press_modifiers(Modifiers::CTRL, Key::B);
    window.settle();
    assert!(window.sees("Ctrl+B"));
    window.click("Не додавати");
    let saved = std::fs::read_to_string(window.visit.dir.path().join("home/settings.json")).unwrap();
    assert!(saved.contains("never") || saved.contains("Never"), "{saved}");
    window.harness.key_press(Key::Escape);
    window.settle();
    assert!(!window.sees("Клавіша, яка робить знімок"));
}

#[test]
fn photos_taken_without_the_program_are_offered() {
    let t = now() - 100_000;
    let mut window = open(WIDE, |visit, _| {
        let home = visit.config().home;
        std::fs::write(home.join("settings.json"), format!("{{\"photos_until\": {}}}", t - 50_000)).unwrap();
        visit.enter(t - 9000, DESCENT);
        visit.pose(t - 1000, 3.0, true);
        visit.photo(t, DESCENT);
        visit.photo(t + 3000, DESCENT);
    });
    window.wait_for("ви зробили 2 фото");
    window.shot("missed photos");
    window.click("Додати");
    window.wait("two reports", |w| {
        w.store.reload();
        w.store.all().len() == 2
    });
    assert!(window.store.all().iter().all(|r| r.pose.is_some()));
}
