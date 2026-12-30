//! Textures of the pictures in reports, loaded in the background when something first shows them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use eframe::egui::{ColorImage, Context, TextureFilter, TextureHandle, TextureOptions};

use crate::imaging;

/// Textures kept after they leave the screen.
const KEEP: usize = 160;
const LOADERS: usize = 3;

type Key = (PathBuf, u32);

enum Slot {
    Loading,
    Ready(TextureHandle),
    Failed,
}

pub struct Images {
    slots: HashMap<Key, (Slot, u64)>,
    frame: u64,
    orders: Sender<Key>,
    loaded: Receiver<(Key, Option<ColorImage>)>,
}

impl Images {
    pub fn new(ctx: &Context) -> Self {
        let (orders, queue) = channel::<Key>();
        let (done, loaded) = channel();
        let queue = Arc::new(Mutex::new(queue));
        for _ in 0..LOADERS {
            let (queue, done, ctx) = (queue.clone(), done.clone(), ctx.clone());
            std::thread::spawn(move || {
                loop {
                    let Ok((path, side)) = queue.lock().unwrap().recv() else { return };
                    let image = imaging::thumbnail(&path, side).ok().map(|image| {
                        let size = [image.width() as usize, image.height() as usize];
                        ColorImage::from_rgba_unmultiplied(size, image.as_raw())
                    });
                    let _ = done.send(((path, side), image));
                    ctx.request_repaint();
                }
            });
        }
        Self { slots: HashMap::new(), frame: 0, orders, loaded }
    }

    pub fn begin_frame(&mut self, ctx: &Context) {
        self.frame += 1;
        while let Ok((key, image)) = self.loaded.try_recv() {
            let slot = match image {
                Some(image) => {
                    let options = TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear));
                    Slot::Ready(ctx.load_texture(key.0.to_string_lossy(), image, options))
                }
                None => Slot::Failed,
            };
            self.slots.insert(key, (slot, self.frame));
        }
        if self.slots.len() > KEEP {
            // Everything on screen was used in the previous frame, so this drops only the rest.
            let mut ages: Vec<u64> = self.slots.values().map(|(_, used)| *used).collect();
            ages.sort_unstable();
            let oldest_kept = ages[ages.len() - KEEP].min(self.frame - 1);
            self.slots.retain(|_, (slot, used)| *used >= oldest_kept || matches!(slot, Slot::Loading));
        }
    }

    /// The picture no larger than `side`, once it is there.
    pub fn get(&mut self, path: &Path, side: u32) -> Option<&TextureHandle> {
        let key = (path.to_owned(), side);
        if !self.slots.contains_key(&key) {
            let _ = self.orders.send(key.clone());
            self.slots.insert(key.clone(), (Slot::Loading, self.frame));
        }
        let (slot, used) = self.slots.get_mut(&key)?;
        *used = self.frame;
        match slot {
            Slot::Ready(texture) => Some(texture),
            _ => None,
        }
    }

    /// A file with the same name may be another picture later.
    pub fn forget(&mut self, path: &Path) {
        self.slots.retain(|(known, _), _| known != path);
    }
}
