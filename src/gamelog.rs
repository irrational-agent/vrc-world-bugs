//! Follows VRChat's log. Takes from it only the world, the photos and the lines of the world script: the log also names
//! the people around, and none of that is kept.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::{Local, NaiveDateTime, TimeZone};

use crate::pose::{self, Sample, Track};

/// `2026.12.21 09:49:13 Debug      -  ` precedes every message.
const MESSAGE_AT: usize = 34;
const TIME_LEN: usize = 19;
const PHOTO: &[u8] = b"[VRC Camera] Took screenshot to: ";

#[derive(Debug, Clone, PartialEq)]
pub struct Room {
    pub world_id: String,
    pub world_name: String,
}

/// The room the visitor is in and what its script has written.
#[derive(Debug, Clone, PartialEq)]
pub struct Stay {
    pub room: Room,
    pub entered_at: i64,
    pub track: Track,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhotoFile {
    pub path: PathBuf,
    /// Unix time in milliseconds.
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Entered,
    /// The stay is still there while this is handled.
    Leaving,
    Photo(PhotoFile),
}

/// Turns log lines into the current stay.
#[derive(Debug, Default)]
pub struct Tracker {
    pub stay: Option<Stay>,
    next_world_name: String,
}

impl Tracker {
    pub fn feed(&mut self, line: &[u8], sink: &mut impl FnMut(&Self, Event)) {
        let Some(message) = line.get(MESSAGE_AT..) else { return };
        if message.starts_with(pose::TAG.as_bytes()) {
            if let Some(stay) = &mut self.stay
                && let Some(line) = pose::parse(&String::from_utf8_lossy(message))
            {
                stay.track.add(line);
            }
        } else if let Some(event) = message.strip_prefix(b"[Behaviour] ") {
            let event = String::from_utf8_lossy(event);
            let event = event.trim_end();
            if let Some(name) = event.strip_prefix("Entering Room: ") {
                self.next_world_name = name.to_owned();
            } else if let Some(location) = event.strip_prefix("Joining ").filter(|l| l.starts_with("wrld_")) {
                self.leave(sink);
                // What follows the world in the location may name the owner of the room.
                let world_id = location.split(':').next().unwrap_or_default().to_owned();
                let room = Room { world_id, world_name: self.next_world_name.clone() };
                let entered_at = line_time(line).unwrap_or_else(now);
                self.stay = Some(Stay { room, entered_at, track: Track::default() });
                sink(self, Event::Entered);
            } else if event == "OnLeftRoom" {
                self.leave(sink);
            }
        } else if let Some(path) = message.strip_prefix(PHOTO) {
            let path = PathBuf::from(String::from_utf8_lossy(path).trim_end());
            let at = photo_time(&path).or_else(|| line_time(line)).unwrap_or_else(now);
            sink(self, Event::Photo(PhotoFile { path, at }));
        } else if message.starts_with(b"VRCApplication: ") && contains(message, b"ApplicationQuit") {
            self.leave(sink);
        }
    }

    fn leave(&mut self, sink: &mut impl FnMut(&Self, Event)) {
        if self.stay.is_some() {
            sink(self, Event::Leaving);
            self.stay = None;
        }
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

pub fn now() -> i64 {
    millis(SystemTime::now())
}

fn millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

fn line_time(line: &[u8]) -> Option<i64> {
    local(std::str::from_utf8(line.get(..TIME_LEN)?).ok()?, "%Y.%m.%d %H:%M:%S")
}

fn local(text: &str, format: &str) -> Option<i64> {
    let naive = NaiveDateTime::parse_from_str(text, format).ok()?;
    Some(Local.from_local_datetime(&naive).earliest()?.timestamp_millis())
}

/// The log counts in seconds, but the name of a photo has milliseconds:
/// `VRChat_2026-12-29_18-32-53.845_1920x1080.png`.
pub fn photo_time(path: &Path) -> Option<i64> {
    const LEN: usize = "2026-12-29_18-32-53.845".len();
    let name = path.file_name()?.to_str()?;
    (0..name.len()).filter_map(|i| name.get(i..i + LEN)).find_map(|part| local(part, "%Y-%m-%d_%H-%M-%S%.3f"))
}

/// Reads the newest log as it grows.
pub struct Follower {
    dir: PathBuf,
    file: Option<PathBuf>,
    offset: u64,
    /// The start of a line whose end is not written yet.
    partial: Vec<u8>,
    pub tracker: Tracker,
}

/// A log can take tens of megabytes when the program starts in the middle of a visit.
const CHUNK: usize = 1 << 20;

impl Follower {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, file: None, offset: 0, partial: Vec::new(), tracker: Tracker::default() }
    }

    /// Reads what was added since the last call.
    pub fn poll(&mut self, sink: &mut impl FnMut(&Tracker, Event)) {
        let Some(newest) = logs(&self.dir).pop() else { return };
        if self.file.as_ref() != Some(&newest) {
            self.tracker.leave(sink);
            self.tracker = Tracker::default();
            self.file = Some(newest.clone());
            self.offset = 0;
            self.partial.clear();
        }
        let _ = self.read(&newest, sink);
    }

    fn read(&mut self, path: &Path, sink: &mut impl FnMut(&Tracker, Event)) -> std::io::Result<()> {
        let mut file = File::open(path)?;
        if file.metadata()?.len() <= self.offset {
            return Ok(());
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let mut chunk = vec![0; CHUNK];
        loop {
            let len = file.read(&mut chunk)?;
            if len == 0 {
                return Ok(());
            }
            self.offset += len as u64;
            self.partial.extend_from_slice(&chunk[..len]);
            let Some(end) = self.partial.iter().rposition(|&b| b == b'\n') else { continue };
            let rest = self.partial.split_off(end + 1);
            let complete = std::mem::replace(&mut self.partial, rest);
            for line in complete.split(|&b| b == b'\n') {
                self.tracker.feed(line, sink);
            }
        }
    }
}

/// A moment in an old log.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    pub at: i64,
    pub stay: Seen,
}

/// What was known about the room at that moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub room: Option<Room>,
    pub world_version: Option<String>,
    pub vr: bool,
    pub newer: bool,
    /// Whether the script of the world has written anything during the stay.
    pub wrote: bool,
    pub sample: Option<Sample>,
}

impl Seen {
    pub fn new(stay: Option<&Stay>, at: i64) -> Self {
        let track = stay.map(|s| &s.track);
        let hello = track.and_then(|t| t.hello.as_ref());
        Self {
            room: stay.map(|s| s.room.clone()),
            world_version: hello.map(|h| h.world_version.clone()).filter(|v| !v.is_empty()),
            vr: hello.is_some_and(|h| h.vr),
            newer: track.is_some_and(|t| t.newer),
            wrote: track.is_some_and(|t| t.hello.is_some() || !t.is_empty()),
            sample: track.and_then(|t| t.at(at)),
        }
    }
}

/// The photos taken after `since` that the logs still remember, the oldest first.
pub fn photos_since(dir: &Path, since: i64) -> Vec<Found> {
    let mut found = Vec::new();
    for path in logs(dir).into_iter().filter(|path| modified(path) >= since) {
        let mut waiting: Vec<PhotoFile> = Vec::new();
        let last = each_line(&path, |tracker, line| {
            let mut fresh = Vec::new();
            tracker.feed(line, &mut |tracker, event| match event {
                Event::Photo(photo) if photo.at > since => fresh.push(photo),
                // Nothing more will be known about the photos of this room.
                Event::Leaving => found.extend(waiting.drain(..).map(|p| settle(p, tracker))),
                _ => {}
            });
            waiting.extend(fresh);
            waiting.retain(|photo| {
                let settled = tracker.stay.as_ref().is_some_and(|s| s.track.settled(photo.at));
                if settled {
                    found.push(settle(photo.clone(), tracker));
                }
                !settled
            });
            true
        });
        found.extend(waiting.drain(..).map(|p| settle(p, &last)));
    }
    found.sort_by_key(|f| f.at);
    found
}

fn settle(photo: PhotoFile, tracker: &Tracker) -> Found {
    Found { stay: Seen::new(tracker.stay.as_ref(), photo.at), path: photo.path, at: photo.at }
}

/// What the logs know about a moment in the past.
pub fn moment(dir: &Path, at: i64) -> Option<Seen> {
    let started = |path: &PathBuf| local(path.file_stem()?.to_str()?, "output_log_%Y-%m-%d_%H-%M-%S");
    let path = logs(dir).into_iter().rfind(|path| started(path).is_some_and(|time| time <= at))?;
    if modified(&path) < at {
        return None;
    }
    let mut answer = None;
    let last = each_line(&path, |tracker, line| {
        // The log counts in whole seconds, so a line of the same second may be a later one.
        if tracker.stay.is_none() && line_time(line).is_some_and(|time| time > at) {
            answer = Some(Seen::new(None, at));
            return false;
        }
        tracker.feed(line, &mut |tracker, event| {
            if event == Event::Leaving && line_time(line).is_some_and(|time| time + 999 >= at) {
                answer = Some(Seen::new(tracker.stay.as_ref(), at));
            }
        });
        if let Some(stay) = tracker.stay.as_ref().filter(|s| s.track.settled(at)) {
            answer = Some(Seen::new(Some(stay), at));
        }
        answer.is_none()
    });
    let seen = answer.unwrap_or_else(|| Seen::new(last.stay.as_ref(), at));
    seen.room.is_some().then_some(seen)
}

/// Runs a log through a tracker of its own until `each` returns false.
fn each_line(path: &Path, mut each: impl FnMut(&mut Tracker, &[u8]) -> bool) -> Tracker {
    let mut tracker = Tracker::default();
    let Ok(file) = File::open(path) else { return tracker };
    let mut reader = BufReader::with_capacity(1 << 16, file);
    let mut line = Vec::new();
    while reader.read_until(b'\n', &mut line).is_ok_and(|len| len > 0) {
        if !each(&mut tracker, &line) {
            break;
        }
        line.clear();
    }
    tracker
}

fn modified(path: &Path) -> i64 {
    // Windows may be late to note the time of a file that is still being written.
    let slack = Duration::from_secs(60);
    path.metadata().and_then(|m| m.modified()).map_or(0, |time| millis(time + slack))
}

/// The start time is part of the name, so the names sort by age.
fn logs(dir: &Path) -> Vec<PathBuf> {
    let is_log = |path: &PathBuf| {
        let name = path.file_name().and_then(|n| n.to_str());
        name.is_some_and(|n| n.starts_with("output_log_") && n.ends_with(".txt"))
    };
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut logs: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).filter(is_log).collect();
    logs.sort();
    logs
}
