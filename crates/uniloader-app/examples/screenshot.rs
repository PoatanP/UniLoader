//! Render UniLoader screens to PNG without a GPU or window, for design
//! review in CI or a sandbox:
//!   cargo run -p uniloader --no-default-features --example screenshot -- OUT_DIR
//! Uses sample instances in a temp folder; no network is needed.

use std::collections::HashMap;

use egui::epaint::{ClippedPrimitive, ImageData, Primitive, TextureId};
use egui::{Color32, Pos2};
use uniloader_core::catalog::{Hit, Source};
use uniloader_core::instance::{Instance, InstanceMeta, Library, ModEntry, ModSource, Origin};
use uniloader_core::loader::{Loader, LoaderKind};

const W: usize = 1280;
const H: usize = 800;

struct Tex {
    size: [usize; 2],
    px: Vec<Color32>,
}

fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "screenshots".into()));
    std::fs::create_dir_all(&out).unwrap();
    let tmp = std::env::temp_dir().join("uniloader-shots");
    let _ = std::fs::remove_dir_all(&tmp);
    std::env::set_var("XDG_DATA_HOME", tmp.join("data"));
    std::env::set_var("HOME", &tmp);
    let data = shot_data();
    seed(&tmp, data.as_ref());
    let hits = || data.as_ref().map_or_else(sample_hits, |d| d.storage.clone());

    for view in [
        "home",
        "library",
        "instance",
        "browse",
        "settings",
        "settings-java",
        "settings-resources",
        "library@light",
        "browse@light",
        "home@oled",
        "library@bg",
        "settings@bg",
        "home@grad",
        "settings@grad",
        "settings-themes",
        "settings@logo",
        "settings@logosimple",
        "instance@ocean",
        "home@gold",
        "browse@sunset",
    ] {
        let ctx = egui::Context::default();
        let mut app = uniloader_ui::app::App::new(&ctx);
        let base = match view.split_once('@') {
            Some((v, "bg" | "grad" | "logo" | "logosimple" | "ocean" | "sunset")) => v.to_string(),
            // Gold is shown on the OLED theme.
            Some((v, "gold")) => format!("{v}@oled"),
            _ => view.to_string(),
        };
        let base = base.as_str();
        app.demo(base, hits());
        if let Some(d) = &data {
            // Skip packs whose text needs fonts UniLoader doesn't bundle.
            let latin = |h: &&Hit| h.summary.chars().chain(h.title.chars()).all(|c| (c as u32) < 0x2000);
            app.demo_home_packs(d.packs.iter().filter(latin).take(6).cloned().collect());
        }
        if view.contains("@logo") {
            app.demo_logo_colors([0x3B, 0x82, 0xF6], [0x8B, 0x5C, 0xF6], view.ends_with("simple"));
        }
        if view.ends_with("@bg") {
            let colors = uniloader_ui::theme::Colors { accent: Some([0x8B, 0x5C, 0xF6]), ..Default::default() };
            app.demo_style(
                colors,
                Some(data.as_ref().and_then(|d| d.gallery.clone()).unwrap_or_else(make_backdrop)),
                12.0,
            );
        }
        if view.ends_with("@ocean") {
            let colors = uniloader_ui::theme::Colors {
                accent: Some([0x22, 0xD3, 0xEE]),
                accent2: Some([0x3B, 0x82, 0xF6]),
                tint: Some([0x0E, 0x3A, 0x5C]),
                tint2: Some([0x0B, 0x5E, 0x6B]),
            };
            app.demo_style(colors, None, 0.0);
            app.demo_logo_colors([0x22, 0xD3, 0xEE], [0x3B, 0x82, 0xF6], true);
        }
        if view.ends_with("@gold") {
            let colors = uniloader_ui::theme::Colors { accent: Some([0xE4, 0xA9, 0x00]), ..Default::default() };
            app.demo_style(colors, None, 0.0);
            app.demo_logo_colors([0xE4, 0xA9, 0x00], [0xFF, 0xFF, 0xFF], false);
        }
        if view.ends_with("@sunset") {
            let colors = uniloader_ui::theme::Colors {
                accent: Some([0xFF, 0x5D, 0xA2]),
                accent2: Some([0xFF, 0xA5, 0x3B]),
                tint: Some([0x5B, 0x21, 0xB6]),
                tint2: Some([0xD9, 0x2C, 0x8A]),
            };
            let bg = data.as_ref().and_then(|d| {
                ["cobblemon-fabric-gallery.webp", "better-mc-fabric-bmc2-gallery.webp"]
                    .iter()
                    .filter_map(|n| d.gallery.as_ref()?.parent().map(|p| p.join(n)))
                    .find(|p| p.exists())
            });
            app.demo_style(colors, Some(bg.unwrap_or_else(make_backdrop)), 6.0);
        }
        if view.ends_with("@grad") {
            let colors = uniloader_ui::theme::Colors {
                accent: Some([0xFF, 0x5D, 0xA2]),
                accent2: Some([0x8B, 0x5C, 0xF6]),
                tint: Some([0x2C, 0x4A, 0xD9]),
                tint2: Some([0xD9, 0x2C, 0x8A]),
            };
            app.demo_style(colors, None, 0.0);
        }
        let mut textures: HashMap<TextureId, Tex> = HashMap::new();
        let mut prims = Vec::new();
        let frames = if view.ends_with("@bg") || view.ends_with("@sunset") { 40 } else { 6 };
        for frame in 0..frames {
            // Give the icon loader threads time to finish.
            std::thread::sleep(std::time::Duration::from_millis(250));
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(W as f32, H as f32))),
                time: Some(frame as f64 * 0.5),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.draw(ui));
            for (id, deltas) in std::mem::take(&mut output.textures_delta.set) {
                for d in deltas {
                    let ImageData::Color(img) = &d.image;
                    match d.pos {
                        None => {
                            textures.insert(id, Tex { size: img.resolution(), px: img.pixels().to_vec() });
                        }
                        Some([x0, y0]) => {
                            let t = textures.get_mut(&id).unwrap();
                            for y in 0..img.resolution()[1] {
                                for x in 0..img.resolution()[0] {
                                    t.px[(y0 + y) * t.size[0] + x0 + x] = img.pixels()[y * img.resolution()[0] + x];
                                }
                            }
                        }
                    }
                }
            }
            prims = ctx.tessellate(output.shapes, output.pixels_per_point);
        }
        let img = raster(&prims, &textures);
        let path = out.join(format!("{}.png", view.replace('@', "-")));
        image::save_buffer(&path, &img, W as u32, H as u32, image::ExtendedColorType::Rgba8).unwrap();
        println!("wrote {}", path.display());
    }
}

fn raster(prims: &[ClippedPrimitive], textures: &HashMap<TextureId, Tex>) -> Vec<u8> {
    let bg = uniloader_ui::theme::CHROME();
    let mut fb = vec![[bg.r(), bg.g(), bg.b(), 255]; W * H];
    for p in prims {
        let Primitive::Mesh(mesh) = &p.primitive else { continue };
        let Some(tex) = textures.get(&mesh.texture_id) else { continue };
        let clip = p.clip_rect;
        for tri in mesh.indices.chunks_exact(3) {
            let v = [&mesh.vertices[tri[0] as usize], &mesh.vertices[tri[1] as usize], &mesh.vertices[tri[2] as usize]];
            let (a, b, c) = (v[0].pos, v[1].pos, v[2].pos);
            let area = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
            if area.abs() < 1e-6 {
                continue;
            }
            let minx = a.x.min(b.x).min(c.x).max(clip.min.x).max(0.0).floor() as i32;
            let maxx = a.x.max(b.x).max(c.x).min(clip.max.x).min(W as f32).ceil() as i32;
            let miny = a.y.min(b.y).min(c.y).max(clip.min.y).max(0.0).floor() as i32;
            let maxy = a.y.max(b.y).max(c.y).min(clip.max.y).min(H as f32).ceil() as i32;
            for y in miny..maxy {
                for x in minx..maxx {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = ((b.x - px) * (c.y - py) - (c.x - px) * (b.y - py)) / area;
                    let w1 = ((c.x - px) * (a.y - py) - (a.x - px) * (c.y - py)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                        continue;
                    }
                    let u = w0 * v[0].uv.x + w1 * v[1].uv.x + w2 * v[2].uv.x;
                    let vv = w0 * v[0].uv.y + w1 * v[1].uv.y + w2 * v[2].uv.y;
                    let tx = ((u * tex.size[0] as f32) as usize).min(tex.size[0] - 1);
                    let ty = ((vv * tex.size[1] as f32) as usize).min(tex.size[1] - 1);
                    let t = tex.px[ty * tex.size[0] + tx];
                    let mut src = [0f32; 4];
                    for (k, s) in src.iter_mut().enumerate() {
                        let vc = w0 * v[0].color[k] as f32 + w1 * v[1].color[k] as f32 + w2 * v[2].color[k] as f32;
                        *s = vc / 255.0 * t[k] as f32 / 255.0;
                    }
                    let d = &mut fb[y as usize * W + x as usize];
                    for k in 0..3 {
                        d[k] =
                            ((src[k] + d[k] as f32 / 255.0 * (1.0 - src[3])) * 255.0).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }
    fb.into_iter().flatten().collect()
}

fn seed(tmp: &std::path::Path, data: Option<&ShotData>) {
    let root = tmp.join("instances");
    let mut lib = Library::open(uniloader_core::paths::data_dir().join("library.json")).unwrap();
    let packs: [(&str, &str, LoaderKind, &str, Origin, usize); 6] = [
        (
            "All the Mods 9",
            "1.20.1",
            LoaderKind::Forge,
            "47.2.0",
            Origin::CurseForgePack { project_id: None, file_id: None, version: Some("0.2.58".into()) },
            7,
        ),
        (
            "Fabulously Optimized",
            "1.21.4",
            LoaderKind::Fabric,
            "0.16.9",
            Origin::ModrinthPack { project_id: None, version_id: None },
            5,
        ),
        (
            "Create: Above and Beyond",
            "1.16.5",
            LoaderKind::Forge,
            "36.2.39",
            Origin::CurseForgeInstance { original_path: tmp.into() },
            6,
        ),
        ("Survival with friends", "1.21.1", LoaderKind::NeoForge, "21.1.77", Origin::Created, 4),
        (
            "Better MC",
            "1.20.1",
            LoaderKind::Fabric,
            "0.15.11",
            Origin::CurseForgePack { project_id: None, file_id: None, version: None },
            3,
        ),
        ("Vanilla 1.21.4", "1.21.4", LoaderKind::Vanilla, "", Origin::Created, 0),
    ];
    let mods = [
        (
            "Applied Energistics 2",
            "appliedenergistics2-forge-15.0.15.jar",
            ModSource::CurseForge { project_id: 1, file_id: 1 },
            true,
        ),
        ("Create", "create-1.20.1-0.5.1.f.jar", ModSource::CurseForge { project_id: 2, file_id: 1 }, true),
        (
            "Embeddium",
            "embeddium-0.3.12+mc1.20.1.jar",
            ModSource::Modrinth { project_id: "a".into(), version_id: "b".into() },
            true,
        ),
        (
            "Just Enough Items",
            "jei-1.20.1-forge-15.2.0.27.jar",
            ModSource::CurseForge { project_id: 3, file_id: 1 },
            true,
        ),
        ("Mekanism", "Mekanism-1.20.1-10.4.5.19.jar", ModSource::CurseForge { project_id: 4, file_id: 1 }, true),
        (
            "Oculus",
            "oculus-mc1.20.1-1.6.9.jar",
            ModSource::Modrinth { project_id: "c".into(), version_id: "d".into() },
            false,
        ),
        ("my-tweaks.jar", "my-tweaks.jar", ModSource::Local, true),
    ];
    // With real data: real pack names and icons, and popular mods.
    let short = |t: &str| {
        let t = t.split(" [").next().unwrap_or(t);
        t.split(" - ").next().unwrap_or(t).trim().to_string()
    };
    let real_packs: Vec<(String, Option<String>)> =
        data.map(|d| d.packs.iter().map(|h| (short(&h.title), h.icon_url.clone())).collect()).unwrap_or_default();
    let real_mods: Vec<(String, String, Option<String>)> = data
        .map(|d| {
            d.mods.iter().map(|h| (h.title.clone(), format!("{}-mc{{MC}}.jar", h.slug), h.icon_url.clone())).collect()
        })
        .unwrap_or_default();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    for (n, (name, mc, kind, ver, origin, count)) in packs.into_iter().enumerate() {
        let (name, pack_icon) = match real_packs.get(n).filter(|_| n < 5) {
            Some((t, i)) => (t.clone(), i.clone()),
            None => (name.to_string(), None),
        };
        let name = name.as_str();
        // Real packs get their real loader and Minecraft version.
        let real = [
            ("1.21.4", LoaderKind::Fabric, "0.16.14"),
            ("1.20.1", LoaderKind::Forge, "47.3.0"),
            ("1.21.1", LoaderKind::Fabric, "0.16.14"),
            ("1.21.1", LoaderKind::Fabric, "0.16.14"),
            ("1.20.1", LoaderKind::Fabric, "0.15.11"),
        ];
        let (mc, kind, ver, origin) = match real.get(n).filter(|_| !real_packs.is_empty()) {
            Some(&(m, k, v)) => (m, k, v, Origin::ModrinthPack { project_id: None, version_id: None }),
            None => (mc, kind, ver, origin),
        };
        let dir = root.join(name.replace(':', ""));
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        let mut entries = Vec::new();
        if !real_mods.is_empty() {
            let count = [12, 9, 14, 6, 10, 0][n];
            for (k, (title, file, icon)) in real_mods.iter().skip(n * 2).take(count).enumerate() {
                let on = k % 7 != 5;
                let file = file.replace("{MC}", mc);
                let disk = if on { file.clone() } else { format!("{file}.disabled") };
                std::fs::write(dir.join("mods").join(disk), b"x").unwrap();
                entries.push(ModEntry {
                    file_name: file,
                    display_name: Some(title.clone()),
                    source: ModSource::Modrinth { project_id: title.clone(), version_id: "v".into() },
                    enabled: on,
                    icon_url: icon.clone(),
                });
            }
        }
        for (title, file, src, on) in mods.iter().take(if real_mods.is_empty() { count } else { 0 }).cloned() {
            let disk = if on { file.to_string() } else { format!("{file}.disabled") };
            std::fs::write(dir.join("mods").join(disk), b"x").unwrap();
            let display = (src != ModSource::Local).then(|| title.to_string());
            entries.push(ModEntry {
                file_name: file.into(),
                display_name: display,
                source: src,
                enabled: on,
                icon_url: src_is_known(title).then(|| make_icon(title)),
            });
        }
        let inst = Instance {
            dir: dir.clone(),
            meta: InstanceMeta {
                name: name.into(),
                minecraft_version: mc.into(),
                loader: Loader { kind, version: ver.into() },
                mods: entries,
                origin,
                memory_mb: (n == 0).then_some(8192),
                java_args: None,
                java_path: None,
                icon_url: pack_icon.clone().or_else(|| (n % 3 != 2).then(|| make_icon(name))),
                last_played: Some(now - [7200, 90_000, 260_000, 700_000, 1_400_000, 3_000_000][n]),
                play_time_secs: [52_000, 9_000, 130_000, 400, 7_200, 0][n],
            },
        };
        inst.save().unwrap();
        lib.add(dir);
    }
    lib.save().unwrap();
}

fn sample_hits() -> Vec<Hit> {
    let h = |source, title: &str, summary: &str, author: &str, downloads| Hit {
        source,
        id: title.to_lowercase(),
        slug: title.to_lowercase(),
        title: title.into(),
        summary: summary.into(),
        author: author.into(),
        downloads,
        icon_url: Some(make_icon(title)),
        page_url: String::new(),
        categories: ["storage", "utility", "decoration", "technology"][..2 + downloads as usize % 3]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        follows: downloads / 900,
        updated: format!("2026-12-{:02}T10:00:00Z", 1 + downloads % 15),
    };
    vec![
        h(
            Source::CurseForge,
            "Sophisticated Storage",
            "Fancy and functional storage containers",
            "P3pp3rF1y",
            48_200_000,
        ),
        h(
            Source::Modrinth,
            "Tom's Simple Storage",
            "Vanilla-style storage network with a terminal",
            "tom5454",
            31_000_000,
        ),
        h(
            Source::CurseForge,
            "Refined Storage",
            "Mass storage mod with networked crafting",
            "raoulvdberge",
            120_000_000,
        ),
        h(Source::CurseForge, "Iron Chests", "Bigger chests in many materials", "progwml6", 210_000_000),
        h(Source::Modrinth, "Expanded Storage", "Larger chests, barrels and shulker boxes", "Ellemes", 9_800_000),
        h(Source::CurseForge, "Functional Storage", "Drawers and compacting storage", "Buuz135", 22_400_000),
        h(Source::Modrinth, "Create: Storage", "Storage blocks that fit the Create style", "MrSterner", 1_200_000),
        h(Source::CurseForge, "Dank Storage", "Portable storage with huge stacks", "tfarecnim", 14_100_000),
    ]
}

/// Real Modrinth search results and icons, when `UNILOADER_SHOT_DATA`
/// points at a folder with mods.json, modpacks.json, storage.json and
/// icons/<slug>.* (see the README). Without it, sample data is used.
struct ShotData {
    mods: Vec<Hit>,
    packs: Vec<Hit>,
    storage: Vec<Hit>,
    gallery: Option<std::path::PathBuf>,
}

fn shot_data() -> Option<ShotData> {
    let dir = std::path::PathBuf::from(std::env::var_os("UNILOADER_SHOT_DATA")?);
    let icon = |slug: &str| {
        ["webp", "png", "gif", "jpg", "jpeg"]
            .iter()
            .map(|e| dir.join("icons").join(format!("{slug}.{e}")))
            .find(|p| p.exists())
            .map(|p| p.to_string_lossy().into_owned())
    };
    let load = |name: &str| -> Option<Vec<Hit>> {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join(name)).ok()?).ok()?;
        Some(
            v["hits"]
                .as_array()?
                .iter()
                .map(|h| {
                    let s = |k: &str| h[k].as_str().unwrap_or_default().to_string();
                    let slug = s("slug");
                    Hit {
                        source: Source::Modrinth,
                        id: s("project_id"),
                        icon_url: icon(&slug),
                        page_url: format!("https://modrinth.com/project/{slug}"),
                        slug,
                        title: s("title"),
                        summary: s("description"),
                        author: s("author"),
                        downloads: h["downloads"].as_u64().unwrap_or(0),
                        categories: h["display_categories"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|c| c.as_str().map(String::from)).collect())
                            .unwrap_or_default(),
                        follows: h["follows"].as_u64().unwrap_or(0),
                        updated: s("date_modified"),
                    }
                })
                .collect(),
        )
    };
    let gallery =
        ["fabulously-optimized-gallery.webp", "cobblemon-fabric-gallery.webp", "better-mc-fabric-bmc2-gallery.webp"]
            .iter()
            .map(|n| dir.join("icons").join(n))
            .find(|p| p.exists());
    Some(ShotData { mods: load("mods.json")?, packs: load("modpacks.json")?, storage: load("storage.json")?, gallery })
}

fn src_is_known(title: &str) -> bool {
    !title.ends_with(".jar")
}

/// A distinct sample icon per name: a two-color gradient with a simple shape.
fn make_icon(name: &str) -> String {
    let dir = std::env::temp_dir().join("uniloader-shots").join("icons");
    std::fs::create_dir_all(&dir).unwrap();
    let h = name.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    let hue = |k: u32| {
        let x = ((h >> k) & 0xff) as f32 / 255.0 * 6.0;
        let f = |o: f32| ((((x + o) % 6.0) - 3.0).abs() - 1.0).clamp(0.0, 1.0);
        [f(0.0), f(4.0), f(2.0)]
    };
    let (a, b) = (hue(0), hue(8));
    let shape = h % 3;
    let img = image::RgbaImage::from_fn(96, 96, |x, y| {
        let t = (x + y) as f32 / 190.0;
        let mut c = [0u8; 4];
        for i in 0..3 {
            c[i] = ((a[i] * (1.0 - t) + b[i] * t) * 200.0 + 30.0) as u8;
        }
        c[3] = 255;
        let (dx, dy) = (x as f32 - 48.0, y as f32 - 48.0);
        let inside = match shape {
            0 => dx * dx + dy * dy < 22.0 * 22.0,
            1 => dx.abs() + dy.abs() < 28.0,
            _ => dx.abs() < 20.0 && dy.abs() < 20.0,
        };
        if inside {
            c = [240, 242, 245, 255];
        }
        image::Rgba(c)
    });
    let path = dir.join(format!("{h:08x}.png"));
    img.save(&path).unwrap();
    path.to_string_lossy().into_owned()
}

/// A sample "photo" for the custom background: sky, hills and a sun.
fn make_backdrop() -> std::path::PathBuf {
    let path = std::env::temp_dir().join("uniloader-shots").join("backdrop.png");
    let img = image::RgbImage::from_fn(1600, 900, |x, y| {
        let (fx, fy) = (x as f32 / 1600.0, y as f32 / 900.0);
        let hill = 0.62 + 0.08 * (fx * 7.0).sin() + 0.04 * (fx * 17.0).cos();
        let sun = ((fx - 0.72).powi(2) + (fy - 0.3).powi(2) * 3.2).sqrt() < 0.09;
        if sun {
            image::Rgb([255, 214, 120])
        } else if fy > hill {
            image::Rgb([(30.0 + 40.0 * fx) as u8, (110.0 - 40.0 * fy) as u8, (60.0 + 30.0 * fx) as u8])
        } else {
            image::Rgb([(90.0 + 120.0 * fy) as u8, (60.0 + 80.0 * fy) as u8, (150.0 + 60.0 * fx) as u8])
        }
    });
    img.save(&path).unwrap();
    path
}
