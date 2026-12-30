//! What can be chosen: the key, the comment over the game, the photos, the language.

use eframe::egui::{
    self, Align2, Context, Event, Frame, Key, Margin, RichText, ScrollArea, TextEdit, Ui, Window, vec2,
};

use super::theme::*;
use super::widgets::{primary, secondary};
use super::{App, open};
use crate::courier::{self, State};
use crate::hotkey::Hotkey;
use crate::language::{Language, say, tr};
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
    let window = Window::new(RichText::new(tr("Налаштування", "Settings")).font(semibold(17.0)))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(480.0)
        .frame(Frame::window(&ctx.global_style()).inner_margin(Margin::symmetric(18, 12)))
        .open(&mut stays);
    // The smallest window of the program is lower than all the settings together.
    let height = ctx.content_rect().height() - 110.0;
    window.show(ctx, |ui| {
        ScrollArea::vertical()
            .max_height(height)
            .min_scrolled_height(height)
            .show(ui, |ui| content(app, &mut page, ui));
    });
    let escaped = !page.listening && ctx.input(|i| i.key_pressed(Key::Escape));
    if stays && !escaped {
        app.preferences = Some(page);
    }
}

fn content(app: &mut App, page: &mut Page, ui: &mut Ui) {
    let settings = app.engine.settings();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(tr("Клавіша, яка робить знімок у грі", "Key that takes a screenshot in the game"));
        let text = if page.listening {
            tr("Натисніть клавішу…", "Press a key…").to_owned()
        } else {
            settings.hotkey.name()
        };
        if secondary(ui, &text).clicked() {
            page.listening = !page.listening;
            page.refused = false;
        }
    });
    if page.listening {
        listen(app, page, ui.ctx());
    }
    if page.refused {
        let text = tr(
            "Підійде F1–F24 або літера чи цифра разом із Ctrl чи Alt.",
            "Use F1–F24, or a letter or digit together with Ctrl or Alt.",
        );
        ui.label(RichText::new(text).color(ACCENT));
    }
    let mut ask = settings.ask_comment;
    if ui
        .checkbox(
            &mut ask,
            tr(
                "Після знімка одразу питати коментар поверх гри",
                "Ask for a comment over the game after the screenshot",
            ),
        )
        .changed()
    {
        app.engine.change_settings(|s| s.ask_comment = ask);
    }

    ui.add_space(10.0);
    ui.label(
        RichText::new(tr("Фото, зроблені камерою VRChat", "Photos taken with VRChat's camera")).font(semibold(15.0)),
    );
    for (value, text) in [
        (Photos::CollectingWorlds, tr("Додавати зі світів, які збирають помилки", "Add from worlds that collect bugs")),
        (Photos::AllWorlds, tr("Додавати з усіх світів", "Add from all worlds")),
        (Photos::Never, tr("Не додавати", "Do not add")),
    ] {
        if ui.radio(settings.photos == value, text).clicked() {
            app.engine.change_settings(|s| s.photos = value);
        }
    }

    ui.add_space(10.0);
    sending(app, ui, settings.send);

    ui.add_space(10.0);
    ui.label(RichText::new(tr("Мова", "Language")).font(semibold(15.0)));
    ui.horizontal(|ui| {
        for (value, text) in [
            (None, tr("Як у Windows", "Same as Windows")),
            (Some(Language::Ukrainian), "Українська"),
            (Some(Language::English), "English"),
        ] {
            if ui.radio(settings.language == value, text).clicked() {
                app.engine.change_settings(|s| s.language = value);
            }
            ui.add_space(8.0);
        }
    });

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if ui.button(tr("Відкрити теку зі звітами", "Open the folder with reports")).clicked() {
            open(app.store.dir());
        }
        ui.add(egui::Label::new(RichText::new(app.store.dir().to_string_lossy()).size(13.0).color(FAINT)).truncate());
    });
    ui.add_space(4.0);
}

fn sending(app: &mut App, ui: &mut Ui, on: bool) {
    let title = tr("Надсилання автору світу", "Sending to the author of the world");
    ui.label(RichText::new(title).font(semibold(15.0)));
    let courier = app.engine.courier.clone();
    if courier.has_key() {
        let mut send = on;
        let text = tr("Надсилати звіти, до яких є коментар", "Send reports that have a comment");
        if ui.checkbox(&mut send, text).changed() {
            app.engine.change_settings(|s| s.send = send);
        }
        let state = match courier.state() {
            State::NoKey | State::Connecting => tr("З'єднуюся із сервером…", "Connecting to the server…").to_owned(),
            State::Fine => match courier.waiting() {
                0 => tr("Зв'язок із сервером є.", "The server is connected.").to_owned(),
                n => say!("Чекають на надсилання: {n}.", "Waiting to be sent: {n}."),
            },
            State::Offline => {
                format!(
                    "{} {}",
                    courier::offline(),
                    tr("Програма спробує ще раз сама.", "The program will try again by itself.")
                )
            }
            State::Refused(refusal) => refusal.text().to_owned(),
        };
        ui.label(RichText::new(state).size(13.0).color(FAINT));
        return;
    }

    let about = tr(
        "Якщо світ збирає помилки, програма може сама надсилати його авторові ваші побажання та звіти з коментарями: текст, знімки, місце й час. Вашого імені вона не надсилає, але на знімку може бути видно інших гравців. Читати звіти й відповідати на них авторові може допомагати Claude, модель штучного інтелекту. Помилку автор може описати своїми словами в публічному issue на GitHub, але без вашого тексту й знімків. Коли ви видаляєте звіт, він зникає і з сервера.",
        "If a world collects bugs, the program can send your suggestions and reports with comments to its author: the text, pictures, location and time. It does not send your name, but other players may be visible in the picture. Claude, an AI model, may help the author to read the reports and to answer them. The author may describe the bug in a public issue on GitHub in other words, but without your text and pictures. When you delete a report, it disappears from the server too.",
    );
    ui.label(RichText::new(about).color(DIM));
    let joining = &mut app.joining;
    let (mut agree, mut enter) = (false, false);
    ui.add_enabled_ui(!joining.asked, |ui| {
        ui.horizontal(|ui| {
            agree = primary(ui, true, tr("Погоджуюсь, надсилати", "I agree, send them")).clicked();
            ui.add_space(8.0);
            let hint = tr("Ключ від автора світу", "Key from the author");
            let field = TextEdit::singleline(&mut joining.key).password(true).hint_text(hint).margin(vec2(10.0, 9.0));
            let field = ui.add(field.desired_width(170.0));
            field.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, hint));
            let ready = !joining.key.trim().is_empty();
            let text = tr("Із ключем", "Use key");
            enter = ui.add_enabled(ready, egui::Button::new(text).min_size(vec2(0.0, 36.0))).clicked();
        });
    });
    if let Some(refusal) = &joining.refusal {
        ui.label(RichText::new(refusal).color(ACCENT));
    }
    if agree || enter {
        joining.asked = true;
        joining.refusal = None;
        let key = joining.key.clone();
        if enter { app.engine.use_key(key) } else { app.engine.agree_to_send() }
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
