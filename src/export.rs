//! Hands the reports over: a ZIP that a person or an agent can work from without this program.

use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result};
use serde::Serialize;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::language::{say, tr};
use crate::store::{Report, Source, Status, Store};
use crate::text;

/// The whole list in one file, so that nobody has to walk the folders.
#[derive(Serialize)]
struct List<'a> {
    format: u32,
    exported_at: String,
    program: String,
    units: &'static str,
    reports: Vec<Item<'a>>,
}

#[derive(Serialize)]
struct Item<'a> {
    /// Where the pictures of this report are.
    folder: String,
    #[serde(flatten)]
    report: &'a Report,
}

const UNITS: &str = "Unity world space. x, y, z in metres; yaw, pitch, roll and fov in degrees. Yaw 0 looks along +Z, \
    90 along +X. Positive pitch looks down. fov is vertical. Camera rotation is Quaternion.Euler(pitch, yaw, roll). \
    marks are fractions of the shot's width and height from its top left corner; \
    Camera.ViewportPointToRay takes (x, 1 - y).";

/// Writes the reports to `path`. The order is kept.
pub fn write_zip(store: &Store, reports: &[Report], path: &Path, at: i64) -> Result<()> {
    // An export that breaks off must not leave a file that looks complete.
    let fresh = path.with_extension("zip.new");
    let result = fill(store, reports, &fresh, at).and_then(|()| Ok(std::fs::rename(&fresh, path)?));
    if result.is_err() {
        let _ = std::fs::remove_file(&fresh);
    }
    result
}

fn fill(store: &Store, reports: &[Report], path: &Path, at: i64) -> Result<()> {
    let file =
        File::create(path).with_context(|| say!("не вдалося створити {}", "could not create {}", path.display()))?;
    let mut zip = ZipWriter::new(BufWriter::new(file));
    // The pictures are compressed already.
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);

    let items = reports.iter().map(|report| Item { folder: folder(report), report }).collect();
    let list = List {
        format: 1,
        exported_at: crate::store::time_text(at),
        program: format!("World Bugs {}", env!("CARGO_PKG_VERSION")),
        units: UNITS,
        reports: items,
    };
    zip.start_file("reports.json", options)?;
    zip.write_all(&serde_json::to_vec_pretty(&list)?)?;
    zip.start_file("reports.md", options)?;
    zip.write_all(summary(reports).as_bytes())?;
    for report in reports {
        for image in report.pictures() {
            let source = store.folder(report.number).join(&image.file);
            let bytes = std::fs::read(&source).with_context(|| {
                say!("у звіті №{} немає файлу {}", "report #{} has no file {}", report.number, image.file)
            })?;
            zip.start_file(format!("{}/{}", folder(report), image.file), options)?;
            zip.write_all(&bytes)?;
        }
    }
    zip.finish()?.into_inner().map_err(|e| e.into_error())?.sync_all()?;
    Ok(())
}

fn folder(report: &Report) -> String {
    format!("{:04}", report.number)
}

/// The same list for reading.
fn summary(reports: &[Report]) -> String {
    let mut out = format!("# {}\n", tr("Помилки у світі VRChat", "Bugs in a VRChat world"));
    for report in reports {
        let done = match report.status {
            Status::Open => "",
            Status::Fixed => tr(" (виправлено)", " (fixed)"),
            Status::Declined => tr(" (відхилено)", " (declined)"),
        };
        let _ = write!(out, "\n## {}{done}\n\n", say!("№{}", "Bug {}", report.number));
        let comment = report.comment.trim();
        let _ = writeln!(out, "{}\n", if comment.is_empty() { tr("Без коментаря.", "No comment.") } else { comment });
        if let Some(answer) = &report.answer {
            let _ = writeln!(out, "{}: {answer}\n", tr("Відповідь автора світу", "Answer of the author of the world"));
        }
        if let Some(issue) = &report.issue {
            let _ = writeln!(out, "- {}: {issue}", tr("Issue на GitHub", "Issue on GitHub"));
        }
        match &report.pose {
            Some(pose) => {
                let _ = writeln!(out, "- {} `x y z yaw pitch fov`: `{}`", tr("Камера", "Camera"), pose.numbers());
                if pose.camera.roll.abs() >= 0.5 {
                    let _ =
                        writeln!(out, "- {}: {:.1}°", tr("Нахил камери убік (roll)", "Camera roll"), pose.camera.roll);
                }
                if let Some(words) = text::pose_note(report) {
                    let _ = writeln!(out, "- {words}");
                }
                let p = pose.player;
                let feet = tr("Ноги гравця", "Feet of the player");
                let _ = writeln!(out, "- {feet} `x y z`: `{:.3} {:.3} {:.3}`", p.x, p.y, p.z);
            }
            None if report.is_text() => {}
            None => {
                let _ =
                    writeln!(out, "- {}: {}.", tr("Місце невідоме", "Unknown location"), text::no_pose(report.no_pose));
            }
        }
        let size = report.shot.as_ref().map_or((0.0, 0.0), |shot| (shot.width as f32, shot.height as f32));
        for (i, mark) in report.marks.iter().enumerate() {
            let (x, y) = (mark.x * size.0, mark.y * size.1);
            let line = say!(
                "Позначка {} на знімку, пікселі від лівого верхнього кута: {x:.0}, {y:.0}",
                "Mark {} on the picture, pixels from the top left corner: {x:.0}, {y:.0}",
                i + 1
            );
            let _ = writeln!(out, "- {line}");
        }
        if let Some(world) = &report.world {
            let version = world.version.as_ref().map(|v| say!(", версія {v}", ", version {v}")).unwrap_or_default();
            let _ = writeln!(out, "- {}: {}{version}", tr("Світ", "World"), world.name);
        }
        let source = match report.source {
            Source::Hotkey => tr("знімок вікна гри", "screenshot of the game's window"),
            Source::Photo => tr("фото камерою VRChat", "photo with VRChat's camera"),
            Source::File => tr("додане зображення", "added picture"),
            Source::Text => tr("побажання без знімка", "suggestion without a picture"),
        };
        let made = if report.is_text() { tr("Написано", "Written") } else { tr("Знято", "Taken") };
        let _ = writeln!(out, "- {made} {}, {source}\n", text::date(&report.taken_at));
        if let Some(shot) = &report.shot {
            let _ = writeln!(out, "![{}]({}/{})", tr("знімок", "picture"), folder(report), shot.file);
        }
        for (i, image) in report.references.iter().enumerate() {
            let _ = writeln!(out, "![{} {}]({}/{})", tr("референс", "reference"), i + 1, folder(report), image.file);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::{draft, picture};
    use crate::store::{Draft, Mark, NoPose};
    use std::io::Read;

    fn read(zip: &mut zip::ZipArchive<File>, name: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        zip.by_name(name).unwrap().read_to_end(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn everything_is_in_the_zip() {
        crate::language::Language::Ukrainian.apply();
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("reports"), false).unwrap();
        store.create(draft(), &picture(1)).unwrap();
        store.create(Draft { pose: Err(NoPose::WorldSilent), ..draft() }, &picture(2)).unwrap();
        store.add_reference(1, &picture(3)).unwrap();
        store
            .update(1, |r| {
                r.comment = "Бордюр".into();
                r.marks.push(Mark { x: 0.5, y: 0.25 });
            })
            .unwrap();

        let path = dir.path().join("out.zip");
        write_zip(&store, &store.all(), &path, 1798637330123).unwrap();
        let mut zip = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
        let mut names: Vec<_> = zip.file_names().map(|name| name.unwrap().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["0001/ref-1.png", "0001/shot.png", "0002/shot.png", "reports.json", "reports.md"]);
        assert_eq!(read(&mut zip, "0001/ref-1.png"), picture(3).bytes);

        let list: serde_json::Value = serde_json::from_slice(&read(&mut zip, "reports.json")).unwrap();
        let first = &list["reports"][1];
        assert_eq!((&first["folder"], &first["comment"]), (&"0001".into(), &"Бордюр".into()));
        assert_eq!(first["pose"]["camera"]["yaw"], 245.6);
        assert_eq!(first["pose"]["player"]["z"], -88.1);
        assert_eq!(list["reports"][0]["no_pose"], "world_silent");

        let text = String::from_utf8(read(&mut zip, "reports.md")).unwrap();
        assert!(text.contains("`12.345 1.702 -88.120 245.60 -10.00 60.00`"), "{text}");
        assert!(text.contains("кута: 8, 2") && text.contains("світ не передає позицію"), "{text}");
    }

    #[test]
    fn a_suggestion_has_no_place_to_speak_of() {
        crate::language::Language::Ukrainian.apply();
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("reports"), false).unwrap();
        store.create_text(1798637330123, draft().world.unwrap()).unwrap();
        store.update(1, |r| r.comment = "Сніг на дахах".into()).unwrap();
        store.add_reference(1, &picture(3)).unwrap();
        store.reload();
        let text = summary(&store.all());
        assert!(text.contains("Сніг на дахах") && text.contains("побажання без знімка"), "{text}");
        assert!(!text.contains("Місце") && !text.contains("знімок]") && text.contains("(0001/ref-1.png)"), "{text}");
        write_zip(&store, &store.all(), &dir.path().join("out.zip"), 0).unwrap();
    }

    #[test]
    fn a_failed_export_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("reports"), false).unwrap();
        store.create(draft(), &picture(1)).unwrap();
        std::fs::remove_file(store.folder(1).join("shot.png")).unwrap();
        let path = dir.path().join("out.zip");
        let error = write_zip(&store, &store.all(), &path, 0).unwrap_err();
        assert_eq!(error.to_string(), "у звіті №1 немає файлу shot.png");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
