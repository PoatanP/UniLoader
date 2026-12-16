//! Custom app background: a picture, an animated GIF or an MP4 (H.264)
//! video. A worker thread decodes it, scales it down, blurs it and hands
//! frames to the UI, which shows them behind everything else.

use std::io::{BufReader, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{ColorImage, TextureHandle, TextureOptions};
use image::RgbaImage;

/// File types the background picker accepts.
pub const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp"];
pub const ANIM_EXTS: &[&str] = &["gif"];
pub const VIDEO_EXTS: &[&str] = &["mp4", "m4v", "mov"];

enum Msg {
    Frame(ColorImage, Duration),
    Error(String),
}

pub struct Background {
    path: PathBuf,
    blur: f32,
    rx: Receiver<Msg>,
    stop: Arc<AtomicBool>,
    tex: Option<TextureHandle>,
    pending: Option<(ColorImage, Duration)>,
    due: Instant,
    pub error: Option<String>,
}

impl Background {
    pub fn start(ctx: &egui::Context, path: &Path, blur: f32) -> Self {
        let (tx, rx) = sync_channel(2);
        let stop = Arc::new(AtomicBool::new(false));
        let (p, s, c) = (path.to_path_buf(), stop.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = run(&p, blur, &tx, &s, &c);
            if let Err(e) = r {
                let _ = tx.send(Msg::Error(e));
                c.request_repaint();
            }
        });
        Self { path: path.to_path_buf(), blur, rx, stop, tex: None, pending: None, due: Instant::now(), error: None }
    }

    /// Switch to another file or blur, keeping the current frame on screen
    /// until the new one is ready.
    pub fn retarget(&mut self, ctx: &egui::Context, path: &Path, blur: f32) {
        let tex = self.tex.take();
        *self = Self::start(ctx, path, blur);
        self.tex = tex;
    }

    pub fn is(&self, path: &Path, blur: f32) -> bool {
        self.path == path && (self.blur - blur).abs() < 0.01
    }

    /// The frame to show now; moves animations along.
    pub fn texture(&mut self, ctx: &egui::Context) -> Option<&TextureHandle> {
        let now = Instant::now();
        if self.pending.is_none() {
            match self.rx.try_recv() {
                Ok(Msg::Frame(img, d)) => self.pending = Some((img, d)),
                Ok(Msg::Error(e)) => self.error = Some(e),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => {}
            }
        }
        if now >= self.due {
            if let Some((img, delay)) = self.pending.take() {
                match &mut self.tex {
                    Some(t) => t.set(img, TextureOptions::LINEAR),
                    None => self.tex = Some(ctx.load_texture("uniloader-background", img, TextureOptions::LINEAR)),
                }
                // Animations keep the UI ticking; a still picture doesn't.
                if delay < Duration::from_secs(3600) {
                    self.due = now + delay;
                }
            }
        }
        if self.tex.is_some() && self.due > now {
            ctx.request_repaint_after(self.due - now);
        } else if self.tex.is_none() && self.error.is_none() {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        self.tex.as_ref()
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn ext(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn run(path: &Path, blur: f32, tx: &SyncSender<Msg>, stop: &AtomicBool, ctx: &egui::Context) -> Result<(), String> {
    let e = ext(path);
    let send = |img: RgbaImage, max: u32, delay: Duration| -> bool {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        let ok = tx.send(Msg::Frame(prepare(img, max, blur), delay)).is_ok();
        ctx.request_repaint();
        ok
    };
    if ANIM_EXTS.contains(&e.as_str()) {
        run_gif(path, send)
    } else if VIDEO_EXTS.contains(&e.as_str()) {
        run_mp4(path, send)
    } else {
        let img = image::open(path).map_err(|e| format!("Couldn't open the background picture: {e}"))?;
        send(img.into_rgba8(), 1920, Duration::MAX);
        Ok(())
    }
}

fn run_gif(path: &Path, send: impl Fn(RgbaImage, u32, Duration) -> bool) -> Result<(), String> {
    use image::AnimationDecoder;
    loop {
        let file = std::fs::File::open(path).map_err(|e| format!("Couldn't open the GIF: {e}"))?;
        let dec = image::codecs::gif::GifDecoder::new(BufReader::new(file))
            .map_err(|e| format!("Couldn't read the GIF: {e}"))?;
        let mut n = 0;
        for frame in dec.into_frames() {
            let frame = frame.map_err(|e| format!("Couldn't read the GIF: {e}"))?;
            let (num, den) = frame.delay().numer_denom_ms();
            let ms = (num as f64 / den.max(1) as f64).max(20.0);
            if !send(frame.into_buffer(), 1280, Duration::from_secs_f64(ms / 1000.0)) {
                return Ok(());
            }
            n += 1;
        }
        if n <= 1 {
            return Ok(());
        }
    }
}

fn run_mp4(path: &Path, send: impl Fn(RgbaImage, u32, Duration) -> bool) -> Result<(), String> {
    let bad = |e: &dyn std::fmt::Display| format!("Couldn't play the video: {e}");
    loop {
        let file = std::fs::File::open(path).map_err(|e| bad(&e))?;
        let size = file.metadata().map_err(|e| bad(&e))?.len();
        let mut mp4 = mp4::Mp4Reader::read_header(BufReader::new(file), size).map_err(|e| bad(&e))?;
        let track = mp4
            .tracks()
            .values()
            .find(|t| matches!(t.media_type(), Ok(mp4::MediaType::H264)))
            .ok_or("Only H.264 MP4 videos are supported. Convert other formats to MP4 (H.264) first.")?;
        let id = track.track_id();
        let timescale = track.timescale().max(1) as f64;
        let samples = track.sample_count();
        let mut conv = Avcc::for_track(track).ok_or("The video is missing its H.264 setup data.")?;
        let mut dec = openh264::decoder::Decoder::new().map_err(|e| bad(&e))?;
        let mut packet = Vec::new();
        let mut rgba = Vec::new();
        let mut shown = 0;
        for i in 1..=samples {
            let Some(sample) = read_sample(&mut mp4, id, i) else { continue };
            conv.convert(&sample.bytes, &mut packet);
            let delay = Duration::from_secs_f64((sample.duration as f64 / timescale).clamp(0.005, 1.0));
            if let Ok(Some(yuv)) = dec.decode(&packet) {
                use openh264::formats::YUVSource;
                let (w, h) = yuv.dimensions();
                rgba.resize(w * h * 4, 0);
                yuv.write_rgba8(&mut rgba);
                let Some(img) = RgbaImage::from_raw(w as u32, h as u32, rgba.clone()) else { continue };
                if !send(img, 960, delay) {
                    return Ok(());
                }
                shown += 1;
            }
        }
        if shown == 0 {
            return Err("The video has no frames UniLoader can decode.".into());
        }
    }
}

fn read_sample<R: Read + Seek>(mp4: &mut mp4::Mp4Reader<R>, id: u32, i: u32) -> Option<mp4::Mp4Sample> {
    mp4.read_sample(id, i).ok().flatten()
}

/// Turns MP4's length-prefixed H.264 into the start-code stream OpenH264
/// wants, adding the SPS/PPS the MP4 keeps in its header before keyframes.
struct Avcc {
    len_size: usize,
    sps: Vec<Vec<u8>>,
    pps: Vec<Vec<u8>>,
}

impl Avcc {
    fn for_track(track: &mp4::Mp4Track) -> Option<Self> {
        let c = &track.trak.mdia.minf.stbl.stsd.avc1.as_ref()?.avcc;
        Some(Self {
            len_size: c.length_size_minus_one as usize + 1,
            sps: c.sequence_parameter_sets.iter().map(|n| n.bytes.clone()).collect(),
            pps: c.picture_parameter_sets.iter().map(|n| n.bytes.clone()).collect(),
        })
    }

    fn convert(&mut self, mut data: &[u8], out: &mut Vec<u8>) {
        out.clear();
        while data.len() > self.len_size {
            let n = data[..self.len_size].iter().fold(0usize, |n, b| n << 8 | *b as usize);
            data = &data[self.len_size..];
            if n == 0 || n > data.len() {
                break;
            }
            let nal = &data[..n];
            data = &data[n..];
            if nal[0] & 0x1F == 5 {
                for p in self.sps.iter().chain(&self.pps) {
                    out.extend([0, 0, 0, 1]);
                    out.extend(p);
                }
            }
            out.extend([0, 0, 0, 1]);
            out.extend(nal);
        }
    }
}

/// Scale down to at most `max` wide/high and blur. `blur` is in pixels at
/// a 1280-wide window, so it looks the same whatever the file's size.
fn prepare(img: RgbaImage, max: u32, blur: f32) -> ColorImage {
    let (w, h) = img.dimensions();
    let scale = (max as f32 / w.max(h) as f32).min(1.0);
    let img = if scale < 1.0 {
        let (nw, nh) = ((w as f32 * scale).round().max(1.0) as u32, (h as f32 * scale).round().max(1.0) as u32);
        image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let img = if blur > 0.3 {
        let sigma = blur * img.width() as f32 / 1280.0;
        image::imageops::fast_blur(&img, sigma.max(0.5))
    } else {
        img
    };
    let size = [img.width() as usize, img.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, img.as_raw())
}

/// The part of a `tex_size` image that covers `rect` without stretching.
pub fn cover_uv(tex_size: egui::Vec2, rect: egui::Rect) -> egui::Rect {
    let ta = tex_size.x / tex_size.y.max(1.0);
    let ra = rect.width() / rect.height().max(1.0);
    if ta > ra {
        let w = ra / ta;
        egui::Rect::from_min_max(egui::pos2((1.0 - w) / 2.0, 0.0), egui::pos2((1.0 + w) / 2.0, 1.0))
    } else {
        let h = ta / ra;
        egui::Rect::from_min_max(egui::pos2(0.0, (1.0 - h) / 2.0), egui::pos2(1.0, (1.0 + h) / 2.0))
    }
}
