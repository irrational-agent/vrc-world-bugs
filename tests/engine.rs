//! Photos and pictures become reports, each with the place where it was taken.

mod visit;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use visit::{DESCENT, OTHER, STRANGER, Visit, png};
use world_bugs::engine::{Engine, Event};
use world_bugs::gamelog::{self, now};
use world_bugs::pose::{self, Lens, Line};
use world_bugs::settings::Photos;
use world_bugs::store::{NoPose, Report, Source};

fn start(visit: &Visit) -> Engine {
    Engine::start(visit.config(), || {}).unwrap()
}

/// The first event that `pick` takes. Messages about the game come on their own, so they are skipped.
fn wait<T>(engine: &Engine, pick: impl Fn(Event) -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let left = end.saturating_duration_since(Instant::now());
        let event = engine.events.recv_timeout(left).expect("the event did not come");
        if let Some(found) = pick(event) {
            return found;
        }
    }
}

fn photo(engine: &Engine) -> u32 {
    wait(engine, |event| match event {
        Event::Photo { number } => Some(number),
        Event::Problem(text) => panic!("{text}"),
        _ => None,
    })
}

fn added(engine: &Engine) -> Vec<u32> {
    wait(engine, |event| match event {
        Event::Added { numbers } => Some(numbers),
        Event::Problem(text) => panic!("{text}"),
        _ => None,
    })
}

fn problem(engine: &Engine) -> String {
    wait(engine, |event| if let Event::Problem(text) = event { Some(text) } else { None })
}

fn until(engine: &Engine, number: u32, ready: impl Fn(&Report) -> bool) -> Report {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let report = engine.store.get(number).unwrap();
        if ready(&report) {
            return report;
        }
        assert!(Instant::now() < end, "the report stays {report:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_photo_from_the_game_gets_the_place_of_its_camera() {
    let visit = Visit::new();
    let t = now();
    visit.enter(t - 5000, DESCENT);
    visit.hello(t - 4000);
    visit.pose(t - 300, 10.0, true);
    let engine = start(&visit);
    // The photo is taken between two looks of the script, and the second one comes late.
    let taken = now() + 5;
    visit.pose(taken - 100, 11.0, true);
    visit.photo(taken, DESCENT);
    let number = photo(&engine);
    visit.pose(taken + 100, 12.0, true);

    let report = until(&engine, number, |r| r.pose.as_ref().is_some_and(|p| p.camera.x > 11.2));
    let pose = report.pose.as_ref().unwrap();
    assert_eq!(pose.numbers(), "11.500 2.700 -2.500 180.00 10.00 35.00");
    assert_eq!((pose.lens, pose.player.x, pose.player.y), (Lens::Photo, 11.5, 0.0));
    assert_eq!((report.source, report.no_pose), (Source::Photo, None));
    let world = report.world.unwrap();
    assert_eq!((world.id.as_str(), world.name.as_str()), DESCENT);
    assert_eq!(world.version.as_deref(), Some("2026-12-30 evening"));
    // Neither the log nor the photo gives away who was there.
    let saved = visit.saved();
    assert!(!saved.contains(STRANGER) && !saved.contains("usr_"));
}

#[test]
fn a_world_without_the_script_says_so() {
    let visit = Visit::new();
    visit.enter(now() - 5000, DESCENT);
    let engine = start(&visit);
    visit.photo(now() + 5, DESCENT);
    let report = engine.store.get(photo(&engine)).unwrap();
    assert_eq!((report.pose, report.no_pose), (None, Some(NoPose::WorldSilent)));
    assert_eq!(report.world.unwrap().id, DESCENT.0);
}

#[test]
fn photos_from_other_worlds_are_left_alone_until_asked_for() {
    let visit = Visit::new();
    visit.enter(now() - 5000, OTHER);
    let engine = start(&visit);
    visit.photo(now() + 5, OTHER);
    std::thread::sleep(Duration::from_millis(500));
    assert!(engine.store.all().is_empty());
    engine.change_settings(|s| s.photos = Photos::AllWorlds);
    visit.photo(now() + 5, OTHER);
    assert_eq!(engine.store.get(photo(&engine)).unwrap().world.unwrap().name, OTHER.1);
}

#[test]
fn an_old_photo_finds_its_place_in_an_old_log() {
    let mut visit = Visit::new();
    let t = now() - 300_000;
    visit.enter(t - 9000, DESCENT);
    visit.hello(t - 8000);
    visit.pose(t - 4000, 7.0, false);
    let path = visit.photo(t, DESCENT);
    visit.pose(t + 6000, 9.0, false);
    visit.say(t + 9000, "[Behaviour] OnLeftRoom");
    visit.start_game(now() - 60_000);
    visit.enter(now() - 50_000, OTHER);

    let engine = start(&visit);
    engine.add_reports(vec![path.clone()]);
    let report = engine.store.get(added(&engine)[0]).unwrap();
    // The camera of the game was closed, so the eyes stand in for it.
    let pose = report.pose.unwrap();
    assert_eq!((pose.numbers().as_str(), pose.lens), ("7.000 1.700 -2.500 90.00 5.00 60.00", Lens::Screen));
    assert_eq!(report.source, Source::Photo);

    // The world is written in the photo, so it is known even without the log.
    visit.forget_logs();
    engine.add_reports(vec![path]);
    let report = engine.store.get(added(&engine)[0]).unwrap();
    assert_eq!((report.pose, report.no_pose), (None, Some(NoPose::NotInLog)));
    assert_eq!(report.world.unwrap().name, DESCENT.1);
}

#[test]
fn photos_taken_without_the_program_are_offered_once() {
    let visit = Visit::new();
    let engine = start(&visit);
    // The first start only notes the time: old photos of a new person are not offered.
    engine.change_settings(|s| s.photos_until = now() - 200_000);
    drop(engine);
    let t = now() - 100_000;
    visit.enter(t - 9000, DESCENT);
    visit.pose(t - 1000, 3.0, true);
    visit.photo(t, DESCENT);

    let engine = start(&visit);
    let missed = wait(&engine, |e| if let Event::Missed(missed) = e { Some(missed) } else { None });
    assert_eq!(missed.len(), 1);
    engine.answer_missed(missed, true);
    let report = engine.store.get(added(&engine)[0]).unwrap();
    assert_eq!(report.pose.unwrap().numbers(), "3.000 2.700 -2.500 180.00 10.00 35.00");
    let end = Instant::now() + Duration::from_secs(5);
    while engine.settings().photos_until < t {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(engine);
    let engine = start(&visit);
    let again = engine.events.recv_timeout(Duration::from_millis(500));
    assert!(!matches!(again, Ok(Event::Missed(_))));
}

#[test]
fn references_and_plain_pictures() {
    let visit = Visit::new();
    let engine = start(&visit);
    let file = |name: &str, bytes: &[u8]| -> PathBuf {
        let path = visit.dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    engine.add_reports(vec![file("a.png", &png(1))]);
    let number = added(&engine)[0];
    let report = engine.store.get(number).unwrap();
    assert_eq!((report.source, report.world, report.no_pose), (Source::File, None, Some(NoPose::NotInLog)));

    engine.add_references(number, vec![file("b.png", &png(2)), file("notes.txt", b"not a picture")]);
    let text = problem(&engine);
    assert!(text.contains("notes.txt"), "{text}");
    assert_eq!(engine.store.get(number).unwrap().references.len(), 1);

    let zip = visit.dir.path().join("out.zip");
    engine.export(vec![number], zip.clone());
    wait(&engine, |e| if let Event::Done(text) = e { Some(text) } else { None });
    assert!(zip.is_file());
}

#[test]
fn lines_may_come_in_pieces() {
    let visit = Visit::new();
    let mut follower = gamelog::Follower::new(visit.config().log_dir);
    let t = now();
    visit.enter(t, DESCENT);
    let line = Visit::line(t, &format!("[WorldBugs] 1 pose t={t} p=1000,2000,3000 r=0,0,0 f=6000 s=640x480 b=0,0,0"));
    visit.write(&line[..70]);
    follower.poll(&mut |_, _| {});
    assert!(follower.tracker.stay.as_ref().unwrap().track.is_empty());
    visit.write(&line[70..]);
    follower.poll(&mut |_, _| {});
    assert_eq!(follower.tracker.stay.as_ref().unwrap().track.last().unwrap().screen.y, 2.0);
    visit.say(t, "[Behaviour] OnLeftRoom");
    follower.poll(&mut |_, _| {});
    assert!(follower.tracker.stay.is_none());
}

/// These lines were written by `world/WorldBugsPose.cs` itself, in the Unity editor.
#[test]
fn understands_what_the_script_really_writes() {
    let lines: Vec<Line> = include_str!("script-lines.txt").lines().map(|l| pose::parse(l).expect(l)).collect();
    assert_eq!(lines.len(), 7);
    let Line::Hello(hello) = &lines[0] else { panic!() };
    assert_eq!((hello.interval, hello.world_version.as_str()), (250, "2026-12-30 test"));
    let Line::Sample(last) = &lines[6] else { panic!() };
    assert_eq!((last.screen.x, last.screen.yaw, last.feet.y), (-61.699, 15.0, 0.005));
    let photo = last.photo.as_ref().unwrap();
    assert_eq!((photo.view.x, photo.view.pitch, photo.view.yaw, photo.view.fov), (1.5, 12.5, 271.0, 33.3));
}
