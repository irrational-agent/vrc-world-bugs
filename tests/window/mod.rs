//! The window of the program without a real one. Its pictures go to `target/ui`.
#![allow(dead_code)]

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use image::imageops;
use world_bugs::gamelog::now;
use world_bugs::imaging::Picture;
use world_bugs::pose::{Lens, Photo, Point, Pose, Sample, View};
use world_bugs::store::{Draft, NoPose, Report, Source, Status, Store, World};
use world_bugs::ui::App;

use crate::visit::{DESCENT, OTHER, Visit, png};

type Slot = Rc<RefCell<Option<App>>>;

pub struct Window {
    pub harness: Harness<'static, Slot>,
    pub store: Store,
    pub visit: Visit,
}

/// The harness puts this much space around the window.
const MARGIN: u32 = 8;
pub const WIDE: (f32, f32) = (1256.0, 856.0);
pub const SMALL: (f32, f32) = (916.0, 636.0);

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
pub fn fill(store: &Store) {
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

pub fn open(size: (f32, f32), prepare: impl FnOnce(&Visit, &Store)) -> Window {
    open_visit(Visit::new(), size, prepare)
}

pub fn open_visit(visit: Visit, size: (f32, f32), prepare: impl FnOnce(&Visit, &Store)) -> Window {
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
    pub fn settle(&mut self) {
        self.harness.run_steps(3);
    }

    pub fn wait(&mut self, what: &str, ready: impl Fn(&Self) -> bool) {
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

    pub fn sees(&self, text: &str) -> bool {
        self.harness.query_all_by_label_contains(text).next().is_some()
    }

    pub fn wait_for(&mut self, text: &str) {
        self.wait(text, |w| w.sees(text));
    }

    pub fn click(&mut self, label: &str) {
        self.harness.get_by_label(label).click();
        self.settle();
    }

    pub fn click_part(&mut self, label: &str) {
        self.harness.get_by_label_contains(label).click();
        self.settle();
    }

    pub fn report(&self, number: u32) -> Report {
        self.store.reload();
        self.store.get(number).unwrap()
    }

    pub fn shot(&mut self, name: &str) {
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
