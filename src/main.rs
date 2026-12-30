#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;

use eframe::egui::{IconData, ViewportBuilder};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SW_RESTORE, SetForegroundWindow, ShowWindow};
use windows::core::{PCWSTR, h};
use world_bugs::engine::Config;
use world_bugs::icon;
use world_bugs::language::tr;
use world_bugs::ui::App;

fn main() {
    let config = Config::default();
    let _only = match only_copy(&config.home) {
        Err(e) if e.raw_os_error() == Some(SHARING_VIOLATION) => return show_the_other(),
        // Any other trouble with the folder is told by the program itself.
        lock => lock.ok(),
    };
    let size = 128;
    let viewport = ViewportBuilder::default()
        .with_title("World Bugs")
        .with_app_id("world-bugs")
        .with_inner_size([1240.0, 840.0])
        .with_min_inner_size([900.0, 620.0])
        .with_icon(IconData { rgba: icon::render(size), width: size, height: size });
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    let ran = eframe::run_native("World Bugs", options, Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx, config)?))));
    if let Err(e) = ran {
        let text = format!("{}: {e}", tr("Програма не змогла запуститися", "The program could not start"));
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("World Bugs")
            .set_description(text)
            .show();
        std::process::exit(1);
    }
}

const SHARING_VIOLATION: i32 = 32;

/// Two copies would make two reports of every photo, so the folder with the reports lets in only one.
fn only_copy(home: &Path) -> io::Result<File> {
    std::fs::create_dir_all(home)?;
    OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(home.join("in-use"))
}

fn show_the_other() {
    unsafe {
        if let Ok(window) = FindWindowW(PCWSTR::null(), h!("World Bugs")) {
            let _ = ShowWindow(window, SW_RESTORE);
            let _ = SetForegroundWindow(window);
        }
    }
}
