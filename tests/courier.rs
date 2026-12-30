//! Reports on their way to the author of the world and back.

mod collector;
mod visit;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use collector::{Collector, KEY};
use image::{Rgba, RgbaImage};
use visit::{DESCENT, OTHER, Visit};
use world_bugs::courier::{Delivery, Refusal, State};
use world_bugs::engine::{Engine, Event};
use world_bugs::imaging::Picture;
use world_bugs::store::{Draft, NoPose, Report, Source, Status, World};

fn start(collector: &Collector, key: bool) -> (Visit, Engine) {
    let mut visit = Visit::new();
    visit.server = collector.address.clone();
    let home = visit.config().home;
    std::fs::create_dir_all(&home).unwrap();
    if key {
        std::fs::write(home.join("server.json"), format!(r#"{{"key":"{KEY}"}}"#)).unwrap();
    }
    let engine = Engine::start(visit.config(), || {}).unwrap();
    (visit, engine)
}

fn report(engine: &Engine, (id, name): (&str, &str), comment: &str) -> Report {
    let world = Some(World { id: id.into(), name: name.into(), version: None });
    let draft = Draft { at: 1798637330123, source: Source::Hotkey, world, pose: Err(NoPose::NotInLog) };
    let made = engine.store.create(draft, &picture(90)).unwrap();
    engine.store.update(made.number, |r| r.comment = comment.into()).unwrap();
    engine.store.get(made.number).unwrap()
}

fn picture(shade: u8) -> Picture {
    Picture::from_pixels(&RgbaImage::from_pixel(16, 9, Rgba([shade, 80, 120, 255]))).unwrap()
}

#[track_caller]
fn until(what: &str, mut happened: impl FnMut() -> bool) {
    let since = Instant::now();
    while !happened() {
        assert!(since.elapsed() < Duration::from_secs(20), "did not happen: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn sent(engine: &Engine, number: u32) -> bool {
    engine.courier.delivery(&engine.store.get(number).unwrap()) == Delivery::Sent
}

fn file(collector: &Collector, id: &str, name: &str) -> Option<Vec<u8>> {
    collector.data.lock().unwrap().files.get(&(id.to_owned(), name.to_owned())).cloned()
}

#[test]
fn a_report_goes_with_its_pictures_and_only_its_changes_go_later() {
    let collector = Collector::start();
    let (_visit, engine) = start(&collector, true);
    let made = report(&engine, DESCENT, "Стіна");
    engine.store.add_reference(made.number, &picture(10)).unwrap();
    until("the report is sent", || sent(&engine, made.number));
    let folder = engine.store.folder(made.number);
    let on_disk = |name: &str| std::fs::read(folder.join(name)).unwrap();
    for name in ["shot.png", "ref-1.png"] {
        assert_eq!(file(&collector, &made.id, name).unwrap(), on_disk(name));
    }

    collector.data.lock().unwrap().asked.clear();
    engine.store.update(made.number, |r| r.comment = "Стіна і двері".into()).unwrap();
    until("the new comment is there", || {
        collector.data.lock().unwrap().reports[&made.id]["comment"] == "Стіна і двері"
    });
    until("it is noted as sent", || sent(&engine, made.number));
    std::thread::sleep(Duration::from_millis(600));
    let asked = collector.data.lock().unwrap().asked.clone();
    assert_eq!(asked, [format!("PUT /api/reports/{}", made.id)]);
}

#[test]
fn only_reports_with_a_comment_from_a_collecting_world_go() {
    let collector = Collector::start();
    let (_visit, engine) = start(&collector, true);
    let silent = report(&engine, DESCENT, " ");
    let other = report(&engine, OTHER, "Діра");
    let good = report(&engine, DESCENT, "Стіна");
    until("the good one is sent", || sent(&engine, good.number));
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(collector.data.lock().unwrap().reports.keys().collect::<Vec<_>>(), [&good.id]);
    assert_eq!(engine.courier.delivery(&silent), Delivery::NeedsComment);
    assert_eq!(engine.courier.delivery(&other), Delivery::Aside);
}

#[test]
fn nothing_is_asked_before_the_person_agrees() {
    let collector = Collector::start();
    let (visit, engine) = start(&collector, false);
    let made = report(&engine, DESCENT, "Стіна");
    std::thread::sleep(Duration::from_millis(800));
    assert!(collector.data.lock().unwrap().asked.is_empty());
    assert_eq!(engine.courier.delivery(&made), Delivery::Aside);

    engine.agree_to_send();
    let reason = match wait(&engine, |e| matches!(e, Event::NotJoined(_) | Event::Joined)) {
        Event::NotJoined(reason) => reason,
        other => panic!("{other:?}"),
    };
    assert_eq!(reason, Refusal::Closed.text());
    assert!(!engine.courier.has_key());

    collector.data.lock().unwrap().open = true;
    engine.agree_to_send();
    wait(&engine, |e| matches!(e, Event::Joined));
    until("the report is sent", || sent(&engine, made.number));
    assert!(std::fs::read_to_string(visit.config().home.join("server.json")).unwrap().contains(KEY));
    assert!(!std::fs::read_to_string(visit.config().home.join("settings.json")).unwrap_or_default().contains(KEY));
}

#[test]
fn a_wrong_key_is_not_kept() {
    let collector = Collector::start();
    let (_visit, engine) = start(&collector, false);
    engine.use_key("wb_wrong\n".into());
    wait(&engine, |e| matches!(e, Event::NotJoined(reason) if reason == Refusal::UnknownKey.text()));
    engine.use_key("щось не те".into());
    wait(&engine, |e| matches!(e, Event::NotJoined(_)));
    assert!(!engine.courier.has_key());
    engine.use_key(format!("  {KEY}\n"));
    wait(&engine, |e| matches!(e, Event::Joined));
    assert!(engine.courier.has_key());
}

fn wait(engine: &Engine, mut wanted: impl FnMut(&Event) -> bool) -> Event {
    let since = Instant::now();
    loop {
        match engine.events.recv_timeout(Duration::from_millis(100)) {
            Ok(event) if wanted(&event) => return event,
            _ => assert!(since.elapsed() < Duration::from_secs(20), "the event did not come"),
        }
    }
}

#[test]
fn the_status_travels_both_ways() {
    let collector = Collector::start();
    let (visit, engine) = start(&collector, true);
    let made = report(&engine, DESCENT, "Стіна");
    until("the report is sent", || sent(&engine, made.number));
    engine.store.update(made.number, |r| r.status = Status::Fixed).unwrap();
    until("the server knows", || collector.data.lock().unwrap().reports[&made.id]["status"] == "fixed");
    engine.store.update(made.number, |r| r.status = Status::Open).unwrap();
    until("the server knows again", || collector.data.lock().unwrap().reports[&made.id]["status"] == "open");
    until("it is noted", || sent(&engine, made.number));
    drop(engine);

    // The author fixes it. The program asks for news when it starts.
    collector.mark(&made.id, "fixed");
    let mut config = visit.config();
    config.home = copy(&config.home);
    let engine = Engine::start(config, || {}).unwrap();
    let told = wait(&engine, |e| matches!(e, Event::Done(_)));
    assert!(matches!(&told, Event::Done(text) if text.contains("№1")), "{told:?}");
    assert_eq!(engine.store.get(made.number).unwrap().status, Status::Fixed);
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(collector.data.lock().unwrap().reports[&made.id]["status"], "fixed");
}

#[test]
fn the_answer_of_the_author_comes_and_does_not_go_back() {
    let collector = Collector::start();
    let (visit, engine) = start(&collector, true);
    let made = report(&engine, DESCENT, "Стіна");
    let other = report(&engine, DESCENT, "Діра");
    let linked = report(&engine, DESCENT, "Сходи");
    until("all are sent", || [&made, &other, &linked].iter().all(|r| sent(&engine, r.number)));
    drop(engine);
    let again = |name: &str| {
        let mut config = visit.config();
        let to = config.home.with_file_name(name);
        copy_to(&config.home, &to);
        config.home = to;
        config
    };

    collector.mark(&made.id, "declined");
    collector.write(&made.id, "Так було й насправді.");
    collector.write(&other.id, "Дивлюся.");
    let third = "https://github.com/somebody/some-world/issues/12";
    collector.link(&linked.id, third);
    collector.data.lock().unwrap().asked.clear();
    let config = again("home 2");
    let sync = config.home.join("sync.json");
    let engine = Engine::start(config, || {}).unwrap();
    let told = [(); 3].map(|()| match wait(&engine, |e| matches!(e, Event::Done(_))) {
        Event::Done(text) => text,
        other => panic!("{other:?}"),
    });
    assert!(told.contains(&"Автор світу відхилив №1 і відповів на нього".to_owned()), "{told:?}");
    assert!(told.contains(&"Автор світу відповів на №2".to_owned()), "{told:?}");
    assert!(told.contains(&"Автор світу створив issue за №3".to_owned()), "{told:?}");
    assert_eq!(engine.store.get(linked.number).unwrap().issue.as_deref(), Some(third));
    let now = engine.store.get(made.number).unwrap();
    assert_eq!((now.status, now.answer.as_deref()), (Status::Declined, Some("Так було й насправді.")));
    assert_eq!(engine.store.get(other.number).unwrap().status, Status::Open);
    std::thread::sleep(Duration::from_millis(600));
    let asked = collector.data.lock().unwrap().asked.clone();
    assert!(asked.iter().all(|line| line.starts_with("GET ")), "{asked:?}");

    // Older programs have passed over the answers or the issues. The new one asks for them once more.
    let known = std::fs::read_to_string(&sync).unwrap();
    assert!(known.contains(r#""knows": 2"#));
    let config = again("home 3");
    let mut old: serde_json::Value = serde_json::from_str(&known).unwrap();
    old.as_object_mut().unwrap().remove("knows");
    std::fs::write(config.home.join("sync.json"), old.to_string()).unwrap();
    let engine = Engine::start(config, || {}).unwrap();
    until("the answer is there", || engine.store.get(other.number).unwrap().answer.is_some());
}

/// The first engine still runs on its folder, so the second one gets another.
fn copy(home: &std::path::Path) -> PathBuf {
    let to = home.with_file_name("home 2");
    copy_to(home, &to);
    to
}

fn copy_to(home: &std::path::Path, to: &std::path::Path) {
    for entry in walk(home) {
        let target = to.join(entry.strip_prefix(home).unwrap());
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::copy(&entry, target).unwrap();
    }
}

fn walk(dir: &std::path::Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    entries.flat_map(|path| if path.is_dir() { walk(&path) } else { vec![path] }).collect()
}

#[test]
fn a_deleted_report_disappears_from_the_server() {
    let collector = Collector::start();
    let (_visit, engine) = start(&collector, true);
    let made = report(&engine, DESCENT, "Стіна");
    let lost = report(&engine, DESCENT, "Діра");
    until("both are sent", || sent(&engine, made.number) && sent(&engine, lost.number));
    // Only a deletion in the program counts, not a folder that has gone.
    std::fs::remove_dir_all(engine.store.folder(lost.number)).unwrap();
    engine.store.reload();
    engine.delete(made.number).unwrap();
    until("it is gone", || !collector.data.lock().unwrap().reports.contains_key(&made.id));
    std::thread::sleep(Duration::from_millis(600));
    assert!(collector.data.lock().unwrap().reports.contains_key(&lost.id));
}

#[test]
fn a_report_that_the_server_has_forgotten_goes_again_when_it_is_reopened() {
    let collector = Collector::start();
    let (_visit, engine) = start(&collector, true);
    let made = report(&engine, DESCENT, "Стіна");
    engine.store.update(made.number, |r| r.status = Status::Fixed).unwrap();
    until("the report is sent", || sent(&engine, made.number));
    {
        let mut data = collector.data.lock().unwrap();
        data.reports.clear();
        data.files.clear();
    }
    engine.store.update(made.number, |r| r.status = Status::Open).unwrap();
    until("it is there again", || collector.data.lock().unwrap().reports.contains_key(&made.id));
    until("its picture too", || file(&collector, &made.id, "shot.png").is_some());
}

#[test]
fn a_refused_or_unreachable_server_loses_nothing() {
    let collector = Collector::start();
    collector.data.lock().unwrap().refuse = Some("full");
    let (visit, engine) = start(&collector, true);
    let made = report(&engine, DESCENT, "Стіна");
    until("the refusal is known", || engine.courier.state() == State::Refused(Refusal::Full));
    assert!(!sent(&engine, made.number));
    collector.data.lock().unwrap().refuse = None;
    engine.change_settings(|s| s.send = true);
    until("the report is sent", || sent(&engine, made.number));

    let mut away = visit.config();
    away.home = copy(&away.home);
    away.server = "http://127.0.0.1:9".into();
    let engine = Engine::start(away, || {}).unwrap();
    until("the trouble is known", || engine.courier.state() == State::Offline);
}

#[test]
fn nothing_new_goes_when_sending_is_off() {
    let collector = Collector::start();
    let (_visit, engine) = start(&collector, true);
    let made = report(&engine, DESCENT, "Стіна");
    until("the report is sent", || sent(&engine, made.number));
    engine.change_settings(|s| s.send = false);
    let later = report(&engine, DESCENT, "Діра");
    engine.store.update(made.number, |r| r.comment = "Інше".into()).unwrap();
    std::thread::sleep(Duration::from_millis(900));
    assert_eq!(collector.data.lock().unwrap().reports.len(), 1);
    assert_eq!(collector.data.lock().unwrap().reports[&made.id]["comment"], "Стіна");
    assert_eq!(engine.courier.delivery(&later), Delivery::Aside);
    engine.delete(made.number).unwrap();
    until("a deletion still counts", || collector.data.lock().unwrap().reports.is_empty());
}
