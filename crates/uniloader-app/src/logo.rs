//! The UniLoader logo: the full-color "complex" version, the one-color
//! "simple" version (drawn in the accent color), or the user's own image.

use std::path::{Path, PathBuf};

use egui::{Color32, ColorImage, TextureHandle, TextureOptions};
use image::RgbaImage;
use uniloader_core::instance::{LogoColors, LogoStyle};

const COMPLEX: &[u8] = include_bytes!("../assets/logo/complex.png");
/// White shape with alpha; tinted when drawn.
const SIMPLE: &[u8] = include_bytes!("../assets/logo/simple.png");
/// Which part each pixel belongs to: 255 = anvil, 0 = rings (soft edges).
const COMPLEX_PARTS: &[u8] = include_bytes!("../assets/logo/complex-parts.png");
const SIMPLE_PARTS: &[u8] = include_bytes!("../assets/logo/simple-parts.png");

/// Bundled pictures are decoded once.
fn parts(bytes: &'static [u8]) -> &'static image::GrayImage {
    static C: std::sync::OnceLock<image::GrayImage> = std::sync::OnceLock::new();
    static S: std::sync::OnceLock<image::GrayImage> = std::sync::OnceLock::new();
    let cell = if std::ptr::eq(bytes, COMPLEX_PARTS) { &C } else { &S };
    cell.get_or_init(|| image::load_from_memory(bytes).expect("bundled logo parts").into_luma8())
}

fn bundled(bytes: &'static [u8]) -> RgbaImage {
    static C: std::sync::OnceLock<RgbaImage> = std::sync::OnceLock::new();
    static S: std::sync::OnceLock<RgbaImage> = std::sync::OnceLock::new();
    let cell = if std::ptr::eq(bytes, COMPLEX) { &C } else { &S };
    cell.get_or_init(|| decode(bytes).expect("bundled logo")).clone()
}

fn luma(p: [u8; 4]) -> f32 {
    0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32
}

/// Recolor the complex logo's parts, keeping its shading: each pixel keeps
/// its brightness relative to the part's average, in the new color.
fn recolor_complex(img: &mut RgbaImage, colors: LogoColors) {
    if colors.anvil.is_none() && colors.rings.is_none() {
        return;
    }
    let parts = parts(COMPLEX_PARTS);
    // Average brightness of each part.
    let (mut sum, mut n) = ([0f32; 2], [0f32; 2]);
    for (p, w) in img.pixels().zip(parts.pixels()) {
        if p.0[3] > 128 {
            let k = (w.0[0] > 127) as usize;
            sum[k] += luma(p.0);
            n[k] += 1.0;
        }
    }
    let base = [sum[0] / n[0].max(1.0), sum[1] / n[1].max(1.0)];
    for (p, w) in img.pixels_mut().zip(parts.pixels()) {
        let wa = w.0[0] as f32 / 255.0;
        let orig = [p.0[0] as f32, p.0[1] as f32, p.0[2] as f32];
        let l = luma(p.0);
        let shade = |c: Option<[u8; 3]>, k: usize| -> [f32; 3] {
            match c {
                Some(c) => {
                    let f = (l / base[k].max(1.0)).min(1.8);
                    [c[0] as f32 * f, c[1] as f32 * f, c[2] as f32 * f]
                }
                None => orig,
            }
        };
        let (r, a) = (shade(colors.rings, 0), shade(colors.anvil, 1));
        for i in 0..3 {
            p.0[i] = (r[i] * (1.0 - wa) + a[i] * wa).round().clamp(0.0, 255.0) as u8;
        }
    }
}

fn decode(bytes: &[u8]) -> Option<RgbaImage> {
    image::load_from_memory(bytes).ok().map(|i| i.into_rgba8())
}

/// The picture for a style. `accent` colors the simple logo.
pub fn image(style: LogoStyle, custom: Option<&Path>, accent: Color32, colors: LogoColors) -> RgbaImage {
    let custom = match (style, custom) {
        (LogoStyle::Custom, Some(p)) => image::open(p).ok().map(|i| i.into_rgba8()),
        _ => None,
    };
    if let Some(img) = custom {
        return img;
    }
    if style == LogoStyle::Simple {
        let mut img = bundled(SIMPLE);
        let parts = parts(SIMPLE_PARTS);
        let acc = [accent.r(), accent.g(), accent.b()];
        let (a, r) = (colors.anvil.unwrap_or(acc), colors.rings.unwrap_or(acc));
        for (p, w) in img.pixels_mut().zip(parts.pixels()) {
            let t = w.0[0] as f32 / 255.0;
            let m = |i: usize| (r[i] as f32 * (1.0 - t) + a[i] as f32 * t).round() as u8;
            p.0 = [m(0), m(1), m(2), p.0[3]];
        }
        return img;
    }
    let mut img = bundled(COMPLEX);
    recolor_complex(&mut img, colors);
    img
}

/// Make a user's picture into a square logo (transparent padding, at most
/// 512 px) and keep a copy in UniLoader's data folder, so it survives the
/// original being moved. Returns the copy's path.
pub fn import_custom(src: &Path) -> Result<PathBuf, String> {
    let img = image::open(src).map_err(|e| format!("Couldn't open that picture: {e}"))?.into_rgba8();
    let s = img.width().max(img.height());
    let mut square = RgbaImage::new(s, s);
    image::imageops::overlay(&mut square, &img, ((s - img.width()) / 2) as i64, ((s - img.height()) / 2) as i64);
    let square = if s > 512 {
        image::imageops::resize(&square, 512, 512, image::imageops::FilterType::Lanczos3)
    } else {
        square
    };
    let dir = uniloader_core::paths::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let dest = dir.join("custom-logo.png");
    square.save(&dest).map_err(|e| format!("Couldn't save the logo: {e}"))?;
    Ok(dest)
}

fn to_color_image(img: &RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

/// The logo as a texture, plus the window icon, rebuilt only when the
/// choice (or the accent, for the simple logo) changes.
#[derive(Default)]
pub struct Logo {
    key: Option<(LogoStyle, Option<PathBuf>, u32, u64, LogoColors)>,
    tex: Option<TextureHandle>,
    /// The current window icon and a counter that goes up when it changes,
    /// so the Windows taskbar icon can follow it.
    pub icon: Option<(u64, std::sync::Arc<egui::IconData>)>,
}

impl Logo {
    pub fn texture(
        &mut self,
        ctx: &egui::Context,
        style: LogoStyle,
        custom: Option<&Path>,
        accent: Color32,
        colors: LogoColors,
    ) -> Option<TextureHandle> {
        let stamp = custom
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64);
        let key = (style, custom.map(Path::to_path_buf), u32::from_be_bytes(accent.to_array()), stamp, colors);
        if self.key.as_ref() != Some(&key) {
            let img = image(style, custom, accent, colors);
            let small = image::imageops::resize(&img, 256, 256, image::imageops::FilterType::Lanczos3);
            let icon = std::sync::Arc::new(egui::IconData { rgba: small.as_raw().clone(), width: 256, height: 256 });
            ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(icon.clone())));
            let generation = self.icon.as_ref().map_or(1, |(g, _)| g + 1);
            self.icon = Some((generation, icon));
            let view = image::imageops::resize(&img, 128, 128, image::imageops::FilterType::Lanczos3);
            self.tex = Some(ctx.load_texture("uniloader-logo", to_color_image(&view), TextureOptions::LINEAR));
            self.key = Some(key);
        }
        self.tex.clone()
    }
}

/// A small logo texture, for a theme card.
pub fn thumbnail(
    ctx: &egui::Context,
    name: &str,
    style: LogoStyle,
    custom: Option<&Path>,
    accent: Color32,
    colors: LogoColors,
) -> TextureHandle {
    let img = image(style, custom, accent, colors);
    let img = image::imageops::resize(&img, 96, 96, image::imageops::FilterType::Triangle);
    ctx.load_texture(name, to_color_image(&img), TextureOptions::LINEAR)
}

/// Small previews for the logo picker in Settings.
#[derive(Default)]
pub struct Previews {
    key: Option<(u32, Option<PathBuf>, u64, LogoColors)>,
    pub complex: Option<TextureHandle>,
    pub simple: Option<TextureHandle>,
    pub custom: Option<TextureHandle>,
}

impl Previews {
    pub fn update(&mut self, ctx: &egui::Context, custom: Option<&Path>, accent: Color32, colors: LogoColors) {
        let stamp = custom
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64);
        let key = (u32::from_be_bytes(accent.to_array()), custom.map(Path::to_path_buf), stamp, colors);
        if self.key.as_ref() == Some(&key) {
            return;
        }
        let tex = |name: &str, img: RgbaImage| {
            let img = image::imageops::resize(&img, 128, 128, image::imageops::FilterType::Lanczos3);
            ctx.load_texture(name, to_color_image(&img), TextureOptions::LINEAR)
        };
        self.complex = Some(tex("logo-complex", image(LogoStyle::Complex, None, accent, colors)));
        self.simple = Some(tex("logo-simple", image(LogoStyle::Simple, None, accent, colors)));
        self.custom = custom.and_then(|p| image::open(p).ok()).map(|i| tex("logo-custom", i.into_rgba8()));
        self.key = Some(key);
    }
}
