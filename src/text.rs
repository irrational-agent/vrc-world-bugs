//! Ukrainian wording shared by the window and the export.

use crate::pose::Lens;
use crate::store::{NoPose, Report, Source};

pub fn no_pose(reason: Option<NoPose>) -> &'static str {
    match reason {
        Some(NoPose::WorldSilent) => "світ не передає позицію",
        Some(NoPose::NewerFormat) => "світ передає позицію в новішому форматі, оновіть програму",
        Some(NoPose::NothingThen) => "світ не передав позицію в той момент",
        Some(NoPose::NotInLog) | None => "у журналі гри немає цього моменту",
    }
}

/// What to keep in mind about a pose that may differ from the picture.
pub fn pose_note(report: &Report) -> Option<&'static str> {
    let pose = report.pose.as_ref()?;
    if pose.lens == Lens::Screen && report.source == Source::Photo {
        Some("Світ не передав місце камери гри, тому це місце очей. Кадр може відрізнятися.")
    } else if !pose.fov_exact {
        Some("Знято у VR, тому кут огляду може не збігатися з кадром.")
    } else {
        None
    }
}

pub const MONTHS: [&str; 12] = [
    "січня",
    "лютого",
    "березня",
    "квітня",
    "травня",
    "червня",
    "липня",
    "серпня",
    "вересня",
    "жовтня",
    "листопада",
    "грудня",
];

/// Picks the plural form: 1 звіт, 2 звіти, 5 звітів.
pub fn plural(n: usize, one: &'static str, few: &'static str, many: &'static str) -> &'static str {
    match (n % 10, n % 100) {
        (_, 11..=14) => many,
        (1, _) => one,
        (2..=4, _) => few,
        _ => many,
    }
}

/// `2026-12-25T02:13:44` as `25 грудня 2026, 02:13`.
pub fn date(iso: &str) -> String {
    let parse = || {
        let month = MONTHS.get(iso.get(5..7)?.parse::<usize>().ok()?.checked_sub(1)?)?;
        let day: u32 = iso.get(8..10)?.parse().ok()?;
        Some(format!("{day} {month} {}, {}", iso.get(..4)?, iso.get(11..16)?))
    };
    parse().unwrap_or_else(|| iso.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plurals() {
        let forms: Vec<_> = [1, 2, 5, 11, 12, 21, 22, 111].map(|n| plural(n, "звіт", "звіти", "звітів")).into();
        assert_eq!(forms.join(" "), "звіт звіти звітів звітів звітів звіт звіти звітів");
    }

    #[test]
    fn a_place_says_what_is_not_exact_about_it() {
        use crate::store::tests::{draft, picture};
        let dir = tempfile::tempdir().unwrap();
        let store = crate::store::Store::open(dir.path(), false).unwrap();
        let mut report = store.create(draft(), &picture(1)).unwrap();
        assert_eq!(pose_note(&report), None);
        report.pose.as_mut().unwrap().fov_exact = false;
        assert!(pose_note(&report).unwrap().contains("VR"));
        // The headset has nothing to do with a photo.
        report.source = Source::Photo;
        assert!(pose_note(&report).unwrap().contains("місце очей"));
    }

    #[test]
    fn dates() {
        assert_eq!(date("2026-12-05T02:13:44"), "5 грудня 2026, 02:13");
        assert_eq!(date("дивне"), "дивне");
    }
}
