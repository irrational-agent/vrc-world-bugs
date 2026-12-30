//! Wording shared by the window and the export.

use crate::language::{Language, say, tr};
use crate::pose::Lens;
use crate::store::{NoPose, Report, Source};

pub fn no_pose(reason: Option<NoPose>) -> &'static str {
    match reason {
        Some(NoPose::WorldSilent) => tr("світ не передає позицію", "the world does not share your location"),
        Some(NoPose::NewerFormat) => tr(
            "світ передає позицію в новішому форматі, оновіть програму",
            "the world shares the location in a newer format, update the program",
        ),
        Some(NoPose::NothingThen) => {
            tr("світ не передав позицію в той момент", "the world did not share the location at that moment")
        }
        Some(NoPose::NotInLog) | None => {
            tr("у журналі гри немає цього моменту", "this moment is not in the game's log")
        }
    }
}

/// Splits a line into plain words and addresses of pages, which are marked with `true`.
pub fn links(line: &str) -> Vec<(&str, bool)> {
    let mut parts = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find("https://") {
        let (before, address) = rest.split_at(start);
        let end = address.find(|c: char| c.is_whitespace() || "<>\"«»".contains(c)).unwrap_or(address.len());
        let address = address[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
        parts.extend([(before, false), (address, true)]);
        rest = &rest[start + address.len()..];
    }
    parts.push((rest, false));
    parts.retain(|(part, _)| !part.is_empty());
    parts
}

/// What to keep in mind about a pose that may differ from the picture.
pub fn pose_note(report: &Report) -> Option<&'static str> {
    let pose = report.pose.as_ref()?;
    if pose.lens == Lens::Screen && report.source == Source::Photo {
        Some(tr(
            "Світ не передав місце камери гри, тому це місце очей. Кадр може відрізнятися.",
            "The world did not share where the game's camera was, so this is where the eyes were. The picture may differ.",
        ))
    } else if !pose.fov_exact {
        Some(tr(
            "Знято у VR, тому кут огляду може не збігатися з кадром.",
            "Taken in VR, so the field of view may not match the picture.",
        ))
    } else {
        None
    }
}

const MONTHS: [(&str, &str); 12] = [
    ("січня", "January"),
    ("лютого", "February"),
    ("березня", "March"),
    ("квітня", "April"),
    ("травня", "May"),
    ("червня", "June"),
    ("липня", "July"),
    ("серпня", "August"),
    ("вересня", "September"),
    ("жовтня", "October"),
    ("листопада", "November"),
    ("грудня", "December"),
];

pub fn number(n: u32) -> String {
    say!("№{n}", "#{n}")
}

/// `5 звітів` or `5 reports`.
pub fn reports(n: usize) -> String {
    let word = match Language::current() {
        Language::Ukrainian => plural(n, "звіт", "звіти", "звітів"),
        Language::English if n == 1 => "report",
        Language::English => "reports",
    };
    format!("{n} {word}")
}

/// Picks the Ukrainian plural form: 1 звіт, 2 звіти, 5 звітів.
fn plural(n: usize, one: &'static str, few: &'static str, many: &'static str) -> &'static str {
    match (n % 10, n % 100) {
        (_, 11..=14) => many,
        (1, _) => one,
        (2..=4, _) => few,
        _ => many,
    }
}

/// `2026-12-25T02:13:44` as `25 грудня 2026, 02:13` or `25 December 2026, 02:13`.
pub fn date(iso: &str) -> String {
    let parse = || {
        let (day, month) = day_and_month(iso)?;
        Some(format!("{day} {month} {}, {}", iso.get(..4)?, iso.get(11..16)?))
    };
    parse().unwrap_or_else(|| iso.to_owned())
}

/// The same moment as `25 гру, 02:13` or `25 Dec, 02:13`.
pub fn short_date(iso: &str) -> String {
    let parse = || {
        let (day, month) = day_and_month(iso)?;
        Some(format!("{day} {}, {}", month.chars().take(3).collect::<String>(), iso.get(11..16)?))
    };
    parse().unwrap_or_default()
}

fn day_and_month(iso: &str) -> Option<(u32, &'static str)> {
    let (ukrainian, english) = MONTHS.get(iso.get(5..7)?.parse::<usize>().ok()?.checked_sub(1)?)?;
    Some((iso.get(8..10)?.parse().ok()?, tr(ukrainian, english)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_found_in_a_line() {
        assert_eq!(links("Готово."), [("Готово.", false)]);
        assert_eq!(links(""), []);
        let line = "Див. https://example.com/a?b=1, а також «https://example.com/2».";
        let expected = [
            ("Див. ", false),
            ("https://example.com/a?b=1", true),
            (", а також «", false),
            ("https://example.com/2", true),
            ("».", false),
        ];
        assert_eq!(links(line), expected);
    }

    #[test]
    fn plurals() {
        let forms: Vec<_> = [1, 2, 5, 11, 12, 21, 22, 111].map(|n| plural(n, "звіт", "звіти", "звітів")).into();
        assert_eq!(forms.join(" "), "звіт звіти звітів звітів звітів звіт звіти звітів");
    }

    #[test]
    fn a_place_says_what_is_not_exact_about_it() {
        use crate::store::tests::{draft, picture};
        Language::Ukrainian.apply();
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
        Language::Ukrainian.apply();
        assert_eq!(date("2026-12-05T02:13:44"), "5 грудня 2026, 02:13");
        assert_eq!(short_date("2026-12-05T02:13:44"), "5 гру, 02:13");
        assert_eq!(date("дивне"), "дивне");
    }
}
