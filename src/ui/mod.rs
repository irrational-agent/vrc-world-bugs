//! The window.

mod detail;
mod images;
mod list;
mod note;
mod preferences;
mod theme;
mod widgets;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Area, CentralPanel, Color32, Context, Frame, Id, Key, Margin, Order, Panel, Pos2, Rect, StrokeKind,
    Ui, ViewportCommand,
};
use image::RgbaImage;

use crate::engine::{COLLECTING, Config, Engine, Event, GameState};
use crate::gamelog::{self, Found};
use crate::imaging::EXTENSIONS;
use crate::language::{say, tr};
use crate::store::{Report, Status, Store, World};
use images::Images;
use theme::*;
use widgets::icon_button;

const NOTICE_TIME: Duration = Duration::from_secs(6);
const PROBLEM_TIME: Duration = Duration::from_secs(20);
/// How long the typing rests before the comment is saved.
const SAVE_AFTER: Duration = Duration::from_millis(500);
const LIST_WIDTH: f32 = 372.0;

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    Open,
    Closed,
    All,
}

impl Filter {
    fn takes(self, status: Status) -> bool {
        match self {
            Filter::Open => status == Status::Open,
            Filter::Closed => status != Status::Open,
            Filter::All => true,
        }
    }
}

/// The comment that is being typed.
struct Comment {
    number: u32,
    text: String,
    changed: Option<Instant>,
}

struct Notice {
    text: String,
    problem: bool,
    since: Instant,
}

/// The talk with the server about a key.
#[derive(Default)]
struct Joining {
    key: String,
    asked: bool,
    refusal: Option<String>,
}

/// What a dialog on another thread has given.
enum Chosen {
    Reports(Vec<PathBuf>),
    References(u32, Vec<PathBuf>),
    Export(Vec<u32>, PathBuf),
}

pub struct App {
    engine: Engine,
    store: Arc<Store>,
    images: Images,
    /// The newest first, as of `revision`.
    reports: Vec<Report>,
    revision: u64,
    filter: Filter,
    /// Only bugs of this world are listed.
    world: Option<String>,
    checked: BTreeSet<u32>,
    selected: Option<u32>,
    /// The list has to show the selected report.
    reveal: bool,
    comment: Option<Comment>,
    /// The text field has to get the keyboard.
    write: bool,
    game: GameState,
    note: Option<note::Note>,
    /// Whether the window for notes exists.
    note_window: bool,
    missed: Vec<Found>,
    preferences: Option<preferences::Page>,
    joining: Joining,
    chosen: Receiver<Chosen>,
    choose: Sender<Chosen>,
    notices: Vec<Notice>,
    focused: bool,
}

impl App {
    pub fn new(ctx: &Context, config: Config) -> anyhow::Result<Self> {
        theme::install(ctx);
        let wake = ctx.clone();
        let engine = Engine::start(config, move || wake.request_repaint())?;
        let store = engine.store.clone();
        let (choose, chosen) = channel();
        let mut app = Self {
            images: Images::new(ctx),
            reports: Vec::new(),
            revision: 0,
            filter: Filter::Open,
            world: None,
            checked: BTreeSet::new(),
            selected: None,
            reveal: false,
            comment: None,
            write: false,
            game: GameState::default(),
            note: None,
            note_window: false,
            missed: Vec::new(),
            preferences: None,
            joining: Joining::default(),
            chosen,
            choose,
            notices: Vec::new(),
            focused: true,
            engine,
            store,
        };
        app.refresh();
        let first = app.shown().next().map(|r| r.number);
        app.selected = first;
        Ok(app)
    }

    /// Runs even while the window is minimised.
    pub fn logic(&mut self, ctx: &Context) {
        self.receive(ctx);
        if self.note.is_some() {
            // The note is a window of its own, but it is drawn together with this one.
            ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.images.begin_frame(&ctx);
        self.receive(&ctx);
        self.follow_focus(&ctx);
        self.refresh();

        let side = Frame::new().fill(SIDE).inner_margin(Margin { left: 14, right: 14, top: 16, bottom: 14 });
        let list = Panel::left("list").exact_size(LIST_WIDTH).resizable(false).show_separator_line(false).frame(side);
        let list = list.show(ui, |ui| list::show(self, ui)).response.rect;
        let page = Frame::new().fill(BG).inner_margin(Margin { left: 22, right: 10, top: 16, bottom: 0 });
        CentralPanel::default().frame(page).show(ui, |ui| {
            self.missed_banner(ui);
            detail::show(self, ui);
        });

        if self.preferences.is_none() {
            self.take_pictures(&ctx, list);
        }
        preferences::show(self, &ctx);
        note::show(self, &ctx);
        self.save_comment(false);
        self.show_notices(&ctx);
    }

    fn receive(&mut self, ctx: &Context) {
        while let Ok(event) = self.engine.events.try_recv() {
            match event {
                Event::Game(game) => self.game = game,
                Event::Captured { number, window } => {
                    self.select(number);
                    if self.engine.settings().ask_comment {
                        self.ask_comment(number, window);
                    } else {
                        self.notify(say!("Знімок №{number} збережено", "Screenshot #{number} is saved"), false);
                    }
                }
                Event::Photo { number } => {
                    self.select(number);
                    self.notify(say!("Фото з гри додано: №{number}", "Photo from the game is added: #{number}"), false);
                }
                Event::Added { numbers } => {
                    if let Some(&last) = numbers.last() {
                        self.select(last);
                    }
                }
                Event::Missed(missed) => self.missed = missed,
                Event::Joined => {
                    self.joining = Joining::default();
                    self.notify(
                        tr("Тепер звіти надсилаються автору світу", "Reports now go to the author of the world").into(),
                        false,
                    );
                }
                Event::NotJoined(reason) => {
                    self.joining.asked = false;
                    self.joining.refusal = Some(reason);
                }
                Event::Done(text) => self.notify(text, false),
                Event::Problem(text) => self.notify(text, true),
            }
        }
        while let Ok(chosen) = self.chosen.try_recv() {
            match chosen {
                Chosen::Reports(paths) => self.engine.add_reports(paths),
                Chosen::References(number, paths) => self.engine.add_references(number, paths),
                Chosen::Export(numbers, path) => self.engine.export(numbers, path),
            }
        }
        if !self.notices.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    /// Opens the small window over the game. `game` is the window that gets the keyboard back.
    pub fn ask_comment(&mut self, number: u32, game: isize) {
        self.close_note(false);
        self.note = Some(note::Note::new(number, game));
    }

    /// An agent may have changed the folder while this window was in the background.
    fn follow_focus(&mut self, ctx: &Context) {
        let focused = ctx.input(|i| i.focused);
        if focused && !self.focused {
            self.store.reload();
        } else if self.focused && !focused {
            self.save_comment(true);
        }
        self.focused = focused;
    }

    fn refresh(&mut self) {
        let revision = self.store.revision();
        if self.revision == revision {
            return;
        }
        self.revision = revision;
        self.reports = self.store.all();
        self.checked.retain(|number| self.reports.iter().any(|r| r.number == *number));
        if self.world.as_ref().is_some_and(|id| !self.reports.iter().any(|r| in_world(r, id))) {
            self.world = None;
        }
        if self.selected.is_some_and(|number| self.report(number).is_none()) {
            let first = self.shown().next().map(|r| r.number);
            self.selected = first;
        }
    }

    fn report(&self, number: u32) -> Option<&Report> {
        self.reports.iter().find(|r| r.number == number)
    }

    fn of_world(&self) -> impl Iterator<Item = &Report> {
        self.reports.iter().filter(|r| self.world.as_ref().is_none_or(|id| in_world(r, id)))
    }

    fn shown(&self) -> impl Iterator<Item = &Report> {
        self.of_world().filter(|r| self.filter.takes(r.status))
    }

    fn select(&mut self, number: u32) {
        self.save_comment(true);
        self.refresh();
        self.selected = Some(number);
        self.reveal = true;
        if !self.shown().any(|r| r.number == number) {
            self.filter = Filter::Open;
            self.world = None;
        }
    }

    /// Worlds about which something can be written. The first one fits best.
    fn worlds(&self) -> Vec<World> {
        let collecting = COLLECTING.iter().map(|(id, name)| (id.to_string(), name.to_string()));
        let collecting = collecting.chain(self.engine.courier.worlds().into_iter().map(|w| (w.id, w.name)));
        let mut worlds: Vec<World> = Vec::new();
        for (id, name) in collecting {
            if !worlds.iter().any(|w| w.id == id) {
                worlds.push(World { id, name, version: None });
            }
        }
        if let Some(here) = &self.game.world {
            worlds.retain(|w| w.id != here.id);
            worlds.insert(0, here.clone());
        }
        worlds
    }

    fn write_suggestion(&mut self) {
        self.save_comment(true);
        self.refresh();
        self.write = true;
        // An empty one that was left behind is good enough.
        let empty = |r: &&Report| r.is_text() && r.comment.trim().is_empty() && r.references.is_empty();
        if let Some(number) = self.reports.iter().find(empty).map(|r| r.number) {
            return self.select(number);
        }
        let Some(world) = self.worlds().into_iter().next() else { return };
        match self.store.create_text(gamelog::now(), world) {
            Ok(report) => self.select(report.number),
            Err(e) => self.notify(format!("{e:#}"), true),
        }
    }

    fn change(&mut self, number: u32, change: impl FnOnce(&mut Report)) {
        if let Err(e) = self.store.update(number, change) {
            self.notify(format!("{e:#}"), true);
        }
        self.refresh();
    }

    fn delete(&mut self, number: u32) {
        if self.comment.as_ref().is_some_and(|c| c.number == number) {
            self.comment = None;
        }
        // The next one down the list takes its place.
        let numbers: Vec<u32> = self.shown().map(|r| r.number).collect();
        let at = numbers.iter().position(|&n| n == number);
        let next = at.and_then(|i| numbers.get(i + 1).or(i.checked_sub(1).and_then(|i| numbers.get(i))));
        match self.engine.delete(number) {
            Ok(()) => {
                self.images.forget(&self.store.folder(number));
                if self.selected == Some(number) {
                    self.selected = next.copied();
                }
                self.notify(say!("Звіт №{number} у кошику", "Report #{number} is in the Recycle Bin"), false);
            }
            Err(e) => self.notify(say!("Не вдалося видалити звіт: {e:#}", "Could not delete the report: {e:#}"), true),
        }
        self.refresh();
    }

    /// Saves the comment when the typing has rested, or right away with `now`.
    fn save_comment(&mut self, now: bool) {
        let Some(comment) = &mut self.comment else { return };
        let Some(changed) = comment.changed else { return };
        if now || changed.elapsed() >= SAVE_AFTER {
            comment.changed = None;
            let (number, text) = (comment.number, comment.text.clone());
            self.change(number, |report| report.comment = text);
        }
    }

    fn notify(&mut self, text: String, problem: bool) {
        self.notices.retain(|n| n.text != text);
        self.notices.push(Notice { text, problem, since: Instant::now() });
    }

    // ---- Pictures from outside ----

    fn take_pictures(&mut self, ctx: &Context, list: Rect) {
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let (dropped, pasted) = incoming(ctx);
        if hovering {
            // Windows sends no pointer moves during the drag, so nothing else would repaint the hint.
            ctx.request_repaint_after(Duration::from_millis(40));
        }
        let target = self.selected.filter(|_| !pointer(ctx).is_some_and(|p| list.contains(p)));
        if hovering {
            self.drop_hint(ctx, list, target);
        }
        if !dropped.is_empty() {
            match target {
                Some(number) => self.engine.add_references(number, dropped),
                None => self.engine.add_reports(dropped),
            }
        }
        self.take_pasted(pasted, self.selected);
    }

    fn take_pasted(&self, pasted: Vec<Pasted>, target: Option<u32>) {
        for picture in pasted {
            match (picture, target) {
                (Pasted::Files(paths), Some(number)) => self.engine.add_references(number, paths),
                (Pasted::Files(paths), None) => self.engine.add_reports(paths),
                (Pasted::Pixels(image), Some(number)) => self.engine.add_reference_from_pixels(number, image),
                (Pasted::Pixels(image), None) => self.engine.add_report_from_pixels(image),
            }
        }
    }

    fn drop_hint(&self, ctx: &Context, list: Rect, target: Option<u32>) {
        let screen = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, Id::unique("drop hint")));
        let zone = |rect: Rect, text: &str, hot: bool| {
            painter.rect_filled(rect, 0.0, alpha(SIDE, 0.9));
            let stroke = (2.0, if hot { ACCENT } else { BORDER });
            painter.rect_stroke(rect.shrink(14.0), 12.0, stroke, StrokeKind::Inside);
            let ink = if hot { TEXT } else { FAINT };
            painter.text(rect.center(), Align2::CENTER_CENTER, text, semibold(20.0), ink);
        };
        match self.selected {
            Some(number) => {
                zone(list, tr("Новий звіт", "New report"), target.is_none());
                let rest = Rect::from_min_max(list.right_top(), screen.max);
                zone(rest, &say!("Референс до №{number}", "Reference for #{number}"), target.is_some());
            }
            None => zone(screen, tr("Новий звіт", "New report"), true),
        }
    }

    fn choose_reports(&self, ctx: &Context) {
        self.dialog(ctx, || pick_pictures(tr("Знімки з помилками", "Pictures of bugs")).map(Chosen::Reports));
    }

    fn choose_references(&self, ctx: &Context, number: u32) {
        self.dialog(ctx, move || {
            pick_pictures(tr("Референси", "References")).map(|paths| Chosen::References(number, paths))
        });
    }

    fn choose_export(&mut self, ctx: &Context, numbers: Vec<u32>) {
        self.save_comment(true);
        self.dialog(ctx, move || {
            let name = format!("world-bugs_{}.zip", chrono::Local::now().format("%Y-%m-%d"));
            let dialog = rfd::FileDialog::new()
                .set_title(tr("Вивантажити звіти", "Export reports"))
                .add_filter(tr("Архів ZIP", "ZIP archive"), &["zip"]);
            Some(Chosen::Export(numbers, dialog.set_file_name(name).save_file()?))
        });
    }

    fn dialog(&self, ctx: &Context, ask: impl FnOnce() -> Option<Chosen> + Send + 'static) {
        let (choose, ctx) = (self.choose.clone(), ctx.clone());
        std::thread::spawn(move || {
            if let Some(chosen) = ask() {
                let _ = choose.send(chosen);
                ctx.request_repaint();
            }
        });
    }

    // ---- Messages ----

    fn missed_banner(&mut self, ui: &mut Ui) {
        if self.missed.is_empty() {
            return;
        }
        let n = self.missed.len();
        let mut answer = None;
        let frame = Frame::new().fill(CARD).stroke((1.0, alpha(ACCENT, 0.5))).corner_radius(10.0);
        frame
            .inner_margin(Margin::symmetric(14, 8))
            .outer_margin(Margin { right: 12, bottom: 6, ..Margin::ZERO })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr("Не треба", "No, thanks")).clicked() {
                            answer = Some(false);
                        }
                        if widgets::primary(ui, true, tr("Додати", "Add")).clicked() {
                            answer = Some(true);
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let text = match n {
                                1 => say!(
                                    "Поки програму було закрито, ви зробили 1 фото. Додати його до звітів?",
                                    "You took 1 photo while the program was closed. Add it to the reports?"
                                ),
                                n => say!(
                                    "Поки програму було закрито, ви зробили {n} фото. Додати їх до звітів?",
                                    "You took {n} photos while the program was closed. Add them to the reports?"
                                ),
                            };
                            ui.add(egui::Label::new(text).truncate());
                        });
                    });
                });
            });
        if let Some(take) = answer {
            self.engine.answer_missed(std::mem::take(&mut self.missed), take);
        }
    }

    fn show_notices(&mut self, ctx: &Context) {
        self.notices.retain(|n| n.since.elapsed() < if n.problem { PROBLEM_TIME } else { NOTICE_TIME });
        if self.notices.is_empty() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(500));
        let mut closed = None;
        let screen = ctx.content_rect();
        let bottom = egui::pos2((screen.left() + LIST_WIDTH + screen.right()) / 2.0, screen.bottom() - 16.0);
        Area::new(Id::unique("notices")).order(Order::Tooltip).pivot(Align2::CENTER_BOTTOM).fixed_pos(bottom).show(
            ctx,
            |ui| {
                for (i, notice) in self.notices.iter().enumerate() {
                    let color = if notice.problem { RED } else { GREEN };
                    let frame = Frame::new()
                        .fill(CARD_HI)
                        .stroke((1.0, alpha(color, 0.6)))
                        .corner_radius(9.0)
                        .inner_margin(Margin::symmetric(14, 8));
                    frame.show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.set_max_width(560.0);
                            ui.label(&notice.text);
                            if notice.problem && icon_button(ui, icon::CLOSE, tr("Сховати", "Hide")).clicked() {
                                closed = Some(i);
                            }
                        });
                    });
                }
            },
        );
        if let Some(i) = closed {
            self.notices.remove(i);
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        App::logic(self, ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.close_note(false);
        self.save_comment(true);
    }
}

fn in_world(report: &Report, id: &str) -> bool {
    report.world.as_ref().is_some_and(|w| w.id == id)
}

enum Pasted {
    Files(Vec<PathBuf>),
    Pixels(RgbaImage),
}

/// Files dropped on the window, and pictures or files pasted with Ctrl+V.
fn incoming(ctx: &Context) -> (Vec<PathBuf>, Vec<Pasted>) {
    ctx.input(|i| {
        let mut pasted = Vec::new();
        for event in &i.events {
            match event {
                egui::Event::PasteImage(image) => {
                    let [w, h] = image.size;
                    let bytes = image.pixels.iter().flat_map(Color32::to_srgba_unmultiplied).collect();
                    pasted.extend(RgbaImage::from_raw(w as u32, h as u32, bytes).map(Pasted::Pixels));
                }
                // Files copied in Explorer are neither text nor an image, so egui reports no paste for them. The
                // release of the key still arrives.
                egui::Event::Key { key: Key::V, pressed: false, modifiers, .. } if modifiers.command => {
                    let files = arboard::Clipboard::new().and_then(|mut c| c.get().file_list()).unwrap_or_default();
                    if !files.is_empty() {
                        pasted.push(Pasted::Files(files));
                    }
                }
                _ => {}
            }
        }
        (i.raw.dropped_files.iter().map(|f| f.path().to_owned()).collect(), pasted)
    })
}

/// Where the pointer is. Windows keeps it from the window while files are dragged, so it is asked for directly.
fn pointer(ctx: &Context) -> Option<Pos2> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let inner = ctx.input(|i| i.viewport().inner_rect);
    let Some(inner) = inner else { return ctx.pointer_latest_pos() };
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }.ok()?;
    let scale = ctx.pixels_per_point();
    Some(egui::pos2(point.x as f32 / scale, point.y as f32 / scale) - inner.min.to_vec2())
}

fn pick_pictures(title: &str) -> Option<Vec<PathBuf>> {
    rfd::FileDialog::new().set_title(title).add_filter(tr("Зображення", "Pictures"), &EXTENSIONS).pick_files()
}

/// Opens a picture in its usual program, or a folder in Explorer.
fn open(path: &Path) {
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}
