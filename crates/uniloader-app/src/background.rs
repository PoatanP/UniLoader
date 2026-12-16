//! Custom app background: a picture, an animated GIF or an MP4 (H.264)
//! video. A worker thread decodes it, scales it down, blurs (and optionally
//! inverts) it and hands frames to the UI, which shows them behind
//! everything else.
//!
//! Animations play against the clock: every frame carries its time, the UI
//! shows whichever frame is due, and the worker skips the expensive work for
//! frames that are already late, so a slow PC drops frames instead of
//! playing in slow motion.

use std::io::BufReader;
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

/// How the frames are processed. Changing it restarts the worker.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub blur: f32,
    pub invert: bool,
}

/// The playback clock, shared by the UI and the worker so both agree on
/// which frame is due. It can be paused (window not focused) and re-syncs
/// when playback falls far behind, so it never gets stuck skipping frames.
#[derive(Default)]
struct Clock {
    /// Wall-clock instant that corresponds to playback time zero.
    anchor: Option<Instant>,
    /// Set while paused: the playback time we stopped at.
    paused_at: Option<Duration>,
}

/// Further behind than this, playback jumps to the frame at hand instead of
/// trying to catch up.
const RESYNC: Duration = Duration::from_millis(400);

impl Clock {
    /// Playback time now, starting the clock at `pts` if it hasn't started.
    fn time(&mut self, now: Instant, pts: Duration) -> Duration {
        if let Some(p) = self.paused_at {
            return p;
        }
        let anchor = *self.anchor.get_or_insert_with(|| now.checked_sub(pts).unwrap_or(now));
        now.saturating_duration_since(anchor)
    }

    fn resync(&mut self, now: Instant, pts: Duration) {
        self.anchor = Some(now.checked_sub(pts).unwrap_or(now));
    }
}

type SharedClock = Arc<std::sync::Mutex<Clock>>;

fn lock(c: &SharedClock) -> std::sync::MutexGuard<'_, Clock> {
    c.lock().unwrap_or_else(|e| e.into_inner())
}

enum Msg {
    /// A frame and the time (since the start of playback) it is due.
    Frame(ColorImage, Duration),
    /// A picture that never changes.
    Still(ColorImage),
    Error(String),
}

pub struct Background {
    path: PathBuf,
    look: Look,
    rx: Receiver<Msg>,
    stop: Arc<AtomicBool>,
    tex: Option<TextureHandle>,
    next: Option<(ColorImage, Duration)>,
    clock: SharedClock,
    shown: Duration,
    /// Frames put on screen so far (for diagnostics).
    pub frames_shown: u64,
    pub error: Option<String>,
}

impl Background {
    pub fn start(ctx: &egui::Context, path: &Path, look: Look) -> Self {
        Self::start_at(ctx, path, look, Duration::ZERO)
    }

    fn start_at(ctx: &egui::Context, path: &Path, look: Look, at: Duration) -> Self {
        let (tx, rx) = sync_channel(4);
        let stop = Arc::new(AtomicBool::new(false));
        let clock = SharedClock::default();
        let (p, s, c, k) = (path.to_path_buf(), stop.clone(), ctx.clone(), clock.clone());
        std::thread::Builder::new()
            .name("background".into())
            .spawn(move || {
                let w = Worker { look, tx: &tx, stop: &s, ctx: &c, clock: k, start_at: at };
                if let Err(e) = w.run(&p) {
                    let _ = tx.send(Msg::Error(e));
                    c.request_repaint();
                }
            })
            .expect("spawn background thread");
        Self {
            path: path.to_path_buf(),
            look,
            rx,
            stop,
            tex: None,
            next: None,
            clock,
            shown: Duration::ZERO,
            frames_shown: 0,
            error: None,
        }
    }

    /// Switch to another file or look. For the same video, playback carries
    /// on from where it was, and the current frame stays up until the new
    /// one is ready.
    pub fn retarget(&mut self, ctx: &egui::Context, path: &Path, look: Look) {
        let at = if path == self.path { self.shown } else { Duration::ZERO };
        let tex = self.tex.take();
        *self = Self::start_at(ctx, path, look, at);
        self.tex = tex;
    }

    /// Pause or resume an animation (UniLoader pauses it while it isn't the
    /// focused window). Resuming carries on from the same frame.
    pub fn set_paused(&mut self, paused: bool) {
        let now = Instant::now();
        let mut c = lock(&self.clock);
        match (paused, c.paused_at) {
            (true, None) => {
                if let Some(anchor) = c.anchor {
                    c.paused_at = Some(now.saturating_duration_since(anchor));
                }
            }
            (false, Some(at)) => {
                c.paused_at = None;
                c.anchor = Some(now.checked_sub(at).unwrap_or(now));
            }
            _ => {}
        }
    }

    pub fn is(&self, path: &Path, look: Look) -> bool {
        self.path == path && self.look == look
    }

    /// The frame to show now.
    pub fn texture(&mut self, ctx: &egui::Context) -> Option<&TextureHandle> {
        let now = Instant::now();
        let mut latest: Option<ColorImage> = None;
        loop {
            if self.next.is_none() {
                match self.rx.try_recv() {
                    Ok(Msg::Frame(img, pts)) => self.next = Some((img, pts)),
                    Ok(Msg::Still(img)) => {
                        latest = Some(img);
                        continue;
                    }
                    Ok(Msg::Error(e)) => {
                        self.error = Some(e);
                        break;
                    }
                    Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
                }
            }
            let Some((_, pts)) = &self.next else { break };
            let pts = *pts;
            let mut clock = lock(&self.clock);
            if clock.paused_at.is_some() {
                break;
            }
            let t = clock.time(now, pts);
            if pts > t {
                break;
            }
            if t - pts > RESYNC {
                // Far behind (e.g. the PC was busy): carry on from this frame.
                clock.resync(now, pts);
            }
            drop(clock);
            // Due (or late): take it, and keep going in case later ones are due too.
            let (img, pts) = self.next.take().expect("checked");
            self.shown = pts;
            latest = Some(img);
        }
        if let Some(img) = latest {
            self.frames_shown += 1;
            match &mut self.tex {
                Some(t) => t.set(img, TextureOptions::LINEAR),
                None => self.tex = Some(ctx.load_texture("uniloader-background", img, TextureOptions::LINEAR)),
            }
        }
        let clock = lock(&self.clock);
        if clock.paused_at.is_none() && self.error.is_none() {
            match (&self.next, clock.anchor) {
                (Some((_, pts)), Some(anchor)) => {
                    ctx.request_repaint_after((anchor + *pts).saturating_duration_since(now))
                }
                // Waiting on the worker (first frame, or it's behind).
                _ if self.tex.is_none() || clock.anchor.is_some() => {
                    ctx.request_repaint_after(Duration::from_millis(15))
                }
                _ => {}
            }
        }
        drop(clock);
        self.tex.as_ref()
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Unblock a worker waiting on a full channel.
        while self.rx.try_recv().is_ok() {}
    }
}

fn ext(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

struct Worker<'a> {
    look: Look,
    tx: &'a SyncSender<Msg>,
    stop: &'a AtomicBool,
    ctx: &'a egui::Context,
    clock: SharedClock,
    /// Skip ahead to here (resuming after a settings change).
    start_at: Duration,
}

/// What to do with a decoded frame.
enum Plan {
    Show,
    Skip,
    Stop,
}

impl Worker<'_> {
    fn run(mut self, path: &Path) -> Result<(), String> {
        let e = ext(path);
        if ANIM_EXTS.contains(&e.as_str()) {
            self.start_at = Duration::ZERO;
            self.run_gif(path)
        } else if VIDEO_EXTS.contains(&e.as_str()) {
            self.run_mp4(path)
        } else {
            let img = image::open(path).map_err(|e| format!("Couldn't open the background picture: {e}"))?;
            let img = prepare(img.into_rgba8(), 1920, self.look);
            let _ = self.tx.send(Msg::Still(img));
            self.ctx.request_repaint();
            Ok(())
        }
    }

    /// Decide whether a frame due at `pts` is worth converting.
    fn plan(&mut self, pts: Duration) -> Plan {
        if self.stop.load(Ordering::Relaxed) {
            return Plan::Stop;
        }
        if pts < self.start_at {
            return Plan::Skip;
        }
        let now = Instant::now();
        let mut clock = lock(&self.clock);
        let t = clock.time(now, pts);
        if clock.paused_at.is_some() || pts + Duration::from_millis(70) >= t {
            return Plan::Show;
        }
        if t - pts > RESYNC {
            // Decoding can't keep up (very large video, busy PC): show this
            // frame and carry on from it rather than skipping forever.
            clock.resync(now, pts);
            return Plan::Show;
        }
        // A little late: the UI would skip it anyway.
        Plan::Skip
    }

    fn send(&self, img: ColorImage, pts: Duration) -> bool {
        let ok = self.tx.send(Msg::Frame(img, pts)).is_ok() && !self.stop.load(Ordering::Relaxed);
        self.ctx.request_repaint();
        ok
    }

    fn run_gif(mut self, path: &Path) -> Result<(), String> {
        use image::AnimationDecoder;
        let mut pts = Duration::ZERO;
        loop {
            let file = std::fs::File::open(path).map_err(|e| format!("Couldn't open the GIF: {e}"))?;
            let dec = image::codecs::gif::GifDecoder::new(BufReader::new(file))
                .map_err(|e| format!("Couldn't read the GIF: {e}"))?;
            let mut frames = dec.into_frames().peekable();
            let first = frames.next().transpose().map_err(|e| format!("Couldn't read the GIF: {e}"))?;
            let Some(first) = first else { return Err("The GIF has no frames.".into()) };
            if frames.peek().is_none() {
                // A single-frame GIF is just a picture.
                let _ = self.tx.send(Msg::Still(prepare(first.into_buffer(), 1920, self.look)));
                self.ctx.request_repaint();
                return Ok(());
            }
            for frame in std::iter::once(Ok(first)).chain(frames) {
                let frame = frame.map_err(|e| format!("Couldn't read the GIF: {e}"))?;
                let (num, den) = frame.delay().numer_denom_ms();
                let delay = Duration::from_secs_f64((num as f64 / den.max(1) as f64).max(20.0) / 1000.0);
                match self.plan(pts) {
                    Plan::Stop => return Ok(()),
                    Plan::Skip => {}
                    Plan::Show => {
                        if !self.send(prepare(frame.into_buffer(), 1280, self.look), pts) {
                            return Ok(());
                        }
                    }
                }
                pts += delay;
            }
        }
    }

    fn run_mp4(mut self, path: &Path) -> Result<(), String> {
        let bad = |e: &dyn std::fmt::Display| format!("Couldn't play the video: {e}");
        let mut offset = Duration::ZERO;
        let mut first_loop = true;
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
            if first_loop {
                // Resuming after a settings change: wrap into the clip's length.
                let len = track.duration().as_nanos();
                if len > 0 {
                    self.start_at = Duration::from_nanos((self.start_at.as_nanos() % len) as u64);
                }
            }
            let mut conv = Avcc::for_track(track).ok_or("The video is missing its H.264 setup data.")?;
            let new_decoder = || {
                openh264::decoder::Decoder::with_api_config(
                    openh264::OpenH264API::from_source(),
                    openh264::decoder::DecoderConfig::new().flush_after_decode(openh264::decoder::Flush::NoFlush),
                )
                .map_err(|e| bad(&e))
            };
            let mut dec = new_decoder()?;
            let mut errors = 0;
            let mut packet = Vec::new();
            let mut t = 0u64;
            let mut decoded = 0;
            for i in 1..=samples {
                let Ok(Some(sample)) = mp4.read_sample(id, i) else { continue };
                let pts = offset + Duration::from_secs_f64(t as f64 / timescale);
                t += sample.duration as u64;
                conv.convert(&sample.bytes, &mut packet);
                // Every packet must be decoded (later frames depend on it),
                // but late frames skip conversion, scaling and blur.
                let yuv = match dec.decode(&packet) {
                    Ok(Some(yuv)) => {
                        errors = 0;
                        yuv
                    }
                    Ok(None) => continue,
                    Err(_) => {
                        // A damaged stretch: start a fresh decoder, which picks
                        // up again at the next keyframe.
                        errors += 1;
                        if errors == 8 {
                            dec = new_decoder()?;
                        }
                        continue;
                    }
                };
                decoded += 1;
                match self.plan(pts) {
                    Plan::Stop => return Ok(()),
                    Plan::Skip => continue,
                    Plan::Show => {}
                }
                // Convert straight to the small size we need, instead of a
                // full-size RGBA frame that would only be scaled down again.
                let (w, h) = {
                    use openh264::formats::YUVSource;
                    yuv.dimensions()
                };
                let k = (w.max(h) as u32).div_ceil(target_size(960, self.look)).max(1) as usize;
                let img = yuv_to_rgba(&yuv, k);
                if !self.send(prepare(img, 960, self.look), pts) {
                    return Ok(());
                }
            }
            if decoded == 0 {
                return Err("UniLoader can't decode this video. Use an 8-bit H.264 MP4 (most MP4s are).".into());
            }
            // Times keep counting up across loops, so the clock stays valid.
            offset += Duration::from_secs_f64(t as f64 / timescale);
            first_loop = false;
            self.start_at = Duration::ZERO;
        }
    }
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

/// Scale down, blur and invert. `blur` is in pixels at a 1280-wide window,
/// so it looks the same whatever the file's size. Blurred frames are made
/// smaller first: a blurred picture loses nothing at low resolution, and
/// the GPU scales it back up smoothly, which keeps video cheap.
fn target_size(max: u32, look: Look) -> u32 {
    let shrink = if look.blur > 0.3 { 1.0 + look.blur / 6.0 } else { 1.0 };
    ((max as f32 / shrink) as u32).max(160)
}

/// YUV 4:2:0 to RGBA, shrinking by `k` in both directions on the way
/// (averaging a few luma samples per output pixel). BT.601 limited range.
fn yuv_to_rgba(yuv: &impl openh264::formats::YUVSource, k: usize) -> RgbaImage {
    let (w, h) = yuv.dimensions();
    let (ys, us, vs) = yuv.strides();
    let (yp, up, vp) = (yuv.y(), yuv.u(), yuv.v());
    let (ow, oh) = ((w / k).max(1), (h / k).max(1));
    // Second sample offset inside each k×k block (0 when not shrinking).
    let half = k / 2;
    let mut out = Vec::with_capacity(ow * oh * 4);
    for oy in 0..oh {
        let y0 = oy * k;
        let y1 = (y0 + half).min(h - 1);
        for ox in 0..ow {
            let x0 = ox * k;
            let x1 = (x0 + half).min(w - 1);
            let l =
                (yp[y0 * ys + x0] as i32 + yp[y0 * ys + x1] as i32 + yp[y1 * ys + x0] as i32 + yp[y1 * ys + x1] as i32)
                    / 4;
            let (cx, cy) = ((x0 + half / 2) / 2, (y0 + half / 2) / 2);
            let u = up[cy * us + cx] as i32 - 128;
            let v = vp[cy * vs + cx] as i32 - 128;
            let c = 298 * (l - 16);
            let r = (c + 409 * v + 128) >> 8;
            let g = (c - 100 * u - 208 * v + 128) >> 8;
            let b = (c + 516 * u + 128) >> 8;
            out.extend([r.clamp(0, 255) as u8, g.clamp(0, 255) as u8, b.clamp(0, 255) as u8, 255]);
        }
    }
    RgbaImage::from_raw(ow as u32, oh as u32, out).expect("sized above")
}

fn prepare(img: RgbaImage, max: u32, look: Look) -> ColorImage {
    let (w, h) = img.dimensions();
    let target = target_size(max, look);
    let scale = (target as f32 / w.max(h) as f32).min(1.0);
    let mut img = if scale < 1.0 {
        let (nw, nh) = ((w as f32 * scale).round().max(1.0) as u32, (h as f32 * scale).round().max(1.0) as u32);
        // Box-filter downscale: fast and good enough for a backdrop.
        image::imageops::thumbnail(&img, nw, nh)
    } else {
        img
    };
    if look.blur > 0.3 {
        let sigma = look.blur * img.width() as f32 / 1280.0;
        img = image::imageops::fast_blur(&img, sigma.max(0.5));
    }
    if look.invert {
        for p in img.pixels_mut() {
            p.0 = [255 - p.0[0], 255 - p.0[1], 255 - p.0[2], p.0[3]];
        }
    }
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
