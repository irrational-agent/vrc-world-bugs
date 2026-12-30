//! Everything that happens apart from the window: waits for the key and for photos, takes pictures and finds their
//! places in the log. It works the same while the window is minimised.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use image::RgbaImage;

use crate::courier::{self, Courier};
use crate::gamelog::{self, Follower, Found, PhotoFile, Seen, Tracker};
use crate::hotkey::{self, Current, Signal};
use crate::imaging::{self, Picture};
use crate::language::{Language, say, tr};
use crate::pose::{Lens, Pose};
use crate::settings::{self, Photos, Settings};
use crate::store::{Draft, NoPose, Source, Store, World};
use crate::{capture, game, text};

/// Worlds that ask for reports. Any other world joins them by writing its poses into the log.
pub const COLLECTING: [(&str, &str); 1] = [("wrld_7af96a75-3bf8-4a5a-b30b-e1440121cf1c", "Kyiv - Andriivskyi Descent")];
const POLL: Duration = Duration::from_millis(150);
/// The game may hold lines back before it writes them to the disk.
const LATE_LINES: Duration = Duration::from_secs(15);

pub struct Config {
    pub home: PathBuf,
    pub log_dir: PathBuf,
    pub game_exe: String,
    /// Whether deleted reports go to the Recycle Bin.
    pub recycle: bool,
    /// Spoken until the person chooses one.
    pub language: Language,
    /// Collects the reports for the authors of worlds.
    pub server: String,
    /// How long a report rests after the last change before it is sent.
    pub quiet: Duration,
}

impl Default for Config {
    /// The variables let a test run beside the real game and the real reports.
    fn default() -> Self {
        let user = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
        let or = |name: &str, usual: PathBuf| std::env::var_os(name).map_or(usual, PathBuf::from);
        Self {
            home: or("WORLD_BUGS_HOME", user.join(".world-bugs")),
            log_dir: or("WORLD_BUGS_LOGS", user.join(r"AppData\LocalLow\VRChat\VRChat")),
            game_exe: std::env::var("WORLD_BUGS_GAME").unwrap_or_else(|_| "VRChat.exe".into()),
            recycle: true,
            language: Language::of_windows(),
            server: std::env::var("WORLD_BUGS_SERVER").unwrap_or_else(|_| courier::SERVER.into()),
            quiet: Duration::from_secs(15),
        }
    }
}

/// Whether the world says where the visitor is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Link {
    #[default]
    Silent,
    Works,
    Newer,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GameState {
    pub running: bool,
    pub world: Option<World>,
    pub link: Link,
}

#[derive(Debug)]
pub enum Event {
    Game(GameState),
    /// The key was pressed. The window belongs to the game and gets the keyboard back later.
    Captured {
        number: u32,
        window: isize,
    },
    /// A photo has become a report.
    Photo {
        number: u32,
    },
    /// Reports were made from pictures that the person has added.
    Added {
        numbers: Vec<u32>,
    },
    /// Photos taken while the program was closed.
    Missed(Vec<Found>),
    /// The server has given a key, or has accepted the one that was entered.
    Joined,
    NotJoined(String),
    Done(String),
    Problem(String),
}

pub struct Engine {
    pub store: Arc<Store>,
    pub events: Receiver<Event>,
    pub courier: Arc<Courier>,
    shared: Arc<Shared>,
    hotkey: Current,
}

struct Shared {
    log_dir: PathBuf,
    game_exe: String,
    store: Arc<Store>,
    settings: Mutex<Settings>,
    file: settings::File,
    language: Language,
    started_at: i64,
    waiting: Mutex<Vec<Waiting>>,
    events: Sender<Event>,
    wake: Box<dyn Fn() + Send + Sync>,
}

/// A report whose place may still become more exact.
struct Waiting {
    number: u32,
    at: i64,
    lens: Lens,
    until: Instant,
}

impl Engine {
    /// `wake` is called from other threads after every event.
    pub fn start(config: Config, wake: impl Fn() + Send + Sync + 'static) -> Result<Self> {
        std::fs::create_dir_all(&config.home).with_context(|| {
            say!("не вдалося створити теку {}", "could not create the folder {}", config.home.display())
        })?;
        let store = Arc::new(Store::open(&config.home.join("reports"), config.recycle)?);
        let file = settings::File::new(&config.home);
        let settings = file.read();
        settings.language.unwrap_or(config.language).apply();
        let first = settings.hotkey;
        let send = settings.send;
        let (sender, events) = channel();
        let shared = Arc::new(Shared {
            log_dir: config.log_dir,
            game_exe: config.game_exe.clone(),
            store: store.clone(),
            settings: Mutex::new(settings),
            file,
            language: config.language,
            started_at: gamelog::now(),
            waiting: Mutex::default(),
            events: sender,
            wake: Box::new(wake),
        });

        let told = shared.clone();
        let tell = move |text| match text {
            Some(text) => told.send(Event::Done(text)),
            None => (told.wake)(),
        };
        let courier = Courier::new(store.clone(), &config.home, config.server, config.quiet, send, tell);
        let carrying = courier.clone();
        std::thread::spawn(move || carrying.run());

        let on_key = shared.clone();
        let hotkey = hotkey::listen(config.game_exe, first, move |signal| match signal {
            Signal::Pressed(window) => {
                let shared = on_key.clone();
                std::thread::spawn(move || shared.capture(window));
            }
            Signal::Taken(key) => on_key.problem(say!(
                "{} зайнята іншою програмою. Виберіть іншу клавішу в налаштуваннях",
                "{} is used by another program. Choose another key in the settings",
                key.name()
            )),
        });
        let log = shared.clone();
        std::thread::spawn(move || log.follow());
        let missed = shared.clone();
        std::thread::spawn(move || missed.look_for_missed());
        Ok(Self { store, events, courier, shared, hotkey })
    }

    pub fn settings(&self) -> Settings {
        self.shared.settings.lock().unwrap().clone()
    }

    pub fn change_settings(&self, change: impl FnOnce(&mut Settings)) {
        let settings = self.shared.change_settings(change);
        self.hotkey.set(settings.hotkey);
        self.courier.set_sending(settings.send);
    }

    /// Asks for a key of its own after the person has agreed to send reports.
    pub fn agree_to_send(&self) {
        self.connect(|courier| courier.join());
    }

    pub fn use_key(&self, key: String) {
        self.connect(move |courier| courier.use_key(&key));
    }

    fn connect(&self, ask: impl FnOnce(&Courier) -> std::result::Result<(), String> + Send + 'static) {
        let (shared, courier) = (self.shared.clone(), self.courier.clone());
        std::thread::spawn(move || match ask(&courier) {
            Ok(()) => {
                shared.change_settings(|s| s.send = true);
                courier.set_sending(true);
                shared.send(Event::Joined);
            }
            Err(e) => shared.send(Event::NotJoined(e)),
        });
    }

    /// Takes the report away here and from the author of the world.
    pub fn delete(&self, number: u32) -> Result<()> {
        let id = self.store.get(number).map(|report| report.id);
        self.store.delete(number)?;
        if let Some(id) = id {
            self.courier.deleted(&id);
        }
        Ok(())
    }

    /// Makes reports of the photos that were taken without the program, or leaves them alone for good.
    pub fn answer_missed(&self, missed: Vec<Found>, take: bool) {
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let last = missed.iter().map(|f| f.at).max().unwrap_or(0);
            if take {
                let make = |found: &Found| {
                    let picture = Picture::from_bytes(&std::fs::read(&found.path)?)?;
                    shared.create(found.at, Source::Photo, &found.stay, Lens::Photo, &picture)
                };
                shared.add(missed.iter().map(|found| (found.path.as_path(), make(found))));
            }
            shared.change_settings(|s| s.photos_until = s.photos_until.max(last));
        });
    }

    /// Makes a report of every picture.
    pub fn add_reports(&self, paths: Vec<PathBuf>) {
        let shared = self.shared.clone();
        std::thread::spawn(move || shared.add(paths.iter().map(|path| (path.as_path(), shared.add_file(path)))));
    }

    pub fn add_report_from_pixels(&self, image: RgbaImage) {
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let made = Picture::from_pixels(&image).and_then(|picture| shared.create_plain(gamelog::now(), &picture));
            shared.add([(Path::new(tr("буфер обміну", "clipboard")), made)].into_iter());
        });
    }

    pub fn add_references(&self, number: u32, paths: Vec<PathBuf>) {
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            for path in paths {
                let read = || Picture::from_bytes(&std::fs::read(&path)?);
                match read() {
                    Ok(picture) => shared.reference(number, &picture),
                    Err(e) => shared.not_added(&path, &e),
                }
            }
        });
    }

    pub fn add_reference_from_pixels(&self, number: u32, image: RgbaImage) {
        let shared = self.shared.clone();
        std::thread::spawn(move || match Picture::from_pixels(&image) {
            Ok(picture) => shared.reference(number, &picture),
            Err(e) => {
                shared.problem(say!("Не вдалося вставити зображення: {e:#}", "Could not paste the picture: {e:#}"))
            }
        });
    }

    /// `numbers` come in the order in which they go into the file.
    pub fn export(&self, numbers: Vec<u32>, path: PathBuf) {
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let reports: Vec<_> = numbers.iter().filter_map(|&n| shared.store.get(n)).collect();
            match crate::export::write_zip(&shared.store, &reports, &path, gamelog::now()) {
                Ok(()) => {
                    let reports = text::reports(reports.len());
                    shared.send(Event::Done(say!(
                        "Вивантажено {reports}: {}",
                        "Exported {reports}: {}",
                        path.display()
                    )));
                }
                Err(e) => shared.problem(say!("Не вдалося вивантажити: {e:#}", "Could not export: {e:#}")),
            }
        });
    }
}

impl Shared {
    fn send(&self, event: Event) {
        let _ = self.events.send(event);
        (self.wake)();
    }

    fn problem(&self, text: String) {
        self.send(Event::Problem(text));
    }

    fn not_added(&self, path: &Path, error: &anyhow::Error) {
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
        self.problem(say!("Не вдалося додати «{name}»: {error:#}", "Could not add “{name}”: {error:#}"));
    }

    fn change_settings(&self, change: impl FnOnce(&mut Settings)) -> Settings {
        let mut settings = self.settings.lock().unwrap();
        let before = settings.clone();
        change(&mut settings);
        settings.language.unwrap_or(self.language).apply();
        if *settings != before
            && let Err(e) = self.file.write(&settings)
        {
            self.problem(say!("Не вдалося зберегти налаштування: {e:#}", "Could not save the settings: {e:#}"));
        }
        settings.clone()
    }

    // ---- Making reports ----

    fn capture(&self, window: isize) {
        let made = capture::window(windows::Win32::Foundation::HWND(window as _)).and_then(|(image, at)| {
            let nothing = Seen::new(None, at);
            Ok((at, self.create(at, Source::Hotkey, &nothing, Lens::Screen, &Picture::from_pixels(&image)?)?))
        });
        match made {
            Ok((at, number)) => {
                self.wait(number, at, Lens::Screen);
                self.send(Event::Captured { number, window });
            }
            Err(e) => {
                self.problem(say!("Не вдалося зняти вікно гри: {e:#}", "Could not capture the game's window: {e:#}"))
            }
        }
    }

    fn create(&self, at: i64, source: Source, seen: &Seen, lens: Lens, picture: &Picture) -> Result<u32> {
        let (world, pose) = place(seen, lens);
        Ok(self.store.create(Draft { at, source, world, pose }, picture)?.number)
    }

    fn create_plain(&self, at: i64, picture: &Picture) -> Result<u32> {
        self.create(at, Source::File, &Seen::new(None, at), Lens::Screen, picture)
    }

    /// A photo from VRChat finds its place in the log, if the log is still there.
    fn add_file(&self, path: &Path) -> Result<u32> {
        let bytes = std::fs::read(path)?;
        let picture = Picture::from_bytes(&bytes)?;
        let world = imaging::photo_world(&bytes);
        let Some((at, world)) = gamelog::photo_time(path).zip(world) else {
            let modified = path.metadata().and_then(|m| m.modified()).ok();
            let at = modified.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64);
            return self.create_plain(at.unwrap_or_else(gamelog::now), &picture);
        };
        let here = |seen: &Seen| seen.room.as_ref().is_some_and(|room| room.world_id == world.id);
        if let Some(seen) = gamelog::moment(&self.log_dir, at).filter(here) {
            return self.create(at, Source::Photo, &seen, Lens::Photo, &picture);
        }
        let world = Some(World { id: world.id, name: world.name, version: None });
        let draft = Draft { at, source: Source::Photo, world, pose: Err(NoPose::NotInLog) };
        Ok(self.store.create(draft, &picture)?.number)
    }

    fn add<'a>(&self, made: impl Iterator<Item = (&'a Path, Result<u32>)>) {
        let mut numbers = Vec::new();
        for (path, result) in made {
            match result {
                Ok(number) => numbers.push(number),
                Err(e) => self.not_added(path, &e),
            }
        }
        if !numbers.is_empty() {
            self.send(Event::Added { numbers });
        }
    }

    fn reference(&self, number: u32, picture: &Picture) {
        match self.store.add_reference(number, picture) {
            Ok(()) => (self.wake)(),
            Err(e) => self.problem(say!("Не вдалося додати референс: {e:#}", "Could not add the reference: {e:#}")),
        }
    }

    // ---- The log ----

    fn follow(self: Arc<Self>) {
        const LOOK_AT_PROCESSES: Duration = Duration::from_secs(2);
        let mut follower = Follower::new(self.log_dir.clone());
        let mut shown = None;
        let mut looked: Option<Instant> = None;
        let mut running = false;
        loop {
            let mut photos = Vec::new();
            follower.poll(&mut |tracker, event| match event {
                gamelog::Event::Photo(photo) if photo.at >= self.started_at => {
                    let seen = Seen::new(tracker.stay.as_ref(), photo.at);
                    photos.push((photo, seen));
                }
                gamelog::Event::Leaving => self.refine(tracker),
                _ => {}
            });
            for (photo, seen) in photos {
                self.change_settings(|s| s.photos_until = s.photos_until.max(photo.at));
                if self.wants(&seen) {
                    let shared = self.clone();
                    std::thread::spawn(move || shared.take_photo(&photo, &seen));
                }
            }
            self.refine(&follower.tracker);

            if looked.is_none_or(|at| at.elapsed() >= LOOK_AT_PROCESSES) {
                running = game::is_running(&self.game_exe);
                looked = Some(Instant::now());
            }
            let state = state(running, &follower.tracker);
            if shown.as_ref() != Some(&state) {
                shown = Some(state.clone());
                self.send(Event::Game(state));
            }
            std::thread::sleep(POLL);
        }
    }

    fn wants(&self, seen: &Seen) -> bool {
        match self.settings.lock().unwrap().photos {
            Photos::Never => false,
            Photos::AllWorlds => true,
            Photos::CollectingWorlds => {
                let known = seen.room.as_ref().is_some_and(|r| COLLECTING.iter().any(|(id, _)| *id == r.world_id));
                known || seen.wrote || seen.newer
            }
        }
    }

    fn take_photo(&self, photo: &PhotoFile, seen: &Seen) {
        // The line may come before the last bytes of the file.
        let read = || Picture::from_bytes(&std::fs::read(&photo.path)?);
        let mut picture = read();
        for i in 1..10 {
            if picture.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100 * i));
            picture = read();
        }
        match picture.and_then(|picture| self.create(photo.at, Source::Photo, seen, Lens::Photo, &picture)) {
            Ok(number) => {
                self.wait(number, photo.at, Lens::Photo);
                self.send(Event::Photo { number });
            }
            Err(e) => self.not_added(&photo.path, &e),
        }
    }

    fn wait(&self, number: u32, at: i64, lens: Lens) {
        self.waiting.lock().unwrap().push(Waiting { number, at, lens, until: Instant::now() + LATE_LINES });
    }

    /// Looks for the places of fresh reports again, because new lines may have come.
    fn refine(&self, tracker: &Tracker) {
        let mut waiting = self.waiting.lock().unwrap();
        let before = self.store.revision();
        waiting.retain(|w| {
            // The room of the picture may be left by now.
            let Some(stay) = tracker.stay.as_ref().filter(|s| s.entered_at <= w.at) else {
                return Instant::now() < w.until;
            };
            let (world, pose) = place(&Seen::new(Some(stay), w.at), w.lens);
            let saved = self.store.update(w.number, |report| {
                report.world = world;
                (report.pose, report.no_pose) = match pose {
                    Ok(pose) => (Some(pose), None),
                    Err(reason) => (None, Some(reason)),
                };
            });
            if let Err(e) = saved {
                self.problem(format!("{e:#}"));
                return false;
            }
            !stay.track.settled(w.at) && Instant::now() < w.until
        });
        if self.store.revision() != before {
            (self.wake)();
        }
    }

    fn look_for_missed(&self) {
        let since = self.settings.lock().unwrap().photos_until;
        let mut missed = gamelog::photos_since(&self.log_dir, since);
        missed.retain(|f| f.at < self.started_at && self.wants(&f.stay) && f.path.is_file());
        if !missed.is_empty() {
            self.send(Event::Missed(missed));
        }
    }
}

fn state(running: bool, tracker: &Tracker) -> GameState {
    let Some(stay) = tracker.stay.as_ref().filter(|_| running) else {
        return GameState { running, ..Default::default() };
    };
    let link = match (&stay.track.newer, stay.track.is_empty()) {
        (true, _) => Link::Newer,
        (_, false) => Link::Works,
        (_, true) => Link::Silent,
    };
    GameState { running, world: world(&Seen::new(Some(stay), 0)), link }
}

fn world(seen: &Seen) -> Option<World> {
    let room = seen.room.clone()?;
    Some(World { id: room.world_id, name: room.world_name, version: seen.world_version.clone() })
}

fn place(seen: &Seen, lens: Lens) -> (Option<World>, Result<Pose, NoPose>) {
    let pose = match &seen.sample {
        Some(sample) => Ok(Pose::new(sample.clone(), lens, seen.vr)),
        None if seen.newer => Err(NoPose::NewerFormat),
        None if seen.wrote => Err(NoPose::NothingThen),
        None if seen.room.is_some() => Err(NoPose::WorldSilent),
        None => Err(NoPose::NotInLog),
    };
    (world(seen), pose)
}
