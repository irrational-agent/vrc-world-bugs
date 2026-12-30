//! The window in English. The language belongs to the whole process, so these tests stay apart and take turns.

mod visit;
mod window;

use std::sync::{Mutex, MutexGuard};

use eframe::egui::Key;
use egui_kittest::kittest::{NodeT, Queryable};
use visit::{DESCENT, OTHER, Visit};
use window::{SMALL, WIDE, Window, open_visit};
use world_bugs::export::write_zip;
use world_bugs::gamelog::now;
use world_bugs::imaging::Picture;
use world_bugs::language::Language;
use world_bugs::store::{Draft, NoPose, Source, Status, Store, World};

static TURN: Mutex<()> = Mutex::new(());

fn open(size: (f32, f32), prepare: impl FnOnce(&Visit, &Store)) -> (Window, MutexGuard<'static, ()>) {
    let turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut visit = Visit::new();
    visit.language = Language::English;
    (open_visit(visit, size, prepare), turn)
}

fn fill(store: &Store) {
    window::fill(store);
    let words = ["The door opens through the wall", "", "The lamp stands in the road", "Windows glow in daylight"];
    for (number, words) in (1..).zip(words) {
        let change = |r: &mut world_bugs::store::Report| {
            r.comment = words.into();
            if let Some(world) = &mut r.world {
                world.version = Some("2026-12-26 22:52".into());
            }
        };
        store.update(number, change).unwrap();
    }
}

fn is_ukrainian(text: &str) -> bool {
    text.chars().any(|c| ('\u{400}'..='\u{4ff}').contains(&c) || c == '№')
}

/// Everything that the window says must be English. The name of the other language stays as it is.
fn check(window: &mut Window, name: &str) {
    window.shot(&format!("english {name}"));
    let words = |node: &egui_kittest::Node<'_>| {
        let node = node.accesskit_node();
        [node.label(), node.value(), node.placeholder().map(Into::into)].into_iter().flatten().collect::<Vec<_>>()
    };
    let wrong: Vec<String> = window
        .harness
        .query_all_by(|_| true)
        .flat_map(|node| words(&node))
        .filter(|text| is_ukrainian(text) && text != "Українська")
        .collect();
    assert!(wrong.is_empty(), "{name}: {wrong:?}");
}

#[test]
fn every_page_speaks_english() {
    let (mut window, _turn) = open(WIDE, |_, store| {
        fill(store);
        let issue = "https://github.com/somebody/some-world/issues/12";
        store.update(1, |r| (r.answer, r.issue) = (Some("Thank you!".into()), Some(issue.into()))).unwrap();
    });
    assert!(window.sees("#4") && window.sees("Mark as fixed") && window.sees("Export 3 reports"));
    check(&mut window, "report");
    window.click_part("The lamp");
    assert!(window.sees("Game camera"));
    check(&mut window, "report with the camera of the game");
    window.click_part("#2");
    assert!(window.sees("Unknown location") && window.sees("This moment is not in the game's log."));
    check(&mut window, "report without a place");
    window.click_part("Closed");
    window.click_part("The door");
    assert!(window.sees("Reopen") && window.sees("Export 1 report"));
    assert!(window.sees("Answer of the author of the world") && window.sees("Open the issue on GitHub"));
    check(&mut window, "fixed");
    window.click("Delete the report");
    window.wait_for("Report #1 is in the Recycle Bin");
    check(&mut window, "deleted");
    window.harness.state().borrow_mut().as_mut().unwrap().ask_comment(2, 0);
    window.settle();
    window.settle();
    assert!(window.sees("Bug #2"));
    check(&mut window, "note");
}

#[test]
fn a_suggestion_speaks_english() {
    let (mut window, _turn) = open(WIDE, |_, store| {
        fill(store);
        std::fs::write(store.dir().with_file_name("server.json"), r#"{"key":"wb_1"}"#).unwrap();
    });
    window.click("Write a suggestion without a picture");
    assert!(window.sees("Suggestion or remark"));
    check(&mut window, "empty suggestion");
    window.harness.get_by_role(eframe::egui::Role::MultilineTextInput).type_text("Snow on the roofs in winter");
    window.wait("the text on the disk", |w| !w.report(5).comment.is_empty());
    check(&mut window, "suggestion");
    window.click("Settings");
    window.wait_for("The server cannot be reached.");
    check(&mut window, "settings with a key");
}

#[test]
fn english_fits_into_the_smallest_window() {
    let (mut window, _turn) = open(SMALL, |_, store| fill(store));
    check(&mut window, "small");
    window.click_part("The lamp");
    check(&mut window, "small with the camera of the game");
}

#[test]
fn an_empty_window_and_missed_photos() {
    let t = now() - 100_000;
    let (mut window, _turn) = open(WIDE, |visit, _| {
        let home = visit.config().home;
        std::fs::write(home.join("settings.json"), format!("{{\"photos_until\": {}}}", t - 50_000)).unwrap();
        visit.enter(t - 9000, DESCENT);
        visit.pose(t - 1000, 3.0, true);
        visit.photo(t, DESCENT);
    });
    assert!(window.sees("Found a bug in a world?"));
    window.wait_for("You took 1 photo");
    check(&mut window, "empty");
}

#[test]
fn the_language_is_chosen_in_the_settings() {
    let (mut window, _turn) = open(WIDE, |_, store| fill(store));
    window.click("Settings");
    assert!(window.sees("Same as Windows"));
    check(&mut window, "settings");
    window.click("Українська");
    assert!(window.sees("Налаштування") && window.sees("Як у Windows") && !window.sees("Settings"));
    let file = window.visit.dir.path().join("home/settings.json");
    assert!(std::fs::read_to_string(&file).unwrap().contains(r#""language": "ukrainian""#));
    window.click("Як у Windows");
    assert!(window.sees("Settings"));
    window.click("Українська");
    window.harness.key_press(Key::Escape);
    window.settle();
    assert!(window.sees("Позначити виправленою"));

    // The choice outlives the program and wins over Windows.
    let mut visit = Visit::new();
    visit.language = Language::English;
    let home = visit.config().home;
    std::fs::create_dir_all(&home).unwrap();
    std::fs::copy(&file, home.join("settings.json")).unwrap();
    let again = open_visit(visit, WIDE, |_, _| {});
    assert!(again.sees("Знайшли помилку у світі?"));
}

#[test]
fn the_export_speaks_english() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    Language::English.apply();
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("reports"), false).unwrap();
    fill(&store);
    let world = Some(World { id: OTHER.0.into(), name: OTHER.1.into(), version: None });
    let draft = Draft { at: now(), source: Source::Hotkey, world, pose: Err(NoPose::WorldSilent) };
    let number = store.create(draft, &Picture::from_bytes(&visit::png(5)).unwrap()).unwrap().number;
    store.update(number, |r| (r.status, r.answer) = (Status::Fixed, Some("Thank you!".into()))).unwrap();
    let path = dir.path().join("out.zip");
    write_zip(&store, &store.all(), &path, now()).unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let text = std::io::read_to_string(zip.by_name("reports.md").unwrap()).unwrap();
    assert!(text.contains("## Bug 5 (fixed)") && text.contains("- Unknown location: the world does not share"));
    assert!(text.contains("Answer of the author of the world: Thank you!"));
    assert!(!is_ukrainian(&text), "{text}");
}
