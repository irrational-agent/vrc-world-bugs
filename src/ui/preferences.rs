//! What can be chosen: the key, the comment over the game, the photos.

use eframe::egui::{self, Align2, Context, Event, Frame, Key, Margin, RichText, Window};

use super::theme::*;
use super::widgets::secondary;
use super::{App, open};
use crate::hotkey::Hotkey;
use crate::settings::Photos;

#[derive(Default)]
pub struct Page {
    /// Waits for the new key.
    listening: bool,
    refused: bool,
}

pub fn show(app: &mut App, ctx: &Context) {
    let Some(mut page) = app.preferences.take() else { return };
    let mut stays = true;
    let window = Window::new(RichText::new("Налаштування").font(semibold(17.0)))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(480.0)
        .frame(Frame::window(&ctx.global_style()).inner_margin(Margin::symmetric(18, 12)))
        .open(&mut stays);
    window.show(ctx, |ui| {
        let settings = app.engine.settings();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Клавіша, яка робить знімок у грі");
            let text =
                if page.listening { "Натисніть клавішу…".to_owned() } else { settings.hotkey.name() };
            if secondary(ui, &text).clicked() {
                page.listening = !page.listening;
                page.refused = false;
            }
        });
        if page.listening {
            listen(app, &mut page, ctx);
        }
        if page.refused {
            let text = "Підійде F1–F24 або літера чи цифра разом із Ctrl чи Alt.";
            ui.label(RichText::new(text).color(ACCENT));
        }
        let mut ask = settings.ask_comment;
        if ui.checkbox(&mut ask, "Після знімка одразу питати коментар поверх гри").changed()
        {
            app.engine.change_settings(|s| s.ask_comment = ask);
        }

        ui.add_space(10.0);
        ui.label(RichText::new("Фото, зроблені камерою VRChat").font(semibold(15.0)));
        for (value, text) in [
            (Photos::CollectingWorlds, "Додавати зі світів, які збирають помилки"),
            (Photos::AllWorlds, "Додавати з усіх світів"),
            (Photos::Never, "Не додавати"),
        ] {
            if ui.radio(settings.photos == value, text).clicked() {
                app.engine.change_settings(|s| s.photos = value);
            }
        }

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button("Відкрити теку зі звітами").clicked() {
                open(app.store.dir());
            }
            ui.add(
                egui::Label::new(RichText::new(app.store.dir().to_string_lossy()).size(13.0).color(FAINT)).truncate(),
            );
        });
        ui.add_space(4.0);
    });
    let escaped = !page.listening && ctx.input(|i| i.key_pressed(Key::Escape));
    if stays && !escaped {
        app.preferences = Some(page);
    }
}

fn listen(app: &App, page: &mut Page, ctx: &Context) {
    let pressed = ctx.input(|i| {
        i.events.iter().find_map(|event| match event {
            Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
            _ => None,
        })
    });
    let Some((key, modifiers)) = pressed else { return };
    page.listening = false;
    if key == Key::Escape {
        return;
    }
    match Hotkey::new(modifiers.ctrl, modifiers.alt, modifiers.shift, key.name()) {
        Some(hotkey) => app.engine.change_settings(|s| s.hotkey = hotkey),
        None => page.refused = true,
    }
}
