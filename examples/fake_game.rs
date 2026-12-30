//! Stands in for VRChat when the program is tried without the game: a window that shows where the visitor is and
//! writes the same place into a log. Run it with `WORLD_BUGS_LOGS` set to a folder for the log, and the program with
//! the same `WORLD_BUGS_LOGS`, a `WORLD_BUGS_HOME` of its own and `WORLD_BUGS_GAME=fake_game.exe`.

use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use chrono::Local;
use eframe::egui::{self, Align2, Color32, FontId, Key, Rect, pos2, vec2};

const WORLD: &str = "wrld_7af96a75-3bf8-4a5a-b30b-e1440121cf1c";

struct Game {
    log: File,
    photos: PathBuf,
    start: Instant,
    looked: Option<Instant>,
}

impl Game {
    fn say(&mut self, message: &str) {
        let time = Local::now().format("%Y.%m.%d %H:%M:%S");
        write!(self.log, "{time} Debug      -  {message}\r\n").unwrap();
    }

    /// The visitor walks east at a metre a second.
    fn x(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    /// The key P stands for the shutter of the camera.
    fn take_photo(&mut self) {
        let name = Local::now().format("VRChat_%Y-%m-%d_%H-%M-%S%.3f_320x180.png").to_string();
        let path = self.photos.join(name);
        let x = (self.x() * 10.0) as u8;
        image::RgbImage::from_fn(320, 180, |a, b| image::Rgb([a as u8, b as u8, x])).save(&path).unwrap();
        self.say(&format!("[VRC Camera] Took screenshot to: {}", path.display()));
    }
}

impl eframe::App for Game {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let x = self.x();
        if self.looked.is_none_or(|at| at.elapsed() >= Duration::from_millis(250)) {
            self.looked = Some(Instant::now());
            let (t, mm) = (world_bugs::gamelog::now(), (x * 1000.0).round());
            self.say(&format!("[WorldBugs] 1 pose t={t} p={mm},1700,0 r=0,9000,0 f=6000 s=1280x720 b={mm},0,0"));
        }
        if ui.input(|i| i.key_pressed(Key::P)) {
            self.take_photo();
        }
        let rect = ui.ctx().content_rect();
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, Color32::from_rgb(96, 132, 176));
        let ground = Rect::from_min_max(pos2(rect.left(), rect.center().y + 80.0), rect.max);
        painter.rect_filled(ground, 0.0, Color32::from_rgb(92, 84, 78));
        for i in 0..12 {
            let left = (i * 160) as f32 - (x * 60.0 % 160.0) as f32;
            let house = Rect::from_min_size(pos2(left, ground.top() - 190.0), vec2(120.0, 190.0));
            painter.rect_filled(house, 0.0, Color32::from_rgb(196, 150, 110));
        }
        let focus = if ui.input(|i| i.focused) { "in front" } else { "behind" };
        let text = format!("x = {x:.2}   {focus}");
        painter.text(
            rect.center_top() + vec2(0.0, 60.0),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(48.0),
            Color32::WHITE,
        );
        ui.ctx().request_repaint();
    }
}

fn main() -> eframe::Result {
    let dir = PathBuf::from(std::env::var_os("WORLD_BUGS_LOGS").expect("WORLD_BUGS_LOGS is not set"));
    std::fs::create_dir_all(&dir).unwrap();
    let log = File::create(dir.join(Local::now().format("output_log_%Y-%m-%d_%H-%M-%S.txt").to_string())).unwrap();
    let mut game = Game { log, photos: dir, start: Instant::now(), looked: None };
    game.say("[Behaviour] Entering Room: Kyiv - Andriivskyi Descent");
    game.say(&format!("[Behaviour] Joining {WORLD}:1~private(usr_somebody)~region(eu)"));
    game.say("[WorldBugs] 1 hello i=250 h=10000 vr=0 w=fake game");
    let viewport = egui::ViewportBuilder::default().with_title("Fake game").with_inner_size([1280.0, 720.0]);
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    eframe::run_native("Fake game", options, Box::new(|_| Ok(Box::new(game))))
}
