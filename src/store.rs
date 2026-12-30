//! The collected bugs. Each one is a folder with `report.json` and its pictures, so it can be read without this program.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use anyhow::{Context, Result};
use chrono::{DateTime, Local, SecondsFormat, TimeZone};
use serde::{Deserialize, Serialize};

use crate::imaging::Picture;
use crate::language::{say, tr};
use crate::pose::Pose;

const FORMAT: u32 = 1;
const FILE: &str = "report.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The key was pressed and the game window was taken.
    Hotkey,
    /// A photo made with VRChat's camera.
    Photo,
    /// A picture added by hand.
    File,
    /// Only text, without a picture of the world: a suggestion or a remark.
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Open,
    Fixed,
    /// The author of the world has decided not to change anything.
    Declined,
}

/// Why a report has no place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoPose {
    /// The world has no World Bugs script, or it did not write anything.
    WorldSilent,
    /// The script writes in a format that this program does not know yet.
    NewerFormat,
    /// The script works, but was silent at that moment.
    NothingThen,
    /// The log does not say where the visitor was: it is gone, or the picture is not from VRChat.
    NotInLog,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct World {
    pub id: String,
    pub name: String,
    /// What the author wrote into the script before the upload.
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Image {
    pub file: String,
    pub width: u32,
    pub height: u32,
}

/// A point on the picture, as parts of its width and height from the top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub format: u32,
    /// Different for every report of every person, unlike the number.
    pub id: String,
    pub number: u32,
    /// When the picture was taken: `2026-12-30T15:42:10.123+02:00`.
    pub taken_at: String,
    pub source: Source,
    pub status: Status,
    pub comment: String,
    pub world: Option<World>,
    pub pose: Option<Pose>,
    /// Present only when there is a picture, but no pose.
    pub no_pose: Option<NoPose>,
    /// Absent from a suggestion.
    pub shot: Option<Image>,
    #[serde(default)]
    pub marks: Vec<Mark>,
    #[serde(default)]
    pub references: Vec<Image>,
    /// What the author of the world has answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    /// The address of the issue on GitHub that the author has made from this report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
}

impl Report {
    /// A suggestion or a remark. It has no picture of its own and no place.
    pub fn is_text(&self) -> bool {
        self.shot.is_none()
    }

    /// The report without what the author of the world has added to it.
    pub fn own(&self) -> Report {
        Report { answer: None, issue: None, ..self.clone() }
    }

    pub fn pictures(&self) -> impl Iterator<Item = &Image> {
        self.shot.iter().chain(&self.references)
    }
}

/// What is known when a report is made.
#[derive(Debug, Clone)]
pub struct Draft {
    /// Unix time in milliseconds.
    pub at: i64,
    pub source: Source,
    pub world: Option<World>,
    pub pose: Result<Pose, NoPose>,
}

pub struct Store {
    dir: PathBuf,
    /// Whether deleted reports go to the Recycle Bin.
    recycle: bool,
    reports: Mutex<BTreeMap<u32, Entry>>,
    revision: AtomicU64,
}

struct Entry {
    report: Report,
    written: Option<SystemTime>,
}

impl Store {
    pub fn open(dir: &Path, recycle: bool) -> Result<Self> {
        std::fs::create_dir_all(dir)
            .with_context(|| say!("не вдалося створити теку {}", "could not create the folder {}", dir.display()))?;
        let store = Self { dir: dir.to_owned(), recycle, reports: Mutex::default(), revision: AtomicU64::new(1) };
        store.reload();
        Ok(store)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn folder(&self, number: u32) -> PathBuf {
        self.dir.join(format!("{number:04}"))
    }

    /// Grows with every change.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }

    fn changed(&self) {
        self.revision.fetch_add(1, Ordering::AcqRel);
    }

    /// The newest first.
    pub fn all(&self) -> Vec<Report> {
        self.reports.lock().unwrap().values().rev().map(|e| e.report.clone()).collect()
    }

    pub fn get(&self, number: u32) -> Option<Report> {
        self.reports.lock().unwrap().get(&number).map(|e| e.report.clone())
    }

    /// When the report was last written.
    pub fn changed_at(&self, number: u32) -> Option<SystemTime> {
        self.reports.lock().unwrap().get(&number)?.written
    }

    /// Takes in what somebody has changed in the folder, for example an agent that marked a bug as fixed.
    pub fn reload(&self) {
        let mut reports = self.reports.lock().unwrap();
        let mut found = BTreeMap::new();
        let mut changed = false;
        for entry in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let Some(number) = entry.file_name().to_str().and_then(|name| name.parse::<u32>().ok()) else { continue };
            let path = entry.path().join(FILE);
            let written = modified(&path);
            if let Some(known) = reports.remove(&number) {
                if known.written == written {
                    found.insert(number, known);
                    continue;
                }
                changed = true;
            }
            let report = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice::<Report>(&bytes).ok());
            if let Some(mut report) = report.filter(|r| r.format <= FORMAT) {
                report.number = number;
                found.insert(number, Entry { report, written });
                changed = true;
            }
        }
        // What is left has disappeared from the disk.
        changed |= !reports.is_empty();
        *reports = found;
        if changed {
            self.changed();
        }
    }

    pub fn create(&self, draft: Draft, shot: &Picture) -> Result<Report> {
        self.make(draft, Some(shot))
    }

    /// Makes an empty suggestion about a world.
    pub fn create_text(&self, at: i64, world: World) -> Result<Report> {
        self.make(Draft { at, source: Source::Text, world: Some(world), pose: Err(NoPose::NotInLog) }, None)
    }

    fn make(&self, draft: Draft, shot: Option<&Picture>) -> Result<Report> {
        let mut reports = self.reports.lock().unwrap();
        let number = self.next_number(&reports);
        let folder = self.folder(number);
        std::fs::create_dir_all(&folder)?;
        let (pose, no_pose) = match draft.pose {
            Ok(pose) => (Some(pose), None),
            Err(reason) => (None, shot.map(|_| reason)),
        };
        let report = Report {
            format: FORMAT,
            id: format!("{:032x}", fastrand::u128(..)),
            number,
            taken_at: time_text(draft.at),
            source: draft.source,
            status: Status::Open,
            comment: String::new(),
            world: draft.world,
            pose,
            no_pose,
            shot: shot.map(|picture| write_picture(&folder, "shot", picture)).transpose()?,
            marks: Vec::new(),
            references: Vec::new(),
            answer: None,
            issue: None,
        };
        let written = write(&folder, &report)?;
        // A number is not used again, or "bug 12" in an old message would point to another bug.
        std::fs::write(self.dir.join("last-number"), number.to_string())?;
        reports.insert(number, Entry { report: report.clone(), written });
        self.changed();
        Ok(report)
    }

    fn next_number(&self, reports: &BTreeMap<u32, Entry>) -> u32 {
        let noted = std::fs::read_to_string(self.dir.join("last-number")).ok().and_then(|t| t.trim().parse().ok());
        let last = reports.keys().next_back().copied().unwrap_or(0).max(noted.unwrap_or(0));
        // A folder whose report cannot be read is not overwritten.
        (last + 1..).find(|&number| !self.folder(number).exists()).unwrap_or(last + 1)
    }

    /// Changes a report and saves it. Does nothing if it is gone.
    pub fn update(&self, number: u32, change: impl FnOnce(&mut Report)) -> Result<()> {
        let mut reports = self.reports.lock().unwrap();
        let Some(entry) = reports.get_mut(&number) else { return Ok(()) };
        let mut report = entry.report.clone();
        change(&mut report);
        if report != entry.report {
            entry.written = write(&self.folder(number), &report)?;
            entry.report = report;
            self.changed();
        }
        Ok(())
    }

    pub fn add_reference(&self, number: u32, picture: &Picture) -> Result<()> {
        let folder = self.folder(number);
        let free = (1..)
            .map(|i| format!("ref-{i}"))
            .find(|name| !["png", "jpg"].iter().any(|extension| folder.join(format!("{name}.{extension}")).exists()));
        let image = write_picture(&folder, &free.unwrap(), picture)?;
        self.update(number, |report| report.references.push(image))
    }

    pub fn remove_reference(&self, number: u32, file: &str) -> Result<()> {
        self.update(number, |report| report.references.retain(|r| r.file != file))?;
        self.discard(&self.folder(number).join(file))
    }

    pub fn delete(&self, number: u32) -> Result<()> {
        self.discard(&self.folder(number))?;
        self.reports.lock().unwrap().remove(&number);
        self.changed();
        Ok(())
    }

    fn discard(&self, path: &Path) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        if self.recycle {
            trash::delete(path).context(tr("не вдалося перемістити в кошик", "could not move it to the Recycle Bin"))
        } else if path.is_dir() {
            Ok(std::fs::remove_dir_all(path)?)
        } else {
            Ok(std::fs::remove_file(path)?)
        }
    }
}

fn write_picture(folder: &Path, name: &str, picture: &Picture) -> Result<Image> {
    let file = format!("{name}.{}", picture.extension);
    std::fs::write(folder.join(&file), &picture.bytes)
        .context(tr("не вдалося зберегти зображення", "could not save the picture"))?;
    Ok(Image { file, width: picture.width, height: picture.height })
}

/// The old file stays whole until the new one is complete.
fn write(folder: &Path, report: &Report) -> Result<Option<SystemTime>> {
    let path = folder.join(FILE);
    let fresh = folder.join("report.json.new");
    std::fs::write(&fresh, serde_json::to_vec_pretty(report)?)
        .context(tr("не вдалося зберегти звіт", "could not save the report"))?;
    std::fs::rename(&fresh, &path).context(tr("не вдалося зберегти звіт", "could not save the report"))?;
    Ok(modified(&path))
}

fn modified(path: &Path) -> Option<SystemTime> {
    path.metadata().and_then(|m| m.modified()).ok()
}

pub fn time_text(at: i64) -> String {
    let time: DateTime<Local> = Local.timestamp_millis_opt(at).single().unwrap_or_else(Local::now);
    time.to_rfc3339_opts(SecondsFormat::Millis, false)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::pose::{Lens, Point, View};
    use image::{Rgba, RgbaImage};

    pub fn picture(shade: u8) -> Picture {
        Picture::from_pixels(&RgbaImage::from_pixel(16, 9, Rgba([shade, 80, 120, 255]))).unwrap()
    }

    pub fn pose() -> Pose {
        let camera = View {
            x: 12.345,
            y: 1.702,
            z: -88.12,
            yaw: 245.6,
            pitch: -10.0,
            roll: 0.0,
            fov: 60.0,
            width: 16,
            height: 9,
        };
        Pose { lens: Lens::Screen, camera, player: Point { x: 12.3, y: 0.05, z: -88.1 }, vr: false, fov_exact: true }
    }

    pub fn draft() -> Draft {
        let world = World { id: "wrld_1".into(), name: "Kyiv".into(), version: Some("2026-12-30".into()) };
        Draft { at: 1798637330123, source: Source::Hotkey, world: Some(world), pose: Ok(pose()) }
    }

    fn open(dir: &tempfile::TempDir) -> Store {
        Store::open(&dir.path().join("reports"), false).unwrap()
    }

    #[test]
    fn a_report_is_the_same_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(&dir);
        store.create(draft(), &picture(1)).unwrap();
        store.add_reference(1, &picture(2)).unwrap();
        store
            .update(1, |r| {
                r.comment = "Бордюр висить у повітрі".into();
                r.marks.push(Mark { x: 0.25, y: 0.5 });
            })
            .unwrap();

        let report = open(&dir).get(1).unwrap();
        assert_eq!(report, store.get(1).unwrap());
        assert_eq!(report.pose, Some(pose()));
        assert_eq!(report.references[0].file, "ref-1.png");
        assert_eq!(std::fs::read(store.folder(1).join("ref-1.png")).unwrap(), picture(2).bytes);
        assert_eq!(DateTime::parse_from_rfc3339(&report.taken_at).unwrap().timestamp_millis(), 1798637330123);
    }

    #[test]
    fn a_report_without_a_place_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(&dir);
        store.create(Draft { pose: Err(NoPose::WorldSilent), world: None, ..draft() }, &picture(1)).unwrap();
        let text = std::fs::read_to_string(store.folder(1).join(FILE)).unwrap();
        assert!(text.contains(r#""pose": null"#) && text.contains(r#""no_pose": "world_silent""#), "{text}");
    }

    #[test]
    fn numbers_are_not_used_twice() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(&dir);
        store.create(draft(), &picture(1)).unwrap();
        store.create(draft(), &picture(1)).unwrap();
        store.delete(2).unwrap();
        assert!(!store.folder(2).exists());
        assert_eq!(store.create(draft(), &picture(1)).unwrap().number, 3);
        assert_eq!(store.all().iter().map(|r| r.number).collect::<Vec<_>>(), [3, 1]);
        // Something this program cannot read is in the way.
        std::fs::create_dir(store.folder(4)).unwrap();
        assert_eq!(open(&dir).create(draft(), &picture(1)).unwrap().number, 5);
    }

    #[test]
    fn a_freed_reference_name_is_used_again_only_when_the_file_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(&dir);
        store.create(draft(), &picture(1)).unwrap();
        for shade in [2, 3] {
            store.add_reference(1, &picture(shade)).unwrap();
        }
        store.remove_reference(1, "ref-1.png").unwrap();
        store.add_reference(1, &picture(4)).unwrap();
        let files: Vec<_> = store.get(1).unwrap().references.into_iter().map(|r| r.file).collect();
        assert_eq!(files, ["ref-2.png", "ref-1.png"]);
        assert_eq!(std::fs::read(store.folder(1).join("ref-2.png")).unwrap(), picture(3).bytes);
    }

    #[test]
    fn changes_made_outside_are_taken_in() {
        let dir = tempfile::tempdir().unwrap();
        let store = open(&dir);
        for _ in 0..2 {
            store.create(draft(), &picture(1)).unwrap();
        }
        let before = store.revision();
        store.reload();
        assert_eq!(store.revision(), before);

        let path = store.folder(1).join(FILE);
        let text = std::fs::read_to_string(&path).unwrap().replace(r#""open""#, r#""fixed""#);
        std::fs::write(&path, text).unwrap();
        let later = SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(later).unwrap();
        std::fs::remove_dir_all(store.folder(2)).unwrap();
        store.reload();
        assert!(store.revision() > before);
        assert_eq!(store.get(1).unwrap().status, Status::Fixed);
        assert_eq!(store.get(2), None);
    }
}
