//! The small window over the game that asks for a comment right after the key was pressed.

use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Context, Event, Frame, Id, Key, Layout, Margin, RichText, Sense, TextEdit, Ui, ViewportBuilder,
    ViewportClass, ViewportCommand, ViewportId, vec2,
};

use super::theme::*;
use super::widgets::{cover, primary};
use super::{App, incoming};
use crate::language::{say, tr};
use crate::store::NoPose;
use crate::{game, text};

const SIZE: egui::Vec2 = vec2(560.0, 190.0);
/// Lets the window be found among the windows of the system.
fn title() -> &'static str {
    tr("World Bugs: коментар до знімка", "World Bugs: comment on the screenshot")
}
/// The place comes from the log a moment after the picture.
const PLACE_COMES: Duration = Duration::from_secs(2);

pub struct Note {
    pub number: u32,
    text: String,
    game: isize,
    since: Instant,
    /// The window stands where it should and has the keyboard.
    settled: bool,
    was_focused: bool,
}

impl Note {
    pub fn new(number: u32, game: isize) -> Self {
        Self { number, text: String::new(), game, since: Instant::now(), settled: false, was_focused: false }
    }
}

enum Answer {
    Save,
    Delete,
}

pub fn show(app: &mut App, ctx: &Context) {
    let open = app.note.is_some();
    if ctx.embed_viewports() && !open {
        return;
    }
    // eframe cannot make a window while the main one is minimised. So this one is made at once and waits hidden.
    let minimised = ctx.input(|i| i.viewport().minimized == Some(true));
    if minimised && !app.note_window {
        if open {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        }
        return;
    }
    let id = ViewportId::from_hash_of("note");
    let builder = ViewportBuilder::default()
        .with_title(title())
        .with_inner_size(SIZE)
        .with_decorations(false)
        .with_resizable(false)
        .with_always_on_top()
        .with_taskbar(false)
        .with_visible(open);
    let answer = ctx.show_viewport_immediate(id, builder, |ui, class| {
        if class != ViewportClass::EmbeddedWindow {
            app.note_window = true;
            settle(app, ui.ctx());
        }
        let frame = Frame::new().fill(BG).stroke((1.0, BORDER)).inner_margin(Margin::same(14));
        frame.show(ui, |ui| content(app, ui)).inner
    });
    let Some(answer) = answer else { return };
    let number = app.note.as_ref().map(|n| n.number);
    app.close_note(true);
    ctx.send_viewport_cmd_to(id, ViewportCommand::Visible(false));
    ctx.request_repaint();
    if let (Answer::Delete, Some(number)) = (answer, number) {
        app.delete(number);
    }
}

/// Puts the new window over the lower part of the game and gives it the keyboard.
fn settle(app: &mut App, ctx: &Context) {
    let Some(note) = &mut app.note else { return };
    if note.settled {
        return;
    }
    note.settled = place_over(note.game) || note.since.elapsed() > Duration::from_secs(1);
    ctx.request_repaint();
}

fn place_over(game: isize) -> bool {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetWindowRect, HWND_TOPMOST, IsWindowVisible, SWP_NOSIZE, SetForegroundWindow, SetWindowPos,
    };
    use windows::core::{HSTRING, PCWSTR};
    unsafe {
        let Ok(window) = FindWindowW(PCWSTR::null(), &HSTRING::from(title())) else { return false };
        if !IsWindowVisible(window).as_bool() {
            return false;
        }
        let (mut own, mut over) = (RECT::default(), RECT::default());
        if GetWindowRect(window, &mut own).is_err() || GetWindowRect(HWND(game as _), &mut over).is_err() {
            return false;
        }
        let x = (over.left + over.right - (own.right - own.left)) / 2;
        let y = over.bottom - (over.bottom - over.top) / 8 - (own.bottom - own.top);
        let _ = SetWindowPos(window, Some(HWND_TOPMOST), x, y, 0, 0, SWP_NOSIZE);
        SetForegroundWindow(window).as_bool()
    }
}

fn content(app: &mut App, ui: &mut Ui) -> Option<Answer> {
    let (_, pasted) = incoming(ui.ctx());
    let number = app.note.as_ref()?.number;
    app.take_pasted(pasted, Some(number));

    let mut answer = None;
    let report = app.store.get(number);
    // Taken before the text field sees them. With Shift the key stays with the field and begins a new line.
    let mut done = report.is_none();
    ui.input_mut(|i| {
        i.events.retain(|event| {
            let is_done = match event {
                Event::Key { key: Key::Enter, pressed: true, modifiers, .. } => !modifiers.shift,
                Event::Key { key: Key::Escape, pressed: true, .. } => true,
                _ => false,
            };
            done |= is_done;
            !is_done
        });
    });
    if done {
        answer = Some(Answer::Save);
    }
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(178.0, 100.0), Sense::hover());
        let path = report.as_ref().and_then(|r| Some(app.store.folder(number).join(&r.shot.as_ref()?.file)));
        cover(ui, rect, 7, path.and_then(|path| app.images.get(&path, super::list::THUMB_SIDE)));
        let note = app.note.as_mut()?;
        ui.vertical(|ui| {
            let mut name = Id::NULL;
            ui.horizontal(|ui| {
                name = ui.label(RichText::new(say!("Помилка №{number}", "Bug #{number}")).font(semibold(16.0))).id;
                if let Some(report) = &report {
                    let (words, color) = match (&report.pose, report.no_pose) {
                        (Some(_), _) => (tr("місце записано", "location is saved").to_owned(), GREEN),
                        (None, Some(NoPose::NotInLog)) if note.since.elapsed() < PLACE_COMES => {
                            ui.ctx().request_repaint_after(Duration::from_millis(200));
                            (tr("шукаю місце…", "looking for the location…").to_owned(), FAINT)
                        }
                        (None, reason) => (text::no_pose(reason).to_owned(), ACCENT),
                    };
                    ui.add(egui::Label::new(RichText::new(words).size(13.5).color(color)).truncate());
                }
            });
            let edit = TextEdit::multiline(&mut note.text)
                .id(Id::unique("note text"))
                .hint_text(tr("Що тут не так і як має бути", "What is wrong here and how it should be"))
                .margin(vec2(9.0, 7.0))
                .desired_rows(3)
                .desired_width(f32::INFINITY);
            let edit = ui.add(edit).labelled_by(name);
            // The first request is lost if the window has no keyboard yet.
            let focused = ui.input(|i| i.focused);
            if !edit.has_focus() && (!note.was_focused || focused && !note.settled) {
                edit.request_focus();
            }
            note.was_focused |= focused && edit.has_focus();
        });
        Some(())
    });
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr("Shift+Enter починає новий рядок", "Shift+Enter starts a new line"))
                    .size(13.0)
                    .color(FAINT),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary(ui, true, tr("Зберегти (Enter)", "Save (Enter)")).clicked() {
                    answer = Some(Answer::Save);
                }
                if ui.button(tr("Видалити знімок", "Delete the screenshot")).clicked() {
                    answer = Some(Answer::Delete);
                }
            });
        });
    });
    answer
}

impl App {
    /// Keeps what was typed. With `back` the game gets the keyboard again.
    pub(super) fn close_note(&mut self, back: bool) {
        let Some(note) = self.note.take() else { return };
        let comment = note.text.trim();
        if !comment.is_empty() {
            self.change(note.number, |report| report.comment = comment.to_owned());
        }
        if back {
            game::bring_to_front(note.game);
        }
    }
}
