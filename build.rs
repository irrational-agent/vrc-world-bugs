//! Puts the icon and version details into the exe.

use std::path::{Path, PathBuf};

#[path = "src/icon.rs"]
mod icon;

fn main() {
    println!("cargo:rerun-if-changed=src/icon.rs");
    let ico = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("world-bugs.ico");
    write_ico(&ico, &[16, 20, 24, 32, 40, 48, 64, 128, 256]);
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ico.to_str().unwrap());
    resource.set("FileDescription", "World Bugs");
    resource.set("ProductName", "World Bugs");
    resource.compile().expect("embedding the icon");
}

/// An .ico with PNG entries.
fn write_ico(path: &Path, sizes: &[u32]) {
    let images: Vec<Vec<u8>> = sizes.iter().map(|&size| png(size)).collect();
    let mut ico = Vec::new();
    for value in [0u16, 1, sizes.len() as u16] {
        ico.extend(value.to_le_bytes());
    }
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (&size, image) in sizes.iter().zip(&images) {
        // Zero stands for 256.
        let side = if size >= 256 { 0 } else { size as u8 };
        ico.extend([side, side, 0, 0, 1, 0, 32, 0]);
        ico.extend((image.len() as u32).to_le_bytes());
        ico.extend(offset.to_le_bytes());
        offset += image.len() as u32;
    }
    ico.extend(images.concat());
    std::fs::write(path, ico).unwrap();
}

fn png(size: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, size, size);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().unwrap().write_image_data(&icon::render(size)).unwrap();
    out
}
