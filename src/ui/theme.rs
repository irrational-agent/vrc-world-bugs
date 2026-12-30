//! Colours, fonts and egui style: neutral dark surfaces, so that the screenshots keep their own colours.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle,
    Visuals, vec2,
};

pub const SIDE: Color32 = Color32::from_rgb(0x14, 0x15, 0x18);
pub const BG: Color32 = Color32::from_rgb(0x1A, 0x1C, 0x20);
pub const CARD: Color32 = Color32::from_rgb(0x23, 0x26, 0x2B);
pub const CARD_HI: Color32 = Color32::from_rgb(0x2C, 0x30, 0x36);
pub const CONTROL: Color32 = Color32::from_rgb(0x33, 0x37, 0x3E);
pub const CONTROL_HI: Color32 = Color32::from_rgb(0x40, 0x45, 0x4D);
pub const BORDER: Color32 = Color32::from_rgb(0x3A, 0x3F, 0x47);
pub const TEXT: Color32 = Color32::from_rgb(0xEE, 0xEF, 0xF1);
pub const DIM: Color32 = Color32::from_rgb(0xAE, 0xB3, 0xBB);
pub const FAINT: Color32 = Color32::from_rgb(0x86, 0x8C, 0x96);
pub const ACCENT: Color32 = Color32::from_rgb(0xFF, 0x9C, 0x5A);
/// Text on the accent colour.
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x33, 0x16, 0x04);
pub const GREEN: Color32 = Color32::from_rgb(0x7F, 0xD9, 0x9A);
pub const RED: Color32 = Color32::from_rgb(0xF7, 0x86, 0x82);

/// Segoe Fluent Icons code points.
pub mod icon {
    pub const ADD: &str = "\u{E710}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const CLOSE: &str = "\u{E711}";
    pub const DELETE: &str = "\u{E74D}";
    pub const FOLDER: &str = "\u{E8B7}";
    pub const OPEN: &str = "\u{E8A7}";
    pub const COPY: &str = "\u{E8C8}";
    pub const PLACE: &str = "\u{E707}";
    pub const PICTURE: &str = "\u{E8B9}";
    pub const CHECK: &str = "\u{E73E}";
    pub const MESSAGE: &str = "\u{E8BD}";
    pub const ANSWER: &str = "\u{E97A}";
}

pub fn alpha(color: Color32, alpha: f32) -> Color32 {
    color.gamma_multiply(alpha)
}

pub fn text(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, style);
}

/// Segoe UI first. Scripts it lacks come from the system font provider that eframe installs.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::env::var_os("WINDIR").map_or_else(|| r"C:\Windows".into(), PathBuf::from).join("Fonts");
    let fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut family = |family: FontFamily, files: &[&str]| {
        let mut names = Vec::new();
        for file in files {
            if let Ok(bytes) = std::fs::read(dir.join(file)) {
                fonts.font_data.insert((*file).to_owned(), Arc::new(FontData::from_owned(bytes)));
                names.push((*file).to_owned());
                break;
            }
        }
        names.extend(fallback.iter().cloned());
        fonts.families.insert(family, names);
    };
    family(FontFamily::Proportional, &["segoeui.ttf"]);
    family(FontFamily::Name("semibold".into()), &["seguisb.ttf", "segoeuib.ttf", "segoeui.ttf"]);
    family(FontFamily::Name("icons".into()), &["SegoeIcons.ttf", "segmdl2.ttf"]);
    family(FontFamily::Monospace, &["consola.ttf"]);
    ctx.set_fonts(fonts);
}

fn style(style: &mut egui::Style) {
    style.visuals = Visuals::dark();
    let v = &mut style.visuals;
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_shadow = Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(150) };
    v.popup_shadow = Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(130) };
    v.extreme_bg_color = SIDE;
    v.text_edit_bg_color = Some(SIDE);
    v.faint_bg_color = CARD;
    v.selection.bg_fill = alpha(ACCENT, 0.35);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.text_cursor.stroke = Stroke::new(2.0, ACCENT);
    v.hyperlink_color = ACCENT;
    v.warn_fg_color = ACCENT;
    v.error_fg_color = RED;

    let radius = CornerRadius::same(7);
    let w = &mut v.widgets;
    for (state, fill, border, ink) in [
        (&mut w.noninteractive, CARD, BORDER, TEXT),
        (&mut w.inactive, CONTROL, BORDER, TEXT),
        (&mut w.hovered, CONTROL_HI, alpha(ACCENT, 0.5), Color32::WHITE),
        (&mut w.active, CONTROL_HI, ACCENT, Color32::WHITE),
        (&mut w.open, CONTROL_HI, BORDER, TEXT),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, border);
        state.fg_stroke = Stroke::new(1.0, ink);
        state.corner_radius = radius;
        state.expansion = 0.0;
    }

    let s = &mut style.spacing;
    s.item_spacing = vec2(8.0, 8.0);
    s.button_padding = vec2(12.0, 7.0);
    s.interact_size.y = 34.0;
    s.menu_margin = Margin::same(8);
    s.icon_width = 18.0;
    s.icon_width_inner = 10.0;

    style.text_styles = [
        (TextStyle::Small, text(13.0)),
        (TextStyle::Body, text(15.0)),
        (TextStyle::Button, text(15.0)),
        (TextStyle::Heading, semibold(24.0)),
        (TextStyle::Monospace, FontId::new(14.5, FontFamily::Monospace)),
    ]
    .into();
}
