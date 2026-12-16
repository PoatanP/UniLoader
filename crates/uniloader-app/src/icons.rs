//! Mod and modpack icons: fetched in the background, cached on disk, and
//! turned into textures. Missing icons fall back to letter tiles.

use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

use egui::{self, ColorImage, TextureHandle, TextureOptions};

enum Slot {
    Loading,
    Ready(TextureHandle),
    Failed,
}

pub struct Icons {
    slots: HashMap<String, Slot>,
    queue: Sender<String>,
    done: Receiver<(String, Option<ColorImage>)>,
    ctx: egui::Context,
}

const SIZE: u32 = 96;

impl Icons {
    pub fn new(ctx: &egui::Context) -> Self {
        let (qtx, qrx) = channel::<String>();
        let (dtx, drx) = channel();
        let qrx = Arc::new(Mutex::new(qrx));
        for _ in 0..6 {
            let qrx = qrx.clone();
            let dtx = dtx.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || loop {
                let Ok(url) = qrx.lock().unwrap().recv() else { return };
                let img = load(&url);
                if dtx.send((url, img)).is_err() {
                    return;
                }
                ctx.request_repaint();
            });
        }
        Self { slots: HashMap::new(), queue: qtx, done: drx, ctx: ctx.clone() }
    }

    /// The icon for `url` if it's ready; starts loading it otherwise.
    pub fn get(&mut self, url: Option<&str>) -> Option<TextureHandle> {
        let url = url.filter(|u| !u.is_empty())?;
        match self.slots.get(url) {
            Some(Slot::Ready(t)) => Some(t.clone()),
            Some(_) => None,
            None => {
                self.slots.insert(url.to_string(), Slot::Loading);
                let _ = self.queue.send(url.to_string());
                None
            }
        }
    }

    /// A small monochrome texture rendered from an SVG (category icons).
    /// It is drawn white so the caller can tint it.
    pub fn svg(&mut self, key: &str, svg: &str) -> Option<TextureHandle> {
        if let Some(slot) = self.slots.get(key) {
            return match slot {
                Slot::Ready(t) => Some(t.clone()),
                _ => None,
            };
        }
        let slot = match render_svg(svg, 32) {
            Some(img) => Slot::Ready(self.ctx.load_texture(key, img, TextureOptions::LINEAR)),
            None => Slot::Failed,
        };
        self.slots.insert(key.to_string(), slot);
        self.svg(key, svg)
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((url, img)) = self.done.try_recv() {
            let slot = match img {
                Some(img) => Slot::Ready(ctx.load_texture(&url, img, TextureOptions::LINEAR)),
                None => Slot::Failed,
            };
            self.slots.insert(url, slot);
        }
    }
}

fn cache_path(url: &str) -> std::path::PathBuf {
    let h = url.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    uniloader_core::paths::data_dir().join("icons").join(format!("{h:016x}"))
}

fn load(url: &str) -> Option<ColorImage> {
    // A picture on disk (e.g. a custom CurseForge instance image).
    if !url.starts_with("http") {
        let img = image::open(url).ok()?.thumbnail(SIZE, SIZE).to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        return Some(ColorImage::from_rgba_unmultiplied(size, img.as_raw()));
    }
    let path = cache_path(url);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(_) => {
            let resp = uniloader_core::http::client().get(url).send().ok()?.error_for_status().ok()?;
            let b = resp.bytes().ok()?.to_vec();
            let img = image::load_from_memory(&b).ok()?;
            // Cache a small PNG, not the original (some icons are huge).
            let small = img.thumbnail(SIZE, SIZE);
            let mut out = std::io::Cursor::new(Vec::new());
            small.write_to(&mut out, image::ImageFormat::Png).ok()?;
            let _ = std::fs::create_dir_all(path.parent()?);
            let _ = std::fs::write(&path, out.get_ref());
            out.into_inner()
        }
    };
    let img = image::load_from_memory(&bytes).ok()?.thumbnail(SIZE, SIZE).to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}

fn render_svg(svg: &str, size: u32) -> Option<ColorImage> {
    use resvg::{tiny_skia, usvg};
    let svg = svg.replace("currentColor", "#ffffff");
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(size, size)?;
    let s = tree.size();
    let scale = size as f32 / s.width().max(s.height());
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Some(ColorImage::from_rgba_premultiplied([size as usize, size as usize], pixmap.data()))
}
