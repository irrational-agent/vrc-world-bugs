//! A made-up visit to a world: the log and the photos that VRChat would leave.
#![allow(dead_code)]

use std::fs::OpenOptions;
use std::io::{Cursor, Write};
use std::path::PathBuf;

use chrono::{Local, TimeZone};
use image::{ImageFormat, Rgb, RgbImage};
use world_bugs::engine::Config;
use world_bugs::gamelog;
use world_bugs::language::Language;

pub const DESCENT: (&str, &str) = ("wrld_7af96a75-3bf8-4a5a-b30b-e1440121cf1c", "Kyiv - Andriivskyi Descent");
pub const OTHER: (&str, &str) = ("wrld_00000000-0000-0000-0000-000000000001", "Another place");
/// The log and the photos name people. Nobody of them may get into the reports.
pub const STRANGER: &str = "Somebody Else";

pub struct Visit {
    pub dir: tempfile::TempDir,
    /// What Windows speaks here.
    pub language: Language,
    pub server: String,
    log: PathBuf,
}

impl Visit {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("logs")).unwrap();
        let mut visit =
            Self { dir, language: Language::Ukrainian, server: "http://127.0.0.1:9".into(), log: PathBuf::new() };
        visit.start_game(gamelog::now() - 600_000);
        visit
    }

    pub fn start_game(&mut self, at: i64) {
        let name = format!("output_log_{}.txt", local(at, "%Y-%m-%d_%H-%M-%S"));
        self.log = self.dir.path().join("logs").join(name);
        self.say(at, &format!("User Authenticated: {STRANGER} (usr_00000000-0000-0000-0000-00000000000a)"));
    }

    pub fn config(&self) -> Config {
        Config {
            home: self.dir.path().join("home"),
            log_dir: self.dir.path().join("logs"),
            game_exe: "no such game.exe".into(),
            recycle: false,
            language: self.language,
            // Nobody listens there.
            server: self.server.clone(),
            quiet: std::time::Duration::from_millis(200),
        }
    }

    pub fn forget_logs(&self) {
        for entry in std::fs::read_dir(self.dir.path().join("logs")).unwrap() {
            std::fs::remove_file(entry.unwrap().path()).unwrap();
        }
    }

    /// Adds bytes as they are, for lines that come in pieces.
    pub fn write(&self, text: &str) {
        let mut file = OpenOptions::new().create(true).append(true).open(&self.log).unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    pub fn line(at: i64, message: &str) -> String {
        format!("{} Debug      -  {message}\r\n", local(at, "%Y.%m.%d %H:%M:%S"))
    }

    pub fn say(&self, at: i64, message: &str) {
        self.write(&Self::line(at, message));
    }

    pub fn enter(&self, at: i64, (id, name): (&str, &str)) {
        self.say(at, &format!("[Behaviour] Entering Room: {name}"));
        self.say(
            at,
            &format!("[Behaviour] Joining {id}:12345~private(usr_00000000-0000-0000-0000-00000000000b)~region(eu)"),
        );
        self.say(at, &format!("[Behaviour] OnPlayerJoined {STRANGER} (usr_00000000-0000-0000-0000-00000000000b)"));
    }

    pub fn hello(&self, at: i64) {
        self.say(at, "[WorldBugs] 1 hello i=250 h=10000 vr=0 w=2026-12-30 evening");
    }

    /// The visitor stands `x` metres to the east and looks east. With `camera` the handheld camera hangs a metre higher.
    pub fn pose(&self, at: i64, x: f64, camera: bool) {
        let mm = (x * 1000.0) as i64;
        let mut line =
            format!("[WorldBugs] 1 pose t={at} p={mm},1700,-2500 r=500,9000,0 f=6000 s=1920x1080 b={mm},0,-2500");
        if camera {
            line += &format!(" cp={mm},2700,-2500 cr=1000,18000,0 cf=3500 cs=1920x1080 cm=PhotoOrVideo");
        }
        self.say(at, &line);
    }

    /// Takes a photo as VRChat does, with the name of its author inside.
    pub fn photo(&self, at: i64, (id, name): (&str, &str)) -> PathBuf {
        let path = self.photo_file(at, id, name);
        self.say(at, &format!("[VRC Camera] Took screenshot to: {}", path.display()));
        path
    }

    fn photo_file(&self, at: i64, id: &str, name: &str) -> PathBuf {
        let png = png(at as u8);
        let note = format!(
            "XML:com.adobe.xmp\0\0\0\0\0<xmp:Author>{STRANGER}</xmp:Author><vrc:WorldID>{id}</vrc:WorldID>\
             <vrc:WorldDisplayName>{name}</vrc:WorldDisplayName>"
        );
        let mut chunk = (note.len() as u32).to_be_bytes().to_vec();
        chunk.extend(b"iTXt");
        chunk.extend(note.as_bytes());
        chunk.extend([0; 4]);
        let path = self.dir.path().join(format!("VRChat_{}_640x360.png", local(at, "%Y-%m-%d_%H-%M-%S%.3f")));
        std::fs::write(&path, [&png[..33], &chunk, &png[33..]].concat()).unwrap();
        path
    }

    /// Everything that the program has saved, as one text.
    pub fn saved(&self) -> String {
        fn read(dir: PathBuf, all: &mut String) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    read(path, all);
                } else {
                    all.push_str(&String::from_utf8_lossy(&std::fs::read(path).unwrap()));
                }
            }
        }
        let mut all = String::new();
        read(self.dir.path().join("home"), &mut all);
        all
    }
}

fn local(at: i64, format: &str) -> String {
    Local.timestamp_millis_opt(at).unwrap().format(format).to_string()
}

/// A street at dusk, more or less: something to look at in the pictures of the window.
pub fn street(seed: u8) -> RgbImage {
    let (w, h) = (640, 360);
    RgbImage::from_fn(w, h, |x, y| {
        let house = (x / 80 + seed as u32) % 5;
        let roof = 90 + house * 22;
        let window = x % 40 > 12 && x % 40 < 28 && y > roof + 16 && (y - roof) % 46 > 18 && y < 280;
        match () {
            _ if y > 292 => Rgb([74 + (x % 23) as u8, 70, 66]),
            _ if y < roof => Rgb([120 + (y / 3) as u8, 140 + (y / 4) as u8, 186]),
            _ if window => Rgb([236, 200, 120]),
            _ => Rgb([150 + house as u8 * 18, 120 + house as u8 * 9, 96 + seed % 40]),
        }
    })
}

pub fn png(seed: u8) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    street(seed).write_to(&mut bytes, ImageFormat::Png).unwrap();
    bytes.into_inner()
}
