//! The UniLoader logo: the full-color "complex" version, the one-color
//! "simple" version (drawn in the accent color), or the user's own image.

use std::path::{Path, PathBuf};

use egui::{Color32, ColorImage, TextureHandle, TextureOptions};
use image::RgbaImage;
use uniloader_core::instance::LogoStyle;

const COMPLEX: &[u8] = include_bytes!("../assets/logo/complex.png");
/// White shape with alpha; tinted when drawn.
const SIMPLE: &[u8] = include_bytes!("../assets/logo/simple.png");

fn decode(bytes: &[u8]) -> Option<RgbaImage> {
    image::load_from_memory(bytes).ok().map(|i| i.into_rgba8())
}

/// The picture for a style. `accent` colors the simple logo.
pub fn image(style: LogoStyle, custom: Option<&Path>, accent: Color32) -> RgbaImage {
    let custom = match (style, custom) {
        (LogoStyle::Custom, Some(p)) => image::open(p).ok().map(|i| i.into_rgba8()),
        _ => None,
    };
    if let Some(img) = custom {
        return img;
    }
    if style == LogoStyle::Simple {
        let mut img = decode(SIMPLE).expect("bundled logo");
        for p in img.pixels_mut() {
            p.0 = [accent.r(), accent.g(), accent.b(), p.0[3]];
        }
        return img;
    }
    decode(COMPLEX).expect("bundled logo")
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
    key: Option<(LogoStyle, Option<PathBuf>, u32, u64)>,
    tex: Option<TextureHandle>,
}

impl Logo {
    pub fn texture(
        &mut self,
        ctx: &egui::Context,
        style: LogoStyle,
        custom: Option<&Path>,
        accent: Color32,
    ) -> Option<TextureHandle> {
        let stamp = custom
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64);
        let key = (style, custom.map(Path::to_path_buf), u32::from_be_bytes(accent.to_array()), stamp);
        if self.key.as_ref() != Some(&key) {
            let img = image(style, custom, accent);
            let small = image::imageops::resize(&img, 256, 256, image::imageops::FilterType::Lanczos3);
            ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(std::sync::Arc::new(egui::IconData {
                rgba: small.as_raw().clone(),
                width: 256,
                height: 256,
            }))));
            let view = image::imageops::resize(&img, 128, 128, image::imageops::FilterType::Lanczos3);
            self.tex = Some(ctx.load_texture("uniloader-logo", to_color_image(&view), TextureOptions::LINEAR));
            self.key = Some(key);
        }
        self.tex.clone()
    }
}

/// Small previews for the logo picker in Settings.
#[derive(Default)]
pub struct Previews {
    key: Option<(u32, Option<PathBuf>, u64)>,
    pub complex: Option<TextureHandle>,
    pub simple: Option<TextureHandle>,
    pub custom: Option<TextureHandle>,
}

impl Previews {
    pub fn update(&mut self, ctx: &egui::Context, custom: Option<&Path>, accent: Color32) {
        let stamp = custom
            .and_then(|p| std::fs::metadata(p).ok())
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64);
        let key = (u32::from_be_bytes(accent.to_array()), custom.map(Path::to_path_buf), stamp);
        if self.key.as_ref() == Some(&key) {
            return;
        }
        let tex = |name: &str, img: RgbaImage| {
            let img = image::imageops::resize(&img, 128, 128, image::imageops::FilterType::Lanczos3);
            ctx.load_texture(name, to_color_image(&img), TextureOptions::LINEAR)
        };
        if self.complex.is_none() {
            self.complex = Some(tex("logo-complex", image(LogoStyle::Complex, None, accent)));
        }
        self.simple = Some(tex("logo-simple", image(LogoStyle::Simple, None, accent)));
        self.custom = custom.and_then(|p| image::open(p).ok()).map(|i| tex("logo-custom", i.into_rgba8()));
        self.key = Some(key);
    }
}
