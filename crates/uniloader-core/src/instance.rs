//! UniLoader instances. An instance is a folder that is also the game directory
//! (mods/, config/, saves/ ...) plus a `uniloader.json` metadata file.
//! Imported CurseForge instances are adopted in place: UniLoader only adds its
//! own `uniloader.json` and never moves or deletes the user's files.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{read_json, write_json, IoCtx, Result};
use crate::loader::Loader;

pub const META_FILE: &str = "uniloader.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ModSource {
    CurseForge {
        project_id: u64,
        file_id: u64,
    },
    Modrinth {
        project_id: String,
        version_id: String,
    },
    /// A jar UniLoader can't tie to a project (yet). Fingerprint lookup may fix this.
    Local,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModEntry {
    /// File name inside `mods/` without any `.disabled` suffix.
    pub file_name: String,
    #[serde(default)]
    pub display_name: Option<String>,
    pub source: ModSource,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
}

fn yes() -> bool {
    true
}

impl ModEntry {
    pub fn title(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.file_name)
    }
}

/// Where an instance came from, so packs can be updated later.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Origin {
    Created,
    CurseForgeInstance { original_path: PathBuf },
    CurseForgePack { project_id: Option<u64>, file_id: Option<u64>, version: Option<String> },
    ModrinthPack { project_id: Option<String>, version_id: Option<String> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceMeta {
    pub name: String,
    pub minecraft_version: String,
    pub loader: Loader,
    #[serde(default)]
    pub mods: Vec<ModEntry>,
    pub origin: Origin,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub java_args: Option<String>,
    #[serde(default)]
    pub java_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    /// Unix seconds of the last launch from UniLoader.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_played: Option<u64>,
    /// Total seconds played through UniLoader (plus any imported time).
    #[serde(default)]
    pub play_time_secs: u64,
}

#[derive(Debug, Clone)]
pub struct Instance {
    pub dir: PathBuf,
    pub meta: InstanceMeta,
}

impl Instance {
    /// Make a new, empty instance folder under `root`.
    pub fn create(root: &Path, name: &str, minecraft_version: &str, loader: Loader) -> Result<Self> {
        let dir = crate::catalog::unique_dir(root, name);
        std::fs::create_dir_all(dir.join("mods")).at(&dir)?;
        let inst = Instance {
            dir,
            meta: InstanceMeta {
                name: name.trim().to_string(),
                minecraft_version: minecraft_version.trim().to_string(),
                loader,
                mods: Vec::new(),
                origin: Origin::Created,
                memory_mb: None,
                java_args: None,
                java_path: None,
                icon_url: None,
                last_played: None,
                play_time_secs: 0,
            },
        };
        inst.save()?;
        Ok(inst)
    }

    pub fn load(dir: &Path) -> Result<Self> {
        let meta = read_json(&dir.join(META_FILE))?;
        Ok(Self { dir: dir.to_path_buf(), meta })
    }

    pub fn save(&self) -> Result<()> {
        write_json(&self.dir.join(META_FILE), &self.meta)
    }

    pub fn mods_dir(&self) -> PathBuf {
        self.dir.join("mods")
    }

    /// Bring the mod list in line with what is actually in `mods/`:
    /// jars added by hand become `Local` entries, deleted jars are dropped,
    /// and `.disabled` files are marked disabled.
    pub fn sync_mods_folder(&mut self) -> Result<bool> {
        let dir = self.mods_dir();
        if !dir.is_dir() {
            let changed = !self.meta.mods.is_empty();
            self.meta.mods.clear();
            return Ok(changed);
        }
        let mut on_disk: Vec<(String, bool)> = Vec::new();
        for entry in std::fs::read_dir(&dir).at(&dir)? {
            let entry = entry.at(&dir)?;
            if !entry.file_type().at(entry.path())?.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(base) = name.strip_suffix(".disabled") {
                if base.ends_with(".jar") || base.ends_with(".zip") {
                    on_disk.push((base.to_string(), false));
                }
            } else if name.ends_with(".jar") || name.ends_with(".zip") {
                on_disk.push((name, true));
            }
        }
        let disk_names: HashSet<&str> = on_disk.iter().map(|(n, _)| n.as_str()).collect();
        let before = self.meta.mods.len();
        self.meta.mods.retain(|m| disk_names.contains(m.file_name.as_str()));
        let mut changed = before != self.meta.mods.len();
        for (name, enabled) in on_disk {
            match self.meta.mods.iter_mut().find(|m| m.file_name == name) {
                Some(m) if m.enabled != enabled => {
                    m.enabled = enabled;
                    changed = true;
                }
                Some(_) => {}
                None => {
                    self.meta.mods.push(ModEntry {
                        file_name: name,
                        display_name: None,
                        source: ModSource::Local,
                        enabled,
                        icon_url: None,
                    });
                    changed = true;
                }
            }
        }
        self.meta.mods.sort_by_key(|m| m.title().to_lowercase());
        Ok(changed)
    }

    /// Enable or disable a mod by renaming it to/from `*.disabled`
    /// (the same convention CurseForge and most launchers use).
    pub fn set_mod_enabled(&mut self, file_name: &str, enabled: bool) -> Result<()> {
        let dir = self.mods_dir();
        let on = dir.join(file_name);
        let off = dir.join(format!("{file_name}.disabled"));
        let (from, to) = if enabled { (&off, &on) } else { (&on, &off) };
        if from.exists() {
            std::fs::rename(from, to).at(from)?;
        }
        if let Some(m) = self.meta.mods.iter_mut().find(|m| m.file_name == file_name) {
            m.enabled = enabled;
        }
        self.save()
    }
}

/// The list of instance folders UniLoader knows about. Stored separately from the
/// instances so adopted CurseForge folders can stay where they are.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Library {
    pub instance_dirs: Vec<PathBuf>,
    #[serde(default)]
    pub curseforge_api_key: Option<String>,
    /// The user's own Azure app (client) id for Microsoft sign-in. None
    /// uses UniLoader's built-in id.
    #[serde(default)]
    pub msa_client_id: Option<String>,
    /// Instances copied in from another app: original folder -> UniLoader's copy.
    #[serde(default)]
    pub imported_from: std::collections::BTreeMap<PathBuf, PathBuf>,
    #[serde(default)]
    pub default_memory_mb: Option<u32>,
    #[serde(default)]
    pub prefs: Prefs,
    #[serde(skip)]
    path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    Oled,
}

/// Which logo UniLoader shows (window, taskbar and in the app).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogoStyle {
    /// The full-color anvil logo.
    #[default]
    Complex,
    /// The one-color version, drawn in the accent color.
    Simple,
    /// The user's own picture.
    Custom,
}

/// Custom colors for the two parts of the bundled logo. `None` keeps the
/// default (the original colors on the complex logo, the accent on the
/// simple one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LogoColors {
    pub anvil: Option<[u8; 3]>,
    pub rings: Option<[u8; 3]>,
}

/// App settings that aren't tied to one instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub theme: Theme,
    /// "home" or "library".
    pub default_page: String,
    pub minimize_on_launch: bool,
    pub show_play_time: bool,
    /// Java to use per major version (8, 17, 21, 25...), instead of the
    /// runtime UniLoader downloads from Mojang.
    pub java_paths: std::collections::BTreeMap<u32, PathBuf>,
    pub max_concurrent_downloads: u32,
    /// Default game window size; None leaves it to Minecraft.
    pub window_width: Option<u32>,
    pub window_height: Option<u32>,
    pub fullscreen: bool,
    /// JVM arguments added to every instance that doesn't set its own.
    pub default_java_args: String,
    /// Reuse libraries, assets and Java already downloaded by other launchers.
    pub reuse_other_launchers: bool,
    /// Accent color replacing the default green.
    pub accent: Option<[u8; 3]>,
    /// Second accent color: makes the accent a gradient.
    pub accent2: Option<[u8; 3]>,
    /// Color mixed into the app's surfaces.
    pub tint: Option<[u8; 3]>,
    /// Second tint color: a gradient wash behind the app.
    pub tint2: Option<[u8; 3]>,
    /// Picture, GIF or video shown behind the app.
    pub background: Option<PathBuf>,
    /// 0..1: how strongly the background shows.
    pub background_opacity: f32,
    /// Blur radius in pixels.
    pub background_blur: f32,
    /// Show the background with its colors inverted.
    pub background_invert: bool,
    pub logo: LogoStyle,
    /// UniLoader's copy of the user's own logo.
    pub custom_logo: Option<PathBuf>,
    pub logo_colors: LogoColors,
    /// Looks the user saved in Settings > Themes.
    pub saved_themes: Vec<SavedTheme>,
}

/// Everything about how UniLoader looks. A saved theme is one of these.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VisualStyle {
    pub theme: Theme,
    pub accent: Option<[u8; 3]>,
    pub accent2: Option<[u8; 3]>,
    pub tint: Option<[u8; 3]>,
    pub tint2: Option<[u8; 3]>,
    pub background: Option<PathBuf>,
    pub background_opacity: f32,
    pub background_blur: f32,
    pub background_invert: bool,
    pub logo: LogoStyle,
    pub custom_logo: Option<PathBuf>,
    pub logo_colors: LogoColors,
}

impl Default for VisualStyle {
    fn default() -> Self {
        Prefs::default().visual()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedTheme {
    pub id: u64,
    pub name: String,
    pub style: VisualStyle,
}

impl Prefs {
    /// The current look, as a theme would save it.
    pub fn visual(&self) -> VisualStyle {
        VisualStyle {
            theme: self.theme,
            accent: self.accent,
            accent2: self.accent2,
            tint: self.tint,
            tint2: self.tint2,
            background: self.background.clone(),
            background_opacity: self.background_opacity,
            background_blur: self.background_blur,
            background_invert: self.background_invert,
            logo: self.logo,
            custom_logo: self.custom_logo.clone(),
            logo_colors: self.logo_colors,
        }
    }

    /// Switch to a saved look. Settings that aren't visual stay as they are.
    pub fn apply_visual(&mut self, s: &VisualStyle) {
        self.theme = s.theme;
        self.accent = s.accent;
        self.accent2 = s.accent2;
        self.tint = s.tint;
        self.tint2 = s.tint2;
        self.background = s.background.clone();
        self.background_opacity = s.background_opacity;
        self.background_blur = s.background_blur;
        self.background_invert = s.background_invert;
        self.logo = s.logo;
        self.custom_logo = s.custom_logo.clone();
        self.logo_colors = s.logo_colors;
    }

    /// The saved theme that matches the current look, if any.
    pub fn active_theme(&self) -> Option<u64> {
        let now = self.visual();
        self.saved_themes.iter().find(|t| t.style == now).map(|t| t.id)
    }

    /// A theme id no saved theme uses yet.
    pub fn next_theme_id(&self) -> u64 {
        self.saved_themes.iter().map(|t| t.id + 1).max().unwrap_or(1)
    }
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            default_page: "home".into(),
            minimize_on_launch: false,
            show_play_time: true,
            java_paths: Default::default(),
            max_concurrent_downloads: 10,
            window_width: None,
            window_height: None,
            fullscreen: false,
            default_java_args: String::new(),
            reuse_other_launchers: true,
            accent: None,
            accent2: None,
            tint: None,
            tint2: None,
            background: None,
            background_opacity: 0.7,
            background_blur: 0.0,
            background_invert: false,
            logo: LogoStyle::Complex,
            custom_logo: None,
            logo_colors: LogoColors::default(),
            saved_themes: Vec::new(),
        }
    }
}

impl Library {
    /// The Azure app id to sign in with: the user's own, or UniLoader's.
    pub fn client_id(&self) -> String {
        self.msa_client_id
            .as_deref()
            .map(str::trim)
            .filter(|c| is_app_id(c))
            .unwrap_or(crate::launch::auth::DEFAULT_CLIENT_ID)
            .to_string()
    }

    pub fn open(path: PathBuf) -> Result<Self> {
        let mut lib: Library = if path.exists() { read_json(&path)? } else { Library::default() };
        lib.path = path;
        Ok(lib)
    }

    pub fn open_default() -> Result<Self> {
        let dir = crate::paths::data_dir();
        std::fs::create_dir_all(&dir).at(&dir)?;
        let path = dir.join("library.json");
        match Self::open(path.clone()) {
            Ok(lib) => Ok(lib),
            Err(e) => {
                // An unreadable file must not leave the library without a
                // path, or nothing (like the CurseForge key) could be saved.
                // Keep the bad file for inspection and start fresh.
                let _ = std::fs::rename(&path, path.with_extension("json.broken"));
                let lib = Library { path, ..Default::default() };
                lib.save()?;
                eprintln!("library.json was unreadable ({e}); started a new one");
                Ok(lib)
            }
        }
    }

    pub fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).at(parent)?;
        }
        write_json(&self.path, self)
    }

    pub fn add(&mut self, dir: PathBuf) -> bool {
        if self.instance_dirs.iter().any(|d| d == &dir) {
            return false;
        }
        self.instance_dirs.push(dir);
        true
    }

    /// Forget an instance. Never touches its files.
    pub fn forget(&mut self, dir: &Path) {
        self.instance_dirs.retain(|d| d != dir);
    }

    /// Load every known instance; folders that fail to load are reported
    /// alongside the error instead of being dropped silently.
    pub fn load_all(&self) -> (Vec<Instance>, Vec<(PathBuf, crate::Error)>) {
        let mut ok = Vec::new();
        let mut bad = Vec::new();
        for d in &self.instance_dirs {
            match Instance::load(d) {
                Ok(i) => ok.push(i),
                Err(e) => bad.push((d.clone(), e)),
            }
        }
        ok.sort_by_key(|i| i.meta.name.to_lowercase());
        (ok, bad)
    }
}

#[cfg(test)]
mod theme_tests {
    use super::*;

    #[test]
    fn saved_theme_round_trips_every_visual_setting() {
        let mut p = Prefs {
            theme: Theme::Oled,
            accent: Some([1, 2, 3]),
            accent2: Some([4, 5, 6]),
            tint: Some([7, 8, 9]),
            tint2: Some([10, 11, 12]),
            background: Some("C:/bg.mp4".into()),
            background_opacity: 0.4,
            background_blur: 6.0,
            background_invert: true,
            logo: LogoStyle::Simple,
            custom_logo: Some("logo.png".into()),
            logo_colors: LogoColors { anvil: Some([0, 0, 255]), rings: Some([128, 0, 255]) },
            ..Prefs::default()
        };
        let saved = p.visual();
        p.saved_themes.push(SavedTheme { id: p.next_theme_id(), name: "Night".into(), style: saved.clone() });
        assert_eq!(p.active_theme(), Some(1));

        p.apply_visual(&VisualStyle::default());
        p.show_play_time = false;
        assert_eq!(p.active_theme(), None);
        assert_eq!(p.background, None);

        p.apply_visual(&saved);
        assert_eq!(p.visual(), saved);
        assert!(!p.show_play_time, "non-visual settings are left alone");

        let json = serde_json::to_string(&p).unwrap();
        let back: Prefs = serde_json::from_str(&json).unwrap();
        assert_eq!(back.saved_themes, p.saved_themes);
        assert_eq!(back.next_theme_id(), 2);
    }
}

/// An Azure application (client) id: a GUID like
/// `cb1f9fae-2719-45a7-a232-88dd8010cf59`. Anything else (an email, a name)
/// is ignored so a mistyped override can't break sign-in.
pub fn is_app_id(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5
        && parts.iter().zip([8, 4, 4, 4, 12]).all(|(p, n)| p.len() == n && p.chars().all(|c| c.is_ascii_hexdigit()))
}

#[cfg(test)]
mod app_id_tests {
    #[test]
    fn only_guids_count_as_app_ids() {
        assert!(super::is_app_id("cb1f9fae-2719-45a7-a232-88dd8010cf59"));
        assert!(!super::is_app_id("someone@gmail.com"));
        assert!(!super::is_app_id(""));
    }
}

/// Folders not worth copying when importing an instance from another app.
const SKIP_ON_COPY: &[&str] = &["logs", "crash-reports", ".cache", "debug"];

/// Copy another app's instance folder into UniLoader's own instances folder,
/// so it keeps working even if that app deletes or moves its files.
/// `progress(done, total)` counts bytes. Returns the new folder.
pub fn copy_instance_folder(src: &Path, name: &str, progress: &dyn Fn(u64, u64)) -> Result<PathBuf> {
    let root = crate::paths::default_instances_dir();
    std::fs::create_dir_all(&root).at(&root)?;
    let base: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || " -_.()".contains(c) { c } else { '_' })
        .collect::<String>()
        .trim()
        .trim_end_matches('.')
        .to_string();
    let base = if base.is_empty() { "Imported".to_string() } else { base };
    let mut dest = root.join(&base);
    let mut n = 2;
    while dest.exists() {
        dest = root.join(format!("{base} ({n})"));
        n += 1;
    }
    let skip = |e: &walkdir::DirEntry| {
        e.depth() == 1 && e.file_type().is_dir() && SKIP_ON_COPY.iter().any(|s| e.file_name() == *s)
    };
    let files: Vec<walkdir::DirEntry> = walkdir::WalkDir::new(src)
        .into_iter()
        .filter_entry(|e| !skip(e))
        .filter_map(|e| e.ok())
        .collect();
    let total: u64 = files.iter().filter(|e| e.file_type().is_file()).filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum();
    let mut done = 0u64;
    let result = (|| -> Result<()> {
        for e in &files {
            let rel = e.path().strip_prefix(src).unwrap_or(e.path());
            let to = dest.join(rel);
            if e.file_type().is_dir() {
                std::fs::create_dir_all(&to).at(&to)?;
            } else if e.file_type().is_file() {
                if let Some(parent) = to.parent() {
                    std::fs::create_dir_all(parent).at(parent)?;
                }
                done += std::fs::copy(e.path(), &to).at(&to)?;
                progress(done, total);
            }
        }
        Ok(())
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_dir_all(&dest);
        return Err(e);
    }
    Ok(dest)
}

#[cfg(test)]
mod copy_tests {
    #[test]
    fn copies_everything_but_logs() {
        let src = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(src.path().join("mods")).unwrap();
        std::fs::create_dir_all(src.path().join("logs")).unwrap();
        std::fs::write(src.path().join("mods/a.jar"), b"jar").unwrap();
        std::fs::write(src.path().join("logs/latest.log"), b"log").unwrap();
        std::fs::write(src.path().join("options.txt"), b"x").unwrap();
        let data = tempfile::tempdir().unwrap();
        std::env::set_var("UNILOADER_DATA_DIR", data.path());
        let dest = super::copy_instance_folder(src.path(), "My: Pack", &|_, _| {}).unwrap();
        assert!(dest.starts_with(data.path()));
        assert!(dest.join("mods/a.jar").is_file());
        assert!(dest.join("options.txt").is_file());
        assert!(!dest.join("logs").exists());
        let again = super::copy_instance_folder(src.path(), "My: Pack", &|_, _| {}).unwrap();
        assert_ne!(dest, again);
    }
}
