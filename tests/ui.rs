//! Clicks through the window without opening one. Every test leaves pictures in `target/ui`.

mod visit;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{self, ColorImage, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use image::{Rgba, RgbaImage, imageops};
use visit::{DESCENT, OTHER, Visit, png};
use world_bugs::gamelog::now;
use world_bugs::imaging::Picture;
use world_bugs::pose::{Lens, Photo, Point, Pose, Sample, View};
use world_bugs::store::{Draft, NoPose, Report, Source, Status, Store, World};
use world_bugs::ui::App;

type Slot = Rc<RefCell<Option<App>>>;

struct Window {
    harness: Harness<'static, Slot>,
    store: Store,
    visit: Visit,
}

/// The harness puts this much space around the window.
const MARGIN: u32 = 8;
const WIDE: (f32, f32) = (1256.0, 856.0);
const SMALL: (f32, f32) = (916.0, 636.0);

fn pose(x: f64, photo: bool) -> Pose {
    let view =
        View { x, y: 121.655, z: -35.2, yaw: 212.4, pitch: -6.5, roll: 0.0, fov: 60.0, width: 1920, height: 1080 };
    let photo = photo.then(|| Photo { view: View { fov: 35.0, ..view.clone() }, mode: "PhotoOrVideo".into() });
    let lens = if photo.is_some() { Lens::Photo } else { Lens::Screen };
    Pose::new(Sample { at: 0, screen: view, feet: Point { x, y: 120.0, z: -35.2 }, photo }, lens, false)
}

fn world((id, name): (&str, &str)) -> Option<World> {
    Some(World { id: id.into(), name: name.into(), version: Some("26 грудня, 22:52".into()) })
}

/// Four bugs of different kinds.
fn fill(store: &Store) {
    let t = now() - 90_000_000;
    let shot = |seed| Picture::from_bytes(&png(seed)).unwrap();
    let make = |at, source, world, pose, seed, comment: &str| {
        let number = store.create(Draft { at, source, world, pose }, &shot(seed)).unwrap().number;
        store.update(number, |r| r.comment = comment.into()).unwrap();
        number
    };
    let n = make(t, Source::Hotkey, world(OTHER), Err(NoPose::WorldSilent), 3, "Двері відчиняються крізь стіну");
    store.update(n, |r| r.status = Status::Fixed).unwrap();
    make(t + 5_000_000, Source::File, None, Err(NoPose::NotInLog), 7, "");
    let text = "Ліхтар стоїть посеред проїжджої частини.\nМає бути на тротуарі, біля самої бруківки.";
    make(t + 86_000_000, Source::Photo, world(DESCENT), Ok(pose(-12.345, true)), 12, text);
    let n = make(t + 88_000_000, Source::Hotkey, world(DESCENT), Ok(pose(41.5, false)), 20, "Вікна світяться вдень");
    store.add_reference(n, &shot(31)).unwrap();
    store.add_reference(n, &shot(44)).unwrap();
}

fn open(size: (f32, f32), prepare: impl FnOnce(&Visit, &Store)) -> Window {
    let visit = Visit::new();
    let config = visit.config();
    let store = Store::open(&config.home.join("reports"), false).unwrap();
    prepare(&visit, &store);
    let slot = Slot::default();
    let filled = slot.clone();
    let harness = Harness::builder()
        .with_size(size)
        .wgpu()
        .with_context_setup(move |ctx| {
            ctx.add_font_provider(Arc::new(egui_system_font_provider::SystemFontProvider::new()));
            *filled.borrow_mut() = Some(App::new(ctx, config).unwrap());
        })
        .build_ui_state(|ui, app: &mut Slot| app.borrow_mut().as_mut().unwrap().show(ui), slot);
    let mut window = Window { harness, store, visit };
    window.settle();
    window
}

impl Window {
    fn settle(&mut self) {
        self.harness.run_steps(3);
    }

    fn wait(&mut self, what: &str, ready: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !ready(self) {
            if Instant::now() > deadline {
                self.shot(&format!("timeout {what}"));
                panic!("did not happen: {what}");
            }
            std::thread::sleep(Duration::from_millis(20));
            self.harness.run_steps(1);
        }
        self.settle();
    }

    fn sees(&self, text: &str) -> bool {
        self.harness.query_all_by_label_contains(text).next().is_some()
    }

    fn wait_for(&mut self, text: &str) {
        self.wait(text, |w| w.sees(text));
    }

    fn click(&mut self, label: &str) {
        self.harness.get_by_label(label).click();
        self.settle();
    }

    fn click_part(&mut self, label: &str) {
        self.harness.get_by_label_contains(label).click();
        self.settle();
    }

    fn report(&self, number: u32) -> Report {
        self.store.reload();
        self.store.get(number).unwrap()
    }

    fn shot(&mut self, name: &str) {
        // Pictures load on other threads.
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(25));
            self.harness.run_steps(1);
        }
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap().join("ui");
        std::fs::create_dir_all(&dir).unwrap();
        let picture = self.harness.render().unwrap();
        let size = (picture.width() - 2 * MARGIN, picture.height() - 2 * MARGIN);
        let picture = imageops::crop_imm(&picture, MARGIN, MARGIN, size.0, size.1).to_image();
        picture.save(dir.join(format!("{name}.png"))).unwrap();
    }
}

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
    window.click_part("Виправлені");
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
