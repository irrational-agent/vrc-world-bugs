//! The lines that the world script writes into VRChat's log, and the place they give for a moment in time.
//! The format is described in `docs/log-format.md`.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

pub const TAG: &str = "[WorldBugs] ";
/// The newest version of the format this program reads.
const FORMAT: u32 = 1;
/// Samples kept for one room. At four a second this is about ten minutes of movement.
const KEEP: usize = 2400;
/// Farther apart than this, two samples mean a teleport, not a walk.
const JUMP: f64 = 6.0;

/// A camera in the world's own coordinates, as Unity has them: metres and degrees. Yaw 0 looks along +Z and 90 along
/// +X; a positive pitch looks down.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
    /// Vertical.
    pub fov: f64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// VRChat's handheld camera while it is open.
#[derive(Debug, Clone, PartialEq)]
pub struct Photo {
    pub view: View,
    pub mode: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    /// Unix time in milliseconds.
    pub at: i64,
    pub screen: View,
    pub feet: Point,
    pub photo: Option<Photo>,
}

/// What the script says about itself when it starts.
#[derive(Debug, Clone, PartialEq)]
pub struct Hello {
    pub interval: i64,
    pub heartbeat: i64,
    pub vr: bool,
    pub world_version: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Hello(Hello),
    Sample(Sample),
    /// Written in a format that this program does not know yet.
    Newer,
}

/// Reads a log message. Other people's messages and damaged lines give `None`.
pub fn parse(message: &str) -> Option<Line> {
    let (version, rest) = message.trim_end().strip_prefix(TAG)?.split_once(' ')?;
    if version.parse::<u32>().ok()? > FORMAT {
        return Some(Line::Newer);
    }
    let (kind, rest) = rest.split_once(' ')?;
    match kind {
        "hello" => {
            // The version is free text, so it is the last field and goes on to the end of the line.
            let (rest, world_version) = rest.split_once("w=")?;
            let field = |name| field(rest, name);
            Some(Line::Hello(Hello {
                interval: whole(field("i")?)?.max(1),
                heartbeat: whole(field("h")?)?.max(1),
                vr: field("vr") == Some("1"),
                world_version: world_version.trim().to_owned(),
            }))
        }
        "pose" => {
            let field = |name: &str| field(rest, name);
            let [x, y, z] = lengths(field("b")?)?;
            let photo = field("cm").and_then(|mode| Some(Photo { view: view(rest, "c")?, mode: mode.to_owned() }));
            Some(Line::Sample(Sample {
                at: whole(field("t")?)?,
                screen: view(rest, "")?,
                feet: Point { x, y, z },
                photo,
            }))
        }
        _ => None,
    }
}

fn field<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.split(' ').find_map(|part| part.strip_prefix(name)?.strip_prefix('='))
}

fn view(text: &str, prefix: &str) -> Option<View> {
    let field = |name: &str| field(text, &format!("{prefix}{name}"));
    let [x, y, z] = lengths(field("p")?)?;
    let [pitch, yaw, roll] = three(field("r")?)?.map(|v| v as f64 / 100.0);
    let (width, height) = field("s")?.split_once('x')?;
    Some(View {
        x,
        y,
        z,
        yaw: round(yaw.rem_euclid(360.0), 100.0),
        pitch: signed(pitch),
        roll: signed(roll),
        fov: whole(field("f")?)? as f64 / 100.0,
        width: width.parse().ok()?,
        height: height.parse().ok()?,
    })
}

fn lengths(text: &str) -> Option<[f64; 3]> {
    Some(three(text)?.map(|v| v as f64 / 1000.0))
}

fn three(text: &str) -> Option<[i64; 3]> {
    let mut parts = text.split(',').map(whole);
    let three = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(three)
}

/// Some languages write negative numbers with U+2212 instead of a hyphen.
fn whole(text: &str) -> Option<i64> {
    match text.strip_prefix('\u{2212}') {
        Some(rest) => rest.parse::<i64>().ok().map(|v| -v),
        None => text.parse().ok(),
    }
}

/// An angle from -180 to 180.
fn signed(angle: f64) -> f64 {
    let angle = angle.rem_euclid(360.0);
    round(if angle > 180.0 { angle - 360.0 } else { angle }, 100.0)
}

fn round(value: f64, steps: f64) -> f64 {
    // Adding zero turns -0.0 into 0.0.
    (value * steps).round() / steps + 0.0
}

/// What the script has written since the visitor entered the room.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Track {
    pub hello: Option<Hello>,
    pub newer: bool,
    samples: VecDeque<Sample>,
}

impl Track {
    pub fn add(&mut self, line: Line) {
        match line {
            Line::Hello(hello) => self.hello = Some(hello),
            Line::Newer => self.newer = true,
            Line::Sample(sample) => {
                // A clock that was set back would break the order.
                while self.samples.back().is_some_and(|last| last.at > sample.at) {
                    self.samples.pop_back();
                }
                self.samples.push_back(sample);
                if self.samples.len() > KEEP {
                    self.samples.pop_front();
                }
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// When the last line was written.
    pub fn last(&self) -> Option<&Sample> {
        self.samples.back()
    }

    fn interval(&self) -> i64 {
        self.hello.as_ref().map_or(250, |h| h.interval)
    }

    fn silence(&self) -> i64 {
        // The script counts in frames of the game, so it may be late by a few.
        self.hello.as_ref().map_or(10_000, |h| h.heartbeat) + self.interval() + 2000
    }

    /// Whether lines that are still to come cannot change the answer for this moment.
    pub fn settled(&self, at: i64) -> bool {
        self.samples.back().is_some_and(|last| last.at >= at)
    }

    /// Where the visitor was at the moment. Nothing if the script was silent then.
    pub fn at(&self, at: i64) -> Option<Sample> {
        let next = self.samples.partition_point(|s| s.at <= at);
        let before = next.checked_sub(1).map(|i| &self.samples[i]);
        let after = self.samples.get(next);
        let interval = self.interval();
        match (before, after) {
            (None, None) => None,
            (None, Some(after)) => (after.at - at <= 2 * interval).then(|| after.clone()),
            // The script writes again only when the view changes, so the last line still holds.
            (Some(before), None) => (at - before.at <= self.silence()).then(|| before.clone()),
            (Some(before), Some(after)) => {
                if after.at - before.at > self.silence() {
                    let near = |s: &Sample| (s.at - at).abs() <= 2 * interval;
                    return [before, after].into_iter().find(|s| near(s)).cloned();
                }
                // After a long gap the visitor stood still until the look before `after`.
                let start = if after.at - before.at > interval * 3 / 2 { after.at - interval } else { before.at };
                if at <= start {
                    return Some(before.clone());
                }
                Some(between(before, after, (at - start) as f64 / (after.at - start) as f64, at))
            }
        }
    }
}

fn between(a: &Sample, b: &Sample, part: f64, at: i64) -> Sample {
    let nearest = if part < 0.5 { a } else { b };
    let far = |a: &View, b: &View| (a.x - b.x).hypot(a.y - b.y).hypot(a.z - b.z) > JUMP;
    let mix = |a: f64, b: f64| round(a + (b - a) * part, 1000.0);
    let turn = |a: f64, b: f64| a + ((b - a + 180.0).rem_euclid(360.0) - 180.0) * part;
    let view = |a: &View, b: &View, nearest: &View| {
        if far(a, b) {
            return nearest.clone();
        }
        View {
            x: mix(a.x, b.x),
            y: mix(a.y, b.y),
            z: mix(a.z, b.z),
            yaw: round(turn(a.yaw, b.yaw).rem_euclid(360.0), 100.0),
            pitch: signed(turn(a.pitch, b.pitch)),
            roll: signed(turn(a.roll, b.roll)),
            fov: round(a.fov + (b.fov - a.fov) * part, 100.0),
            ..nearest.clone()
        }
    };
    let feet = if far(&a.screen, &b.screen) {
        nearest.feet
    } else {
        Point { x: mix(a.feet.x, b.feet.x), y: mix(a.feet.y, b.feet.y), z: mix(a.feet.z, b.feet.z) }
    };
    let photo = match (&a.photo, &b.photo) {
        (Some(p), Some(q)) if p.mode == q.mode => {
            let nearest = if part < 0.5 { &p.view } else { &q.view };
            Some(Photo { view: view(&p.view, &q.view, nearest), mode: p.mode.clone() })
        }
        // The camera was opened or closed between the two looks. A photo proves that it was open.
        (a, b) => nearest.photo.clone().or_else(|| a.clone()).or_else(|| b.clone()),
    };
    Sample { at, screen: view(&a.screen, &b.screen, &nearest.screen), feet, photo }
}

/// Which camera took the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lens {
    /// The visitor's own eyes, which is what the game window shows.
    Screen,
    /// VRChat's handheld camera or drone.
    Photo,
}

/// The place of a report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub lens: Lens,
    /// The camera that took the picture.
    pub camera: View,
    /// The point under the visitor's feet.
    pub player: Point,
    pub vr: bool,
    /// False when the picture comes from the window that mirrors a headset: it shows a cut of one eye's view, so
    /// `camera.fov` does not match it.
    pub fov_exact: bool,
}

impl Pose {
    pub fn new(sample: Sample, wanted: Lens, vr: bool) -> Self {
        let flying = sample.photo.as_ref().is_some_and(|p| p.mode == "DroneFPV");
        match sample.photo {
            // While the drone is flown first-person, the window shows what the drone sees.
            Some(photo) if wanted == Lens::Photo || flying => {
                Self { lens: Lens::Photo, camera: photo.view, player: sample.feet, vr, fov_exact: true }
            }
            _ => Self {
                lens: Lens::Screen,
                camera: sample.screen,
                player: sample.feet,
                vr,
                fov_exact: !vr && wanted == Lens::Screen,
            },
        }
    }

    /// `x y z yaw pitch fov`, the numbers an editor script needs to open the place.
    pub fn numbers(&self) -> String {
        let v = &self.camera;
        format!("{:.3} {:.3} {:.3} {:.2} {:.2} {:.2}", v.x, v.y, v.z, v.yaw, v.pitch, v.fov)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELLO: &str = "[WorldBugs] 1 hello i=250 h=10000 vr=0 w=2026-12-30 evening";
    const POSE: &str =
        "[WorldBugs] 1 pose t=1798637330123 p=12345,1702,-88120 r=35000,24560,0 f=6000 s=2560x1440 b=12300,50,-88100";

    fn sample(line: &str) -> Sample {
        match parse(line) {
            Some(Line::Sample(sample)) => sample,
            other => panic!("{other:?}"),
        }
    }

    fn at(at: i64, x: i64, yaw: i64) -> Line {
        parse(&format!("[WorldBugs] 1 pose t={at} p={x},0,0 r=0,{yaw},0 f=6000 s=16x9 b={x},0,0")).unwrap()
    }

    fn track(lines: impl IntoIterator<Item = Line>) -> Track {
        let mut track = Track::default();
        track.add(parse(HELLO).unwrap());
        lines.into_iter().for_each(|line| track.add(line));
        track
    }

    #[test]
    fn reads_the_lines_of_the_script() {
        let hello = Hello { interval: 250, heartbeat: 10000, vr: false, world_version: "2026-12-30 evening".into() };
        assert_eq!(parse(HELLO), Some(Line::Hello(hello)));

        let sample = sample(&format!("{POSE}\r"));
        assert_eq!(sample.at, 1798637330123);
        let v = &sample.screen;
        assert_eq!((v.x, v.y, v.z), (12.345, 1.702, -88.12));
        assert_eq!((v.yaw, v.pitch, v.roll, v.fov), (245.6, -10.0, 0.0, 60.0));
        assert_eq!((v.width, v.height), (2560, 1440));
        assert_eq!(sample.feet, Point { x: 12.3, y: 0.05, z: -88.1 });
        assert_eq!(sample.photo, None);
    }

    #[test]
    fn reads_the_open_camera() {
        let line = format!("{POSE} cp=1000,2000,3000 cr=1000,9000,500 cf=4550 cs=1920x1080 cm=PhotoOrVideo");
        let photo = sample(&line).photo.unwrap();
        assert_eq!(photo.mode, "PhotoOrVideo");
        assert_eq!((photo.view.x, photo.view.yaw, photo.view.roll, photo.view.fov), (1.0, 90.0, 5.0, 45.5));
    }

    #[test]
    fn accepts_the_minus_sign_of_other_languages() {
        assert_eq!(sample(&POSE.replace('-', "\u{2212}")).screen.z, -88.12);
    }

    #[test]
    fn leaves_everything_else_alone() {
        for line in [
            "[Behaviour] OnPlayerJoined [WorldBugs] 1 pose (usr_1)",
            "[WorldBugs] 1 pose t=1 p=1,2 r=0,0,0 f=6000 s=16x9 b=0,0,0",
            "[WorldBugs] 1 pose t=1 p=1,2,3",
            "[WorldBugs] 1 other x=1",
            "[WorldBugs] ",
            "",
        ] {
            assert_eq!(parse(line), None, "{line}");
        }
        assert_eq!(parse("[WorldBugs] 2 pose something=new"), Some(Line::Newer));
    }

    #[test]
    fn a_walk_is_followed_between_the_looks() {
        let track = track([at(1000, 0, 35000), at(1250, 1000, 1000)]);
        let middle = track.at(1125).unwrap();
        assert_eq!(middle.screen.x, 0.5);
        // The short way round: from 350 to 10 through 0.
        assert_eq!(middle.screen.yaw, 0.0);
        assert_eq!(middle.at, 1125);
    }

    #[test]
    fn standing_still_holds_until_the_next_step() {
        let track = track([at(1000, 0, 0), at(6000, 1000, 0)]);
        assert_eq!(track.at(5700).unwrap().screen.x, 0.0);
        assert_eq!(track.at(5875).unwrap().screen.x, 0.5);
        assert_eq!(track.at(9000).unwrap().screen.x, 1.0);
        assert!(track.settled(6000) && !track.settled(6001));
    }

    #[test]
    fn a_teleport_is_not_a_walk() {
        let track = track([at(1000, 0, 0), at(1250, 90_000, 0)]);
        assert_eq!(track.at(1100).unwrap().screen.x, 0.0);
        assert_eq!(track.at(1200).unwrap().screen.x, 90.0);
    }

    #[test]
    fn a_silent_script_gives_no_place() {
        let track = track([at(100_000, 0, 0), at(200_000, 1000, 0)]);
        assert_eq!(track.at(90_000), None);
        assert_eq!(track.at(150_000), None);
        assert_eq!(track.at(230_000), None);
        assert_eq!(track.at(99_800).unwrap().screen.x, 0.0);
        assert_eq!(track.at(199_900).unwrap().screen.x, 1.0);
        assert_eq!(Track::default().at(5), None);
    }

    #[test]
    fn the_picture_decides_which_camera_counts() {
        let line = format!("{POSE} cp=1000,2000,3000 cr=0,9000,0 cf=4500 cs=1920x1080 cm=PhotoOrVideo");
        let pose = Pose::new(sample(&line), Lens::Photo, true);
        assert_eq!((pose.lens, pose.camera.x, pose.fov_exact), (Lens::Photo, 1.0, true));
        assert_eq!(pose.numbers(), "1.000 2.000 3.000 90.00 0.00 45.00");

        let pose = Pose::new(sample(&line), Lens::Screen, true);
        assert_eq!((pose.lens, pose.camera.x, pose.fov_exact), (Lens::Screen, 12.345, false));

        let pose = Pose::new(sample(&line.replace("PhotoOrVideo", "DroneFPV")), Lens::Screen, false);
        assert_eq!(pose.lens, Lens::Photo);
    }
}
